//! Looks for a newer Clippy on its GitHub page and installs it when asked.
//! This is the only part of Clippy that goes online, and it never does while a game is open.
//! Downloads are only used if they carry Clippy's own signature, for the version they claim to be.
use crate::{commands::R, App};
use std::time::{Duration, Instant};
use tauri::{plugin::TauriPlugin, AppHandle, Emitter, Manager, Wry};
use tauri_plugin_updater::{Config, Update, UpdaterExt};

const AGAIN: Duration = Duration::from_secs(12 * 3600);
const AFTER_TROUBLE: Duration = Duration::from_secs(10 * 60);
const PLAYING: &str = "Close your game or stop recording first. Clippy never updates while you play.";

#[derive(Default)]
pub struct Updates {
    found: Option<Update>,
    /// Not before this.
    next: Option<Instant>,
}

pub fn plugin() -> TauriPlugin<Wry, Config> {
    tauri_plugin_updater::Builder::new().build()
}

fn playing(s: &App) -> bool {
    let st = s.engine.state();
    st.game.is_some() || st.desktop || st.recording_since.is_some()
}

fn due(next: Option<Instant>, now: Instant) -> bool {
    next.is_none_or(|t| now >= t)
}

/// The version waiting to be installed, if any. Goes online at most twice a day, unless `asked`.
#[tauri::command]
pub async fn check_update(app: AppHandle, asked: bool) -> R<Option<String>> {
    let s = app.state::<App>();
    if playing(&s) {
        return if asked { Err(PLAYING.into()) } else { Ok(None) };
    }
    if !asked && !s.settings.lock().unwrap().updates {
        return Ok(None);
    }
    {
        let mut u = s.updates.lock().unwrap();
        if !asked && !due(u.next, Instant::now()) {
            return Ok(u.found.as_ref().map(|f| f.version.clone()));
        }
        u.next = Some(Instant::now() + AFTER_TROUBLE);
    }
    // The installer's own "/R" opens Clippy again with its window. The updater's way would repeat "--hidden" from a start with Windows.
    let found = async { app.updater_builder().timeout(Duration::from_secs(15)).restart_after_install(false).installer_arg("/R").build()?.check().await }
        .await
        .map_err(|_| "Couldn't check for updates. Check your internet connection and try again.")?;
    let version = found.as_ref().map(|f| f.version.clone());
    *s.updates.lock().unwrap() = Updates { found, next: Some(Instant::now() + AGAIN) };
    Ok(version)
}

/// Keeps quiet about the update until the next check.
#[tauri::command]
pub fn update_later(app: AppHandle) {
    *app.state::<App>().updates.lock().unwrap() = Updates { found: None, next: Some(Instant::now() + AGAIN) };
}

/// Downloads the update, checks its signature, then closes Clippy and lets the installer replace it and open it again.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> R<()> {
    let s = app.state::<App>();
    if playing(&s) {
        return Err(PLAYING.into());
    }
    let Some(mut update) = s.updates.lock().unwrap().found.clone() else { return Err("Check for updates again first.".into()) };
    update.timeout = Some(Duration::from_secs(15 * 60));
    let (mut have, mut told) = (0, 0);
    let bytes = update
        .download(
            |n, all| {
                have += n as u64;
                let percent = all.filter(|a| *a > 0).map_or(0, |a| have * 100 / a);
                if percent > told {
                    told = percent;
                    let _ = app.emit("update-progress", percent);
                }
            },
            || {},
        )
        .await
        .map_err(|e| match e {
            tauri_plugin_updater::Error::Reqwest(_) | tauri_plugin_updater::Error::Network(_) => "The download stopped. Check your internet connection and try again.",
            _ => "That download isn't a genuine Clippy update, so it wasn't installed.",
        })?;
    // A game may have opened meanwhile, and installing closes Clippy.
    if playing(&s) {
        return Err(PLAYING.into());
    }
    update.install(bytes).map_err(|e| format!("Couldn't start the installer: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_between_checks() {
        let now = Instant::now();
        assert!(due(None, now));
        assert!(due(Some(now), now));
        assert!(!due(Some(now + AFTER_TROUBLE), now));
    }
}
