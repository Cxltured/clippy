# Clippy

**[Download the newest version](https://github.com/Cxltured/clippy/releases/latest)** (the file ending in `setup.exe`), for Windows 10 and 11.

Keeps the last 30 seconds of your game ready. Press **Alt+F10** to save them, or **Alt+F9** to start and stop a full
recording. Open a clip, trim it, and press **Copy for Discord** to get a copy that fits the upload limit.

**Record desktop** (Ctrl+Alt+F9) records a whole monitor and everything you hear until you stop it. It never starts by
itself, and the tray icon shows a dot while anything is being recorded.

Clippy sits in the tray. Closing the window frees its memory; the recorder keeps running. Quit from the tray icon.

## What it does and doesn't do to games
On Windows 11, Clippy records the game's window with Windows Graphics Capture. On Windows 10, which can't hide the yellow
outline that draws, it records the screen the game is on with Desktop Duplication, as OBS Display Capture does. Clippy
checks the Windows version itself. Both are built into Windows. It never:
- injects into, hooks or opens a game's process, or reads its memory
- sends keys, clicks or any other input
- installs a driver or a service
- draws on the game's screen, unless you turn the overlay on in settings
- goes online while you play
- looks at the pixels to decide anything, which is what bots do

A test in `core/src/lib.rs` fails if code that could do these things is added, or if any file other than the update check
goes online. No recorder can promise what a game's
publisher will allow, so check the rules for tournaments and similar events.

## Updates
When you open Clippy's window, it asks this GitHub page for the newest version, at most twice a day and never while a game
is open. If there is one, the window offers **Install now** or **Later**. Nothing installs by itself. Updates carry a
signature, and Clippy refuses any file that doesn't match it. That check is the only time Clippy goes online, and you can
turn it off in settings. Versions before 0.5.0 don't have it, so install 0.5.0 by hand.

## Needs
Windows 10 version 2004 or later, and a graphics card with a video encoder (almost all NVIDIA, AMD and Intel ones).
Keeping the capture border hidden needs Windows 11.

## Good to know
- Shortcuts use the keyboard. Mouse buttons can't be shortcuts, because that would need a system-wide input hook.
- On Windows 10, the picture pauses while you alt-tab, so your desktop and chats stay out of clips. Anything on top of the
  game, such as a notification, can be recorded. Laptops with two graphics chips may still show a yellow outline.
- On Windows 11, hiding the outline must be allowed under Settings > Privacy & security > Screenshot borders. Another app capturing the same
  game can also bring it back. It's never in your clips.
- NVIDIA's overlay uses Alt+F9 and Alt+F10 as well. If you use it, change the shortcuts in one of the two.
- When the storage limit is reached, the oldest unstarred clips go to the Recycle Bin. Windows may delete a file outright
  if it is too big for the bin. Files Clippy didn't make are never touched.

- Only one capture runs at a time. While the desktop is recorded, Save clip saves the last seconds of that monitor.
- On Windows 10, recording a monitor that stands upright still shows the yellow outline.
- Deleted clips wait in the Recycle Bin. Clippy lists the ones it put there under Deleted, where you can restore or clear them.
- The background can be a picture, GIF or video. GIFs and videos become a small silent loop that only plays while you use
  Clippy's window.

## Building
Needs Rust, the Visual Studio C++ build tools and Node.

```powershell
cargo test
npx @tauri-apps/cli@2.13.1 build
```

The installer lands in `target\release\bundle\nsis`. Releases are built with `--config src-tauri/release.conf.json`, which also
signs the update and needs the private key. `cargo run --release --example engine_check -- <empty folder>` runs
the recorder against a stand-in game.
