//! Records the stand-in game for real. smoke <out folder> [fullscreen] [win10]
use clippy_core::capture::{init_thread, session::Session};
use clippy_core::settings::Settings;
use std::path::PathBuf;
use std::time::Duration;
use windows::core::w;
use windows::Win32::UI::WindowsAndMessaging::*;

fn main() {
    init_thread();
    if std::env::args().any(|a| a == "win10") {
        clippy_core::capture::TEST_BUILD.store(19045, std::sync::atomic::Ordering::Relaxed);
    }
    let args: Vec<String> = std::env::args().collect();
    let dir = PathBuf::from(&args[1]);
    std::fs::create_dir_all(&dir).unwrap();
    let mode = args.get(2).filter(|s| *s != "win10").map_or("window", |s| s.as_str());
    let game = std::env::current_exe().unwrap().with_file_name("fake_game.exe");
    let mut child = std::process::Command::new(game).args([mode, "60"]).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    let hwnd = unsafe { FindWindowW(w!("ClippyFakeGame"), None).unwrap() };
    let settings = Settings { clip_seconds: 10, mic: false, ..Default::default() };
    let t = std::time::Instant::now();
    let mut s = Session::start(hwnd, child.id(), &settings).unwrap();
    println!("started in {:?}", t.elapsed());
    println!("save at once: {:?}", s.save_clip(&dir.join("none.mp4")).join().unwrap());
    std::thread::sleep(Duration::from_secs(2));
    println!("early clip: {:?}", s.save_clip(&dir.join("early.mp4")).join().unwrap());
    std::thread::sleep(Duration::from_secs(11));
    let t = std::time::Instant::now();
    println!("full clip: {:?} in {:?}", s.save_clip(&dir.join("full.mp4")).join().unwrap(), t.elapsed());
    s.start_recording(&dir.join("rec.mp4")).unwrap();
    std::thread::sleep(Duration::from_secs(4));
    if mode == "window" {
        unsafe { SetWindowPos(hwnd, None, 100, 100, 900, 900, SWP_NOZORDER | SWP_NOACTIVATE).unwrap() };
        std::thread::sleep(Duration::from_secs(2));
        unsafe { let _ = ShowWindow(hwnd, SW_MINIMIZE); }
        std::thread::sleep(Duration::from_secs(1));
        unsafe { let _ = ShowWindow(hwnd, SW_RESTORE); }
        std::thread::sleep(Duration::from_secs(1));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    std::thread::sleep(Duration::from_millis(800));
    let (_, h) = s.stop_recording().unwrap();
    println!("recording, game closed part-way: {:?}", h.join().unwrap());
    println!("pictures/skipped {:?}, warnings {:?}, failed {:?}", s.stats(), s.warnings(), s.failed());
}
