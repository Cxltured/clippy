//! Does Windows draw its capture outline? border_check <on|off|ask>
//! Opens a small window of its own, captures it, and counts outline-coloured pixels around its edge. Saves nothing.
use clippy_core::capture::{d3d::Gpu, init_thread};
use windows::core::{w, Interface};
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGIOutput1};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::*;

extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

fn pump(ms: u64) {
    let t = std::time::Instant::now();
    while t.elapsed().as_millis() < ms as u128 {
        unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// (outline-coloured, own-window-coloured) pixels in and just around the window, from what the graphics card shows.
fn outline(gpu: &Gpu, x: i32, y: i32, w: i32, h: i32) -> (usize, usize) {
    grab(gpu, |m, (at, d)| unsafe {
        let (mut yellow, mut own) = (0, 0);
        for py in (y - 12 - at.top).max(0)..(y + h + 12 - at.top).min(d.Height as i32) {
            for px in (x - 12 - at.left).max(0)..(x + w + 12 - at.left).min(d.Width as i32) {
                let p = std::slice::from_raw_parts((m.pData as *const u8).add(py as usize * m.RowPitch as usize + px as usize * 4), 4);
                yellow += (p[2] > 200 && p[1] > 120 && p[0] < 110) as usize;
                own += (p[0] == 0x50 && p[1] == 0x20 && p[2] == 0x10) as usize;
            }
        }
        (yellow, own)
    })
}

fn grab<T>(gpu: &Gpu, read: impl FnOnce(&D3D11_MAPPED_SUBRESOURCE, (RECT, D3D11_TEXTURE2D_DESC)) -> T) -> T {
    unsafe {
        let out: IDXGIOutput1 = gpu.device.cast::<IDXGIDevice>().unwrap().GetAdapter().unwrap().EnumOutputs(0).unwrap().cast().unwrap();
        let at = out.GetDesc().unwrap().DesktopCoordinates;
        let dup = out.DuplicateOutput(&gpu.device).unwrap();
        let ctx = gpu.device.GetImmediateContext().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(150));
        let (mut info, mut res) = (Default::default(), None);
        while dup.AcquireNextFrame(1000, &mut info, &mut res).is_err() {}
        let tex: ID3D11Texture2D = res.unwrap().cast().unwrap();
        let mut d = D3D11_TEXTURE2D_DESC::default();
        tex.GetDesc(&mut d);
        d.Usage = D3D11_USAGE_STAGING;
        d.BindFlags = 0;
        d.MiscFlags = 0;
        d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        let mut copy = None;
        gpu.device.CreateTexture2D(&d, None, Some(&mut copy)).unwrap();
        let copy = copy.unwrap();
        ctx.CopyResource(&copy, &tex);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        ctx.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
        let r = read(&m, (at, d));
        ctx.Unmap(&copy, 0);
        let _ = dup.ReleaseFrame();
        r
    }
}

fn pixel(gpu: &Gpu, x: u32, y: u32) -> (u8, u8, u8) {
    grab(gpu, |m, _| unsafe {
        let p = std::slice::from_raw_parts((m.pData as *const u8).add(y as usize * m.RowPitch as usize + x as usize * 4), 4);
        (p[2], p[1], p[0])
    })
}

/// Every visible window's class name and process.
fn windows_now() -> Vec<String> {
    extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
        unsafe {
            let mut n = [0u16; 128];
            let k = GetClassNameW(h, &mut n) as usize;
            if IsWindowVisible(h).as_bool() {
                (*(l.0 as *mut Vec<String>)).push(format!("{:?} {}", h.0, String::from_utf16_lossy(&n[..k])));
            }
        }
        true.into()
    }
    let mut v: Vec<String> = vec![];
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)); }
    v
}

fn main() -> windows::core::Result<()> {
    let mode = std::env::args().nth(1).unwrap_or_default();
    init_thread();
    if mode == "watch" {
        // Prints whenever the amount of outline-yellow on the main screen changes.
        let secs: f32 = std::env::args().nth(2).and_then(|a| a.parse().ok()).unwrap_or(10.0);
        let gpu = Gpu::new()?;
        let (start, mut last) = (std::time::Instant::now(), usize::MAX);
        while start.elapsed().as_secs_f32() < secs {
            let n = grab(&gpu, |m, (_, d)| unsafe {
                (0..d.Height as usize).map(|y| {
                    let row = std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), d.Width as usize * 4);
                    row.chunks_exact(4).filter(|p| p[2].abs_diff(195) < 12 && p[1].abs_diff(174) < 12 && p[0].abs_diff(16) < 16).count()
                }).sum::<usize>()
            });
            if last == usize::MAX || n.abs_diff(last) > 200 {
                println!("  {:.1} s: {n} yellow pixels", start.elapsed().as_secs_f32());
                last = n;
            }
        }
        return Ok(());
    }
    if mode == "edges" {
        // What is on the outer edge of the main screen right now? Middle of the top edge, rows 0 to 7.
        let gpu = Gpu::new()?;
        let rows: Vec<_> = (0..8).map(|r| pixel(&gpu, 600, r)).collect();
        println!("top edge, outermost first (red, green, blue): {rows:?}");
        return Ok(());
    }
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), hbrBackground: CreateSolidBrush(COLORREF(0x502010)), lpszClassName: w!("ClippyBorder"), ..Default::default() });
        let (x, y, w, h) = (60, 60, 320, 200);
        // "force <title>": the control. Captures another window with the outline switched on for 4 seconds.
        if mode == "force" {
            let title = windows::core::HSTRING::from(std::env::args().nth(2).unwrap_or_default());
            let hwnd = FindWindowW(None, &title)?;
            let gpu = Gpu::new()?;
            let item: GraphicsCaptureItem = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(hwnd)?;
            let device: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&gpu.device.cast::<IDXGIDevice>()?)?.cast()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, item.Size()?)?;
            let session = pool.CreateCaptureSession(&item)?;
            session.StartCapture()?;
            pump(4000);
            return session.Close();
        }
        let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("ClippyBorder"), w!("Border check"), WS_POPUP, x, y, w, h, None, None, Some(inst.into()), None)?;
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        pump(500);
        if mode == "ask" {
            println!("  asked Windows: {:?}", GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless).and_then(|a| a.join()));
        }
        let gpu = Gpu::new()?;
        let before = outline(&gpu, x, y, w, h);
        let was = windows_now();
        let item: GraphicsCaptureItem = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(hwnd)?;
        let device: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&gpu.device.cast::<IDXGIDevice>()?)?.cast()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, item.Size()?)?;
        let session = pool.CreateCaptureSession(&item)?;
        println!("  set: {:?}, border required now: {:?}", session.SetIsBorderRequired(mode == "on"), session.IsBorderRequired());
        session.StartCapture()?;
        pump(1500);
        let new: Vec<_> = windows_now().into_iter().filter(|n| !was.contains(n)).collect();
        println!("{mode}: (outline, own window) pixels before {before:?}, while capturing {:?}; new windows {new:?}", outline(&gpu, x, y, w, h));
        session.Close()?;
        pool.Close()?;
    }
    Ok(())
}
