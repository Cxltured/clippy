//! Checks that a desktop recording hears everything once. Plays three quiet beeps and counts how often each is heard, because a
//! virtual sound device (such as SteelSeries Sonar) can make everything arrive twice. Saves nothing.
use clippy_core::{capture::{audio::{listen, Source}, init_thread, now}, ring::AudioTimeline};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
use std::time::Duration;
use windows::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_SYNC};

fn beep() {
    let (mut v, n) = (b"RIFF".to_vec(), 48_000u32);
    v.extend((36 + n * 2).to_le_bytes());
    v.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    v.extend(48_000u32.to_le_bytes());
    v.extend(96_000u32.to_le_bytes());
    v.extend([2, 0, 16, 0]);
    v.extend(b"data");
    v.extend((n * 2).to_le_bytes());
    for i in 0..n {
        // 15 ms every third of a second.
        let on = i % 16_000 < 720;
        v.extend(if on { ((i as f64 * 1000.0 / 48_000.0 * std::f64::consts::TAU).sin() * 1500.0) as i16 } else { 0 }.to_le_bytes());
    }
    let _ = unsafe { PlaySoundW(windows::core::PCWSTR(v.as_ptr().cast()), None, SND_MEMORY | SND_SYNC) };
}

fn main() {
    init_thread();
    let stop = Arc::new(AtomicBool::new(false));
    let lines = [Source::Speakers, Source::Calls].map(|s| {
        let l = Arc::new(Mutex::new(AudioTimeline::new(6)));
        let name = format!("{s:?}");
        let h = listen(s, l.clone(), now(), stop.clone(), Arc::new(move |s, w| println!("{s:?}: {}", w.unwrap_or("working".into()))));
        (name, l, h)
    });
    std::thread::sleep(Duration::from_millis(1000));
    beep();
    std::thread::sleep(Duration::from_millis(1000));
    stop.store(true, Ordering::Relaxed);
    for (name, l, h) in lines {
        let _ = h.map(|h| h.join());
        let s = l.lock().unwrap().read(0, 5 * 48_000);
        let (mut beeps, mut quiet, mut peak) = (vec![], 9999, 0);
        for (i, f) in s.chunks(2).enumerate() {
            let v = f[0].unsigned_abs();
            peak = peak.max(v);
            if v > 150 {
                if quiet > 480 { beeps.push(i as f64 / 48.0); }
                quiet = 0;
            } else { quiet += 1; }
        }
        println!("{name}: loudest {peak}, {} beeps at {:?} ms", beeps.len(), beeps.iter().map(|b| b.round()).collect::<Vec<_>>());
    }
}
