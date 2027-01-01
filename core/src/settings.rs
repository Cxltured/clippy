use crate::hotkeys::Hotkey;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhenFull {
    RemoveOldest,
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    System,
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Fills the window; edges may be cut off.
    Cover,
    /// Shows all of it; bars may be left.
    Contain,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    /// Clippy's own switch: many people turn Windows' animations off for speed, not for comfort.
    pub animations: bool,
    /// When the background picture was chosen, which is also in its file name. 0 for none.
    pub background: u64,
    /// It moves: made from a GIF or video.
    pub background_video: bool,
    pub background_fit: Fit,
    /// In percent, from 100.
    pub background_zoom: u32,
    /// Which part shows, in percent from the left and from the top.
    pub background_x: u32,
    pub background_y: u32,
    /// How strongly it shows, in percent. Kept low enough that text stays readable.
    pub background_strength: u32,
    pub auto_capture: bool,
    pub clip_seconds: u32,
    /// Output height; width follows as 16:9.
    pub height: u32,
    pub fps: u32,
    pub bitrate_mbps: u32,
    pub game_audio: bool,
    pub mic: bool,
    /// Windows' id for the chosen microphone; empty follows the Windows default.
    pub mic_device: String,
    pub friends: bool,
    pub hotkey_clip: String,
    pub hotkey_record: String,
    pub hotkey_desktop: String,
    /// Windows' id for the monitor to record; empty means the main one.
    pub desktop_monitor: String,
    pub clips_dir: PathBuf,
    pub storage_limit_gb: u32,
    pub when_full: WhenFull,
    pub discord_limit_mb: u32,
    /// On-screen messages. Off by default: nobody wants "Clip saved" in the middle of a fight.
    pub popup: bool,
    /// Allow the popup on the screen the game is on. Off by default: it can cost frames.
    pub popup_over_game: bool,
    pub sound: bool,
    /// Look for a newer Clippy on its GitHub page.
    pub updates: bool,
    /// Lower-case exe names.
    pub added_games: Vec<String>,
    pub ignored_apps: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
        Self {
            theme: Theme::System,
            animations: true,
            background: 0,
            background_video: false,
            background_fit: Fit::Cover,
            background_zoom: 100,
            background_x: 50,
            background_y: 50,
            background_strength: 35,
            auto_capture: true,
            clip_seconds: 30,
            height: 1080,
            fps: 60,
            bitrate_mbps: 16,
            game_audio: true,
            mic: true,
            mic_device: String::new(),
            friends: false,
            hotkey_clip: "Alt+F10".into(),
            hotkey_record: "Alt+F9".into(),
            // Three keys, so a private screen is never recorded by a slip of the hand.
            hotkey_desktop: "Ctrl+Alt+F9".into(),
            desktop_monitor: String::new(),
            clips_dir: home.join("Videos").join("Clippy"),
            storage_limit_gb: 50,
            when_full: WhenFull::RemoveOldest,
            discord_limit_mb: 20,
            popup: false,
            popup_over_game: false,
            sound: true,
            updates: true,
            added_games: vec![],
            ignored_apps: vec![],
        }
    }
}

