//! Counts torn pictures (Linux: see `linux` below). On Windows: a window is filled with one grey per picture, and the desktop as Windows puts it together is
//! recorded. A recorded picture with more than one grey in the window is torn.
//!
//!     cargo run --release -- [seconds per way]
//!
//! Ways: `rects` (three BitBlts at any moment, as softbuffer does), `one` (one BitBlt at any moment), `wait` (DwmFlush, then one
//! BitBlt), `waitrects` (DwmFlush, then three), `dxgi` (a flip-model swap chain), and `hearth` (a real Slint window, drawn by the
//! patched renderer and softbuffer in desktop/patches).
//! nigg10, Dec 26 2026, 590 pictures each: rects 43-62 torn, one 17-26, the three that wait 0.
#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    win::run()
}
#[cfg(target_os = "linux")]
fn main() {
    linux::run()
}

/// Linux: a full-screen Slint window with a grey per picture in three parts (header, list, message box), looked at over and over.
/// On X11 straight from the server. On a wlroots desktop (`sway`, also headless) with `grim`: start it with TEAR_GRIM=<its
/// WAYLAND_DISPLAY>; leave out WAYLAND_DISPLAY itself to test Xwayland.
#[cfg(target_os = "linux")]
mod linux {
    use slint::ComponentHandle;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::time::{Duration, Instant};
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, ImageFormat};

    static DONE: AtomicBool = AtomicBool::new(false);

    slint::slint! {
        #[edition = "1.19"]
        export component Grey inherits Window {
            in property <int> n;
            background: black;
            for part in [{ y: 0, h: 0.1 }, { y: 0.15, h: 0.7 }, { y: 0.9, h: 0.1 }]: Rectangle {
                y: part.y * root.height;
                height: part.h * root.height;
                background: rgb(root.n, root.n, root.n);
            }
        }
    }

    /// One column of the screen, as greys.
    fn grim(display: &str) -> Vec<u8> {
        let out = std::process::Command::new("grim").env("WAYLAND_DISPLAY", display).args(["-t", "ppm", "-g", "300,0 1x700", "-"]).output().unwrap().stdout;
        let head = out.iter().enumerate().filter(|(_, b)| **b == b'\n').nth(2).map_or(0, |(i, _)| i + 1);
        out[head..].chunks(3).map(|p| p[0]).collect()
    }

    fn watch() -> (u32, u32, u32) {
        let by_grim = std::env::var("TEAR_GRIM").ok();
        let x = by_grim.is_none().then(|| x11rb::connect(None).unwrap());
        let (mut looks, mut torn, mut pictures, mut last) = (0, 0, 0, 0);
        while !DONE.load(Relaxed) {
            let column = match (&by_grim, &x) {
                (Some(d), _) => grim(d),
                (_, Some((c, s))) => {
                    let root = &c.setup().roots[*s];
                    let h = root.height_in_pixels;
                    c.get_image(ImageFormat::Z_PIXMAP, root.root, 300, 0, 1, h, !0).unwrap().reply().unwrap().data.chunks(4).map(|p| p[0]).collect()
                }
                _ => unreachable!(),
            };
            // black is between the parts
            let mut greys = column.iter().filter(|g| **g > 0);
            let Some(first) = greys.next() else { continue };
            looks += 1;
            torn += greys.any(|g| g != first) as u32;
            pictures += (*first != last) as u32;
            last = *first;
        }
        (looks, torn, pictures)
    }

    pub fn run() {
        let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(10);
        slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into()).select().unwrap();
        let g = Grey::new().unwrap();
        g.window().set_fullscreen(true);
        g.show().unwrap();
        let weak = g.as_weak();
        let mut n = 0u32;
        let step = slint::Timer::default();
        step.start(slint::TimerMode::Repeated, Duration::from_millis(4), move || {
            n += 1;
            weak.unwrap().set_n((20 + n % 200) as i32);
        });
        let watcher = std::rc::Rc::new(std::cell::RefCell::new(None));
        let w = watcher.clone();
        slint::Timer::single_shot(Duration::from_secs(1), move || *w.borrow_mut() = Some((std::thread::spawn(watch), Instant::now())));
        slint::Timer::single_shot(Duration::from_secs(secs + 1), || {
            DONE.store(true, Relaxed);
            slint::quit_event_loop().unwrap();
        });
        slint::run_event_loop().unwrap();
        let (watcher, from) = watcher.borrow_mut().take().unwrap();
        let took = from.elapsed().as_secs_f64();
        let (looks, torn, pictures) = watcher.join().unwrap();
        let size = g.window().size();
        println!("{}x{}: looked {looks} times, TORN {torn}, saw {:.1} pictures/s", size.width, size.height, pictures as f64 / took);
    }
}

#[cfg(windows)]
mod win {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Direct3D::*;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dwm::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::*;

