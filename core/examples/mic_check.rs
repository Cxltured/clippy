//! Reports microphone level only. Saves nothing.
use clippy_core::{capture::{audio::{listen, microphones, Source}, init_thread, now}, ring::AudioTimeline};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
fn main() {
    init_thread();
    let (mics, standard) = microphones();
    println!("Windows default: {standard:?}");
    for (id, name) in mics {
        level(id, &name);
    }
}

fn level(id: String, name: &str) {
    println!("{name}");
    let (line, stop) = (Arc::new(Mutex::new(AudioTimeline::new(6))), Arc::new(AtomicBool::new(false)));
    let h = listen(Source::Mic(id), line.clone(), now(), stop.clone(), Arc::new(|_, w| println!("  {}", w.unwrap_or("working".into()))));
    std::thread::sleep(std::time::Duration::from_secs(4));
    stop.store(true, Ordering::Relaxed);
    let _ = h.map(|h| h.join());
    let s = line.lock().unwrap().read(0, 4 * 48_000);
    let live = s.iter().filter(|x| **x != 0).count();
    println!("  loudest {} of 32767, {}% of samples are not pure silence", s.iter().map(|x| x.unsigned_abs()).max().unwrap(), live * 100 / s.len());
}