impl Settings {
    /// A missing or damaged file gives the defaults.
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Settings>(&b).ok())
            .unwrap_or_default()
            .sanitized()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Write beside it, then swap, so a crash can't leave half a file.
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path)
    }

    pub fn sanitized(mut self) -> Self {
        let d = Settings::default();
        self.clip_seconds = self.clip_seconds.clamp(10, 120);
        if ![720, 1080, 1440, 2160].contains(&self.height) {
            self.height = d.height;
        }
        if ![30, 60, 120].contains(&self.fps) {
            self.fps = d.fps;
        }
        self.bitrate_mbps = self.bitrate_mbps.clamp(4, 50);
        self.storage_limit_gb = self.storage_limit_gb.clamp(1, 4000);
        self.background_strength = self.background_strength.clamp(10, 50);
        self.background_zoom = self.background_zoom.clamp(100, 300);
        self.background_x = self.background_x.min(100);
        self.background_y = self.background_y.min(100);
        if ![20, 50, 500].contains(&self.discord_limit_mb) {
            self.discord_limit_mb = d.discord_limit_mb;
        }
        if self.clips_dir.as_os_str().is_empty() || !self.clips_dir.is_absolute() {
            self.clips_dir = d.clips_dir;
        }
        match (Hotkey::parse(&self.hotkey_clip), Hotkey::parse(&self.hotkey_record)) {
            (Ok(a), Ok(b)) if a != b => {
                self.hotkey_clip = a.to_string();
                self.hotkey_record = b.to_string();
            }
            _ => {
                self.hotkey_clip = d.hotkey_clip;
                self.hotkey_record = d.hotkey_record;
            }
        }
        // Never let the newer shortcut take a key someone already uses for clips.
        let taken = [self.hotkey_clip.clone(), self.hotkey_record.clone()];
        let wanted = Hotkey::parse(&self.hotkey_desktop).map(|k| k.to_string()).unwrap_or_default();
        self.hotkey_desktop = [&wanted, &d.hotkey_desktop, "Ctrl+Alt+F10", "Ctrl+Alt+F8"].into_iter().find(|k| !k.is_empty() && !taken.iter().any(|t| t == k)).unwrap().into();
        for list in [&mut self.added_games, &mut self.ignored_apps] {
            for n in list.iter_mut() {
                *n = n.trim().to_lowercase();
            }
            list.retain(|n| !n.is_empty());
            list.sort();
            list.dedup();
        }
        self
    }

    pub fn is_light(&self) -> bool {
        match self.theme {
            Theme::System => crate::shell::windows_is_light(),
            t => t == Theme::Light,
        }
    }

    /// The background picture's file, inside Clippy's own data folder.
    pub fn background_file(&self, data: &Path) -> Option<PathBuf> {
        (self.background != 0).then(|| data.join(format!("background-{}.{}", self.background, if self.background_video { "mp4" } else { "jpg" })))
    }

    pub fn width(&self) -> u32 {
        self.height * 16 / 9
    }

    pub fn storage_limit_bytes(&self) -> u64 {
        self.storage_limit_gb as u64 * 1_000_000_000
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_file_gives_defaults() {
        let p = std::env::temp_dir().join(format!("clippy-bad-{}.json", std::process::id()));
        std::fs::write(&p, b"{ not json").unwrap();
        assert_eq!(Settings::load(&p), Settings::default().sanitized());
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn saves_and_loads() {
        let p = std::env::temp_dir().join(format!("clippy-ok-{}.json", std::process::id()));
        let s = Settings { storage_limit_gb: 7, hotkey_clip: "F8".into(), ..Default::default() };
        s.save(&p).unwrap();
        assert_eq!(Settings::load(&p), s);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn older_file_with_missing_fields_keeps_the_rest() {
        let s: Settings = serde_json::from_str(r#"{"clip_seconds":60}"#).unwrap();
        assert_eq!(s.clip_seconds, 60);
        assert_eq!(s.storage_limit_gb, 50);
    }

    #[test]
    fn clamps_out_of_range() {
        let s = Settings { clip_seconds: 9999, fps: 7, bitrate_mbps: 0, storage_limit_gb: 0, height: 3, ..Default::default() }.sanitized();
        assert_eq!((s.clip_seconds, s.fps, s.bitrate_mbps, s.storage_limit_gb, s.height), (120, 60, 4, 1, 1080));
    }

    #[test]
    fn background_is_optional_and_stays_readable() {
        let s = Settings { background_strength: 100, ..Default::default() }.sanitized();
        assert_eq!((s.background_strength, s.background_file(Path::new("d"))), (50, None));
        let s = Settings { background: 7, ..Default::default() };
        assert_eq!(s.background_file(Path::new("d")), Some(Path::new("d").join("background-7.jpg")));
        let s = Settings { background_video: true, background_zoom: 9, background_x: 900, ..s }.sanitized();
        assert_eq!(s.background_file(Path::new("d")), Some(Path::new("d").join("background-7.mp4")));
        assert_eq!((s.background_zoom, s.background_x, s.background_y), (100, 100, 50));
    }

    #[test]
    fn nothing_is_drawn_on_screen_unless_asked() {
        let s = Settings::default();
        assert!(!s.popup && !s.popup_over_game);
    }

    #[test]
    fn desktop_shortcut_never_takes_a_key_in_use() {
        let key = |clip: &str, desktop: &str| Settings { hotkey_clip: clip.into(), hotkey_desktop: desktop.into(), ..Default::default() }.sanitized().hotkey_desktop;
        assert_eq!(key("Alt+F10", "shift+f7"), "Shift+F7");
        assert_eq!(key("F7", "F7"), "Ctrl+Alt+F9");
        assert_eq!(key("Ctrl+Alt+F9", "Ctrl+Alt+F9"), "Ctrl+Alt+F10", "updating from a version without it");
        assert_eq!(key("Alt+F10", "nonsense"), "Ctrl+Alt+F9");
    }

    #[test]
    fn same_key_for_both_falls_back() {
        let s = Settings { hotkey_clip: "F8".into(), hotkey_record: "f8".into(), ..Default::default() }.sanitized();
        assert_eq!((s.hotkey_clip.as_str(), s.hotkey_record.as_str()), ("Alt+F10", "Alt+F9"));
    }
}