    const X: i32 = 40;
    const Y: i32 = 40;
    static DONE: AtomicBool = AtomicBool::new(false);

    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }

    fn grey(n: u32) -> u32 {
        20 + n % 200
    }

    struct Seen {
        pictures: u32,
        torn: u32,
        again: u32,
        skipped: u32,
    }

    /// Records the desktop until DONE and looks at one column of the window.
    fn watch(w: i32, h: i32) -> Result<Seen> {
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
            let mut found = None;
            for a in 0.. {
                let Ok(adapter) = factory.EnumAdapters1(a) else { break };
                for o in 0.. {
                    let Ok(out) = adapter.EnumOutputs(o) else { break };
                    let r = out.GetDesc()?.DesktopCoordinates;
                    if r.left == 0 && r.top == 0 {
                        found = Some((adapter.clone(), out));
                    }
                }
            }
            let (adapter, out) = found.expect("no main screen");
            let mut dev = None;
            let mut ctx = None;
            D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_FLAG(0), None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
            let (dev, ctx) = (dev.unwrap(), ctx.unwrap());
            let dup = out.cast::<IDXGIOutput1>()?.DuplicateOutput(&dev)?;
            let mut copy: Option<ID3D11Texture2D> = None;
            let mut seen = Seen { pictures: 0, torn: 0, again: 0, skipped: 0 };
            let mut last = None;
            while !DONE.load(Relaxed) {
                let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
                let mut res = None;
                if dup.AcquireNextFrame(200, &mut info, &mut res).is_err() {
                    continue;
                }
                if info.LastPresentTime != 0 {
                    let tex: ID3D11Texture2D = res.unwrap().cast()?;
                    if copy.is_none() {
                        let mut d = D3D11_TEXTURE2D_DESC::default();
                        tex.GetDesc(&mut d);
                        d.Usage = D3D11_USAGE_STAGING;
                        d.BindFlags = 0;
                        d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                        d.MiscFlags = 0;
                        dev.CreateTexture2D(&d, None, Some(&mut copy))?;
                    }
                    let copy = copy.as_ref().unwrap();
                    let part = D3D11_BOX { left: (X + w / 2) as u32, right: (X + w / 2 + 1) as u32, top: (Y + 2) as u32, bottom: (Y + h - 2) as u32, front: 0, back: 1 };
                    ctx.CopySubresourceRegion(copy, 0, 0, 0, 0, &tex, 0, Some(&part));
                    let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                    ctx.Map(copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
                    let at = |y: i32| *(map.pData as *const u8).add(y as usize * map.RowPitch as usize);
                    let first = at(0);
                    let torn = (0..h - 4).any(|y| at(y) != first);
                    ctx.Unmap(copy, 0);
                    seen.pictures += 1;
                    if torn {
                        seen.torn += 1;
                        last = None;
                    } else {
                        if let Some(l) = last {
                            match (first as i32 - l as i32).rem_euclid(200) {
                                0 => seen.again += 1,
                                1 => {}
                                n => seen.skipped += n as u32 - 1,
                            }
                        }
                        last = Some(first);
                    }
                }
                dup.ReleaseFrame()?;
            }
            Ok(seen)
        }
    }

    fn processor() -> Duration {
        let mut t = [FILETIME::default(); 4];
        let [a, b, c, d] = &mut t;
        unsafe { GetProcessTimes(GetCurrentProcess(), a, b, c, d).unwrap() };
        let n = |f: &FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
        Duration::from_nanos((n(&t[2]) + n(&t[3])) * 100)
    }

    pub fn run() -> Result<()> {
        let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(10);
        if let Err(e) = hearth(secs) {
            println!("hearth: {e}");
        }
        for way in ["rects", "one", "wait", "waitrects", "dxgi"] {
            if let Err(e) = one_way(way, secs) {
                println!("{way}: {e}");
            }
        }
        Ok(())
    }

    slint::slint! {
        export component Grey inherits Window {
            in property <int> n;
            no-frame: true;
            always-on-top: true;
            background: rgb(n, n, n);
        }
    }

    fn hearth(secs: u64) -> Result<()> {
        use slint::ComponentHandle;
        slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into()).select().unwrap();
        let g = Grey::new().unwrap();
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN) - 2 * X, GetSystemMetrics(SM_CYSCREEN) - 2 * Y) };
        g.window().set_size(slint::PhysicalSize::new(w as u32, h as u32));
        g.window().set_position(slint::PhysicalPosition::new(X, Y));
        g.show().unwrap();
        let weak = g.as_weak();
        let drew = std::rc::Rc::new(std::cell::Cell::new(0u32));
        let n = drew.clone();
        // the next grey for each picture, once the one before is on screen
        let step = slint::Timer::default();
        step.start(slint::TimerMode::Repeated, Duration::from_millis(4), move || {
            n.set(n.get() + 1);
            if let Some(g) = weak.upgrade() {
                g.set_n(grey(n.get()) as i32);
            }
        });
        // the first second is the window opening
        let seen = std::rc::Rc::new(std::cell::RefCell::new(None));
        let watcher = seen.clone();
        slint::Timer::single_shot(Duration::from_secs(1), move || {
            DONE.store(false, Relaxed);
            *watcher.borrow_mut() = Some((std::thread::spawn(move || watch(w, h)), processor()));
        });
        slint::Timer::single_shot(Duration::from_secs(secs + 1), || {
            DONE.store(true, Relaxed);
            slint::quit_event_loop().unwrap();
        });
        slint::run_event_loop().unwrap();
        let (watcher, used) = seen.borrow_mut().take().unwrap();
        let used = processor() - used;
        let s = watcher.join().unwrap()?;
        g.hide().unwrap();
        println!("hearth    {w}x{h}: recorded {} ({:.1}/s), TORN {}, processor {:.0} %", s.pictures, s.pictures as f64 / secs as f64, s.torn, used.as_secs_f64() * 100. / secs as f64);
        Ok(())
    }

    fn one_way(way: &str, secs: u64) -> Result<()> {
        unsafe {
            let inst: HINSTANCE = GetModuleHandleW(None)?.into();
            let class = w!("HearthTearTest");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class, ..Default::default() });
            let (w, h) = (GetSystemMetrics(SM_CXSCREEN) - 2 * X, GetSystemMetrics(SM_CYSCREEN) - 2 * Y);
            let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_NOACTIVATE, class, w!("tear test"), WS_POPUP | WS_VISIBLE, X, Y, w, h, None, None, Some(inst), None)?;
            let dc = GetDC(Some(hwnd));
            let mem = CreateCompatibleDC(Some(dc));
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            SelectObject(mem, bmp.into());
            let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);

            let mut chain = None;
            if way == "dxgi" {
                let mut dev = None;
                let mut ctx = None;
                D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
                let dev = dev.unwrap();
                let factory: IDXGIFactory2 = CreateDXGIFactory1()?;
                let d = DXGI_SWAP_CHAIN_DESC1 {
                    Width: w as u32,
                    Height: h as u32,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                    ..Default::default()
                };
                chain = Some((factory.CreateSwapChainForHwnd(&dev, hwnd, &d, None, None)?, ctx.unwrap()));
            }

            DONE.store(false, Relaxed);
            let watcher = std::thread::spawn(move || watch(w, h));
            let start = Instant::now();
            let used = processor();
            let mut n = 0u32;
            let mut waited = Duration::ZERO;
            let mut drawn = Duration::ZERO;
            let mut next = start;
            while start.elapsed() < Duration::from_secs(secs) {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
                pixels.fill(0xff000000 | grey(n) * 0x010101);
                // Slint's timer: a picture every 16 ms at the most
                next = (next + Duration::from_millis(16)).max(Instant::now());
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
                let t = Instant::now();
                if way.starts_with("wait") {
                    DwmFlush()?;
                    waited += t.elapsed();
                }
                let t = Instant::now();
                if let Some((chain, ctx)) = &chain {
                    let back: ID3D11Texture2D = chain.GetBuffer(0)?;
                    ctx.UpdateSubresource(&back, 0, None, bits, w as u32 * 4, 0);
                    chain.Present(1, DXGI_PRESENT(0)).ok()?;
                } else {
                    let cuts: &[i32] = if way.ends_with("rects") { &[0, 90, h - 70, h] } else { &[0, h] };
                    for c in cuts.windows(2) {
                        let _ = BitBlt(dc, 0, c[0], w, c[1] - c[0], Some(mem), 0, c[0], SRCCOPY);
                    }
                    let _ = GdiFlush();
                }
                drawn += t.elapsed();
                n += 1;
            }
            let took = start.elapsed();
            let used = processor() - used;
            DONE.store(true, Relaxed);
            let seen = watcher.join().unwrap();
            drop(chain);
            let _ = DeleteDC(mem);
            let _ = DeleteObject(bmp.into());
            ReleaseDC(Some(hwnd), dc);
            DestroyWindow(hwnd)?;
            let s = seen?;
            println!(
                "{way:9} {w}x{h}: drew {:.1}/s, recorded {}, TORN {}, shown twice {}, skipped {}, waited {:.2} ms, copy {:.2} ms, processor {:.0} %",
                n as f64 / took.as_secs_f64(), s.pictures, s.torn, s.again, s.skipped,
                waited.as_secs_f64() * 1000. / n as f64, drawn.as_secs_f64() * 1000. / n as f64,
                used.as_secs_f64() * 100. / took.as_secs_f64(),
            );
        }
        Ok(())
    }
}
