//! One game being watched, or one monitor being recorded: picture and sound go into the replay buffer, and into a recording when one is on.
use super::audio::{listen, Source};
use super::d3d::{Gpu, Scaler};
use super::encoder::{sequence_header, Encoder, MAX_IN_FLIGHT};
use super::mux::{Mp4Writer, VideoInfo};
use super::monitors::Monitor;
use super::screen::{Capture, Target};
use super::{init_thread, now};
use crate::ring::{AudioTimeline, Packet, PacketRing, SAMPLE_RATE, SECOND};
use crate::settings::Settings;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Graphics::Direct3D11::{D3D11_BIND_RENDER_TARGET, D3D11_BIND_VIDEO_ENCODER};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_NV12;
use windows::Win32::System::Threading::*;

/// How long sound may arrive after the picture it belongs to.
const SOUND_DELAY: Duration = Duration::from_millis(250);

struct Shared {
    settings: Settings,
    header: OnceLock<Vec<u8>>,
    ring: Mutex<PacketRing>,
    sound: Arc<Mutex<AudioTimeline>>,
    recorder: Mutex<Option<mpsc::Sender<Packet>>>,
    frames: AtomicU64,
    skipped: AtomicU64,
    warnings: Mutex<Vec<(Source, String)>>,
    failed: Mutex<Option<String>>,
}

pub struct Session {
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    recording: Option<Recording>,
}

struct Recording {
    path: PathBuf,
    started: i64,
    thread: JoinHandle<Result<f64, String>>,
}

fn same_source(a: &Source, b: &Source) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

impl Session {
    pub fn start(hwnd: HWND, pid: u32, settings: &Settings) -> Result<Self, String> {
        let s = settings;
        let sound = [(s.game_audio, Source::Game(pid)), (s.mic, Source::Mic(s.mic_device.clone())), (s.friends, Source::Friends)];
        Self::begin(Target::Window(hwnd.0 as isize), sound.into_iter().filter(|(on, _)| *on).map(|(_, s)| s), settings)
    }

