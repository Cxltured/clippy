//! Prints what Clippy can see: installed games and open windows.
use clippy_core::{detect::{classify::classify, library::Library, watch}, settings::Settings};
fn main() {
    let t = std::time::Instant::now();
    let l = Library::scan();
    println!("scan {:?}\n{l:#?}", t.elapsed());
    for w in watch::open_windows() {
        println!("{:<28} {:?} fullscreen={} -> {:?}", w.exe, w.size, w.fullscreen, classify(&w, &l, &Settings::default()));
    }
    println!("discord {:?}", watch::discord_pid());
}
