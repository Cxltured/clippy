//! Opens the background file picker and fills it in, to check that it opens and hands back the file. pick_check <file>
use std::time::Duration;
use windows::core::{w, BOOL, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

unsafe extern "system" fn dialog(h: HWND, l: LPARAM) -> BOOL {
    let (mut pid, mut class) = (0, [0u16; 32]);
    GetWindowThreadProcessId(h, Some(&mut pid));
    let n = GetClassNameW(h, &mut class) as usize;
    if pid == std::process::id() && String::from_utf16_lossy(&class[..n]) == "#32770" {
        *(l.0 as *mut HWND) = h;
        return false.into();
    }
    true.into()
}

fn main() {
    let file = std::env::args().nth(1).unwrap();
    let typed = HSTRING::from(&file);
    let t = std::thread::spawn(move || unsafe {
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(250));
            let mut d = HWND::default();
            let _ = EnumWindows(Some(dialog), LPARAM(&mut d as *mut HWND as isize));
            if d.is_invalid() {
                continue;
            }
            std::thread::sleep(Duration::from_millis(800));
            let Ok(c) = FindWindowExW(Some(d), None, w!("ComboBoxEx32"), None) else { continue };
            let c = FindWindowExW(Some(c), None, w!("ComboBox"), None).unwrap();
            let e = FindWindowExW(Some(c), None, w!("Edit"), None).unwrap();
            SendMessageW(e, WM_SETTEXT, None, Some(LPARAM(typed.as_ptr() as isize)));
            PostMessageW(Some(d), WM_COMMAND, WPARAM(1), LPARAM(0)).unwrap();
            return true;
        }
        false
    });
    println!("picked {:?}", clippy_core::shell::pick_background(0));
    println!("found the dialog: {}", t.join().unwrap());
}