    /// Everything on a monitor and everything the PC plays, until told to stop.
    pub fn desktop(monitor: Monitor, path: &Path, settings: &Settings) -> Result<Self, String> {
        let mic = settings.mic.then(|| Source::Mic(settings.mic_device.clone()));
        let mut s = Self::begin(Target::Monitor(monitor), [Source::Speakers, Source::Calls].into_iter().chain(mic), settings)?;
        // The first picture has to come through the encoder before a file can start.
        for _ in 0..150 {
            if s.shared.header.get().is_some() {
                break;
            }
            if let Some(why) = s.failed() {
                return Err(why);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        if s.shared.header.get().is_none() {
            return Err("Windows isn't giving Clippy a picture of that monitor.".into());
        }
        s.start_recording(path)?;
        Ok(s)
    }

    fn begin(target: Target, sources: impl Iterator<Item = Source>, settings: &Settings) -> Result<Self, String> {
        let shared = Arc::new(Shared {
            settings: settings.clone(),
            header: OnceLock::new(),
            ring: Mutex::new(PacketRing::new(settings.clip_seconds)),
            sound: Arc::new(Mutex::new(AudioTimeline::new(settings.clip_seconds + 4))),
            recorder: Mutex::new(None),
            frames: AtomicU64::new(0),
            skipped: AtomicU64::new(0),
            warnings: Mutex::new(vec![]),
            failed: Mutex::new(None),
        });
        let stop = Arc::new(AtomicBool::new(false));
        let epoch = now();
        let mut threads = vec![];

        let (tx, rx) = mpsc::channel();
        let (sh, st) = (shared.clone(), stop.clone());
        threads.push(
            std::thread::Builder::new()
                .name("clippy-video".into())
                .spawn(move || {
                    init_thread();
                    if let Err(e) = video_loop(target, epoch, &sh, &st, &tx) {
                        let text = friendly(&e);
                        *sh.failed.lock().unwrap() = Some(text.clone());
                        let _ = tx.send(Err(text));
                    }
                })
                .map_err(|e| e.to_string())?,
        );
        let mut session = Self { shared, stop, threads, recording: None };
        rx.recv_timeout(Duration::from_secs(8)).unwrap_or_else(|_| Err("The capture took too long to start.".into()))?;

        let sh = session.shared.clone();
        let warn = Arc::new(move |src: Source, text: Option<String>| {
            let mut w = sh.warnings.lock().unwrap();
            w.retain(|(s, _)| !same_source(s, &src));
            w.extend(text.map(|t| (src, t)));
        });
        for src in sources {
            session.threads.extend(listen(src, session.shared.sound.clone(), epoch, session.stop.clone(), warn.clone()));
        }
        Ok(session)
    }

    pub fn warnings(&self) -> Vec<String> {
        self.shared.warnings.lock().unwrap().iter().map(|(_, t)| t.clone()).collect()
    }

    /// Set when capture stopped working part-way.
    pub fn failed(&self) -> Option<String> {
        self.shared.failed.lock().unwrap().clone()
    }

    /// (pictures encoded, pictures skipped because the graphics card was busy)
    pub fn stats(&self) -> (u64, u64) {
        (self.shared.frames.load(Ordering::Relaxed), self.shared.skipped.load(Ordering::Relaxed))
    }

    /// Takes the buffer now and writes it on another thread. The result is the clip's length in seconds.
    pub fn save_clip(&self, path: &Path) -> JoinHandle<Result<f64, String>> {
        let packets = self.shared.ring.lock().unwrap().last(self.shared.settings.clip_seconds);
        let (sh, path) = (self.shared.clone(), path.to_path_buf());
        std::thread::spawn(move || {
            init_thread();
            crate::yield_to_game();
            let (Some(first), Some(last)) = (packets.first(), packets.last()) else {
                return Err("Nothing recorded yet. Give it a second after the game opens.".into());
            };
            std::thread::sleep(SOUND_DELAY);
            let (base, end) = (first.pts, last.pts + last.dur);
            let w = Mp4Writer::new(&path, &sh.info()?).map_err(|e| friendly(&e))?;
            let mut done = 0;
            for p in &packets {
                w.video(p, base).map_err(|e| friendly(&e))?;
                done = sh.write_sound(&w, base, done, p.pts + p.dur)?;
            }
            w.finish().map_err(|e| friendly(&e))?;
            Ok((end - base) as f64 / SECOND as f64)
        })
    }

    pub fn recording(&self) -> Option<(&Path, f64)> {
        self.recording.as_ref().map(|r| (r.path.as_path(), (now() - r.started) as f64 / SECOND as f64))
    }

    pub fn start_recording(&mut self, path: &Path) -> Result<(), String> {
        if self.recording.is_some() {
            return Ok(());
        }
        let info = self.shared.info()?;
        let (tx, rx) = mpsc::channel::<Packet>();
        let (sh, target) = (self.shared.clone(), path.to_path_buf());
        let thread = std::thread::spawn(move || {
            init_thread();
            let w = Mp4Writer::new(&target, &info).map_err(|e| friendly(&e))?;
            let delay = SOUND_DELAY.as_nanos() as i64 / 100;
            let (mut base, mut end, mut done) = (None, 0, 0);
            for p in rx {
                if base.is_none() && !p.key {
                    continue;
                }
                let b = *base.get_or_insert(p.pts);
                w.video(&p, b).map_err(|e| friendly(&e))?;
                end = p.pts + p.dur;
                // In fifths of a second, once late sound has had time to arrive.
                if (end - delay - b) * SAMPLE_RATE / SECOND - done > SAMPLE_RATE / 5 {
                    done = sh.write_sound(&w, b, done, end - delay)?;
                }
            }
            let Some(b) = base else { return Err("The recording was too short to save.".into()) };
            std::thread::sleep(SOUND_DELAY);
            sh.write_sound(&w, b, done, end)?;
            w.finish().map_err(|e| friendly(&e))?;
            Ok((end - b) as f64 / SECOND as f64)
        });
        let mut recorder = self.shared.recorder.lock().unwrap();
        // Begin with what is already buffered since the last keyframe, so the first moment is not lost.
        for p in self.shared.ring.lock().unwrap().last(0) {
            let _ = tx.send(p);
        }
        *recorder = Some(tx);
        drop(recorder);
        self.recording = Some(Recording { path: path.into(), started: now(), thread });
        Ok(())
    }

    /// Finishes the file. Join the handle for its length.
    pub fn stop_recording(&mut self) -> Option<(PathBuf, JoinHandle<Result<f64, String>>)> {
        self.shared.recorder.lock().unwrap().take();
        self.recording.take().map(|r| (r.path, r.thread))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.shared.recorder.lock().unwrap().take();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        if let Some(r) = self.recording.take() {
            let _ = r.thread.join();
        }
    }
}

impl Shared {
    fn info(&self) -> Result<VideoInfo, String> {
        let s = &self.settings;
        Ok(VideoInfo {
            width: s.width(),
            height: s.height,
            fps: s.fps,
            bitrate: s.bitrate_mbps * 1_000_000,
            audio_kbps: 160,
            header: self.header.get().cloned().ok_or("Nothing recorded yet. Give it a second after the game opens.")?,
        })
    }

    /// Writes sound from frame `done` of the file up to time `until`; returns the new position.
    fn write_sound(&self, w: &Mp4Writer, base: i64, done: i64, until: i64) -> Result<i64, String> {
        let target = (until - base) * SAMPLE_RATE / SECOND;
        if target <= done {
            return Ok(done);
        }
        let pcm = self.sound.lock().unwrap().read(base * SAMPLE_RATE / SECOND + done, (target - done) as usize);
        w.audio(done, &pcm).map_err(|e| friendly(&e))?;
        Ok(target)
    }
}

pub fn friendly(e: &windows::core::Error) -> String {
    let m = e.message();
    if m.is_empty() { format!("Windows reported error {:#010x}.", e.code().0) } else { m }
}

fn video_loop(target: Target, epoch: i64, sh: &Arc<Shared>, stop: &AtomicBool, ready: &mpsc::Sender<Result<(), String>>) -> windows::core::Result<()> {
    let s = &sh.settings;
    let size = (s.width(), s.height);
    let gpu = Gpu::new()?;
    let mut scaler = Scaler::new(&gpu, size)?;
    let sink = sh.clone();
    let encoder = Encoder::new(&gpu, size.0, size.1, s.fps, s.bitrate_mbps * 1_000_000, move |p| {
        if p.key {
            if let Some(h) = sequence_header(&p.data) {
                let _ = sink.header.set(h);
            }
        }
        sink.frames.fetch_add(1, Ordering::Relaxed);
        // Held across both, so a recording that starts now neither misses nor repeats a picture.
        let recorder = sink.recorder.lock().unwrap();
        if let Some(r) = &*recorder {
            let _ = r.send(p.clone());
        }
        sink.ring.lock().unwrap().push(p);
    })?;
    let pool = (0..MAX_IN_FLIGHT + 2)
        .map(|_| gpu.texture(size.0, size.1, DXGI_FORMAT_NV12, D3D11_BIND_RENDER_TARGET | D3D11_BIND_VIDEO_ENCODER))
        .collect::<windows::core::Result<Vec<_>>>()?;
    let mut capture = Capture::new(&gpu, target, s.fps)?;
    let _ = ready.send(Ok(()));

    let step = SECOND / s.fps as i64;
    let timer = Timer::new()?;
    let (mut tick, mut slot, mut have) = ((now() - epoch) / step + 1, 0, false);
    while !stop.load(Ordering::Relaxed) {
        timer.sleep(epoch + tick * step - now());
        // After a long stall, carry on from now rather than rushing to catch up.
        tick = tick.max((now() - epoch) / step);
        if encoder.ready() {
            if let Some(f) = capture.latest()? {
                slot = (slot + 1) % pool.len();
                scaler.blit(&f.texture, 0, f.crop, &pool[slot])?;
                have = true;
            }
            if have {
                encoder.submit(&pool[slot], tick * step, step)?;
            }
        } else if have {
            sh.skipped.fetch_add(1, Ordering::Relaxed);
        }
        tick += 1;
    }
    Ok(())
}

/// Sleeps accurately without spinning or raising the timer rate for the whole PC.
struct Timer(windows::Win32::Foundation::HANDLE);

impl Timer {
    fn new() -> windows::core::Result<Self> {
        unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0).map(Self) }
    }

    fn sleep(&self, hundred_ns: i64) {
        if hundred_ns > 0 {
            unsafe {
                if SetWaitableTimer(self.0, &-hundred_ns, 0, None, None, false).is_ok() {
                    WaitForSingleObject(self.0, 1000);
                }
            }
        }
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
