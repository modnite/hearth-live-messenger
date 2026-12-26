//! Windows' windows for screen sharing: the list for the picker (minimised ones too), and
//! pictures of a window taken with PrintWindow. Unlike Windows Graphics Capture, PrintWindow
//! draws no yellow border, which Windows 10 has no switch for.

use std::ptr::{null, null_mut};

use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::Xps::PrintWindow;
use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// PrintWindow: the window as it is on screen, also when it draws with the graphics card.
const RENDER_FULL_CONTENT: u32 = 2;

fn hwnd(id: u64) -> HWND {
    id as usize as HWND
}

/// Whether Windows Graphics Capture can leave out its yellow border (Windows 11 and Server 2022).
pub fn borderless_capture() -> bool {
    // SAFETY: a plain struct with its size filled in, as the call asks.
    unsafe {
        let mut v: OSVERSIONINFOW = std::mem::zeroed();
        v.dwOSVersionInfoSize = std::mem::size_of::<OSVERSIONINFOW>() as u32;
        RtlGetVersion(&mut v) == 0 && v.dwBuildNumber >= 20348
    }
}

/// The handle of a screen, from the number WebRTC lists it under (its place among the display devices). None: the main one.
pub fn monitor(id: Option<u64>) -> Option<u64> {
    unsafe extern "system" fn look(monitor: HMONITOR, _: HDC, _: *mut RECT, find: LPARAM) -> windows_sys::core::BOOL {
        // SAFETY: `find` is the pair below, alive for the whole listing.
        unsafe {
            let find = &mut *(find as *mut ([u16; 32], Option<u64>));
            let mut info: MONITORINFOEXW = std::mem::zeroed();
            info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(monitor, &mut info as *mut _ as *mut MONITORINFO) != 0 && info.szDevice == find.0 {
                find.1 = Some(monitor as usize as u64);
            }
        }
        1
    }
    // SAFETY: plain structs with their sizes filled in; the callback only runs during the call.
    unsafe {
        let Some(id) = id else {
            return Some(MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) as usize as u64);
        };
        let mut device: DISPLAY_DEVICEW = std::mem::zeroed();
        device.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
        if EnumDisplayDevicesW(std::ptr::null(), id as u32, &mut device, 0) == 0 {
            return None;
        }
        let mut find = (device.DeviceName, None);
        EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(look), &mut find as *mut _ as LPARAM);
        find.1
    }
}

pub fn closed(id: u64) -> bool {
    // SAFETY: only asks about a handle; any value is allowed. So for the ones below.
    unsafe { IsWindow(hwnd(id)) == 0 }
}

pub fn minimised(id: u64) -> bool {
    unsafe { IsIconic(hwnd(id)) != 0 }
}

/// Opens a minimised window again without taking the keyboard from the call.
pub fn restore(id: u64) {
    unsafe {
        ShowWindowAsync(hwnd(id), SW_SHOWNOACTIVATE);
    }
}

/// The windows a person would know from the taskbar, front to back, minimised ones last.
pub fn list() -> Vec<(u64, String)> {
    unsafe extern "system" fn each(h: HWND, out: LPARAM) -> windows_sys::core::BOOL {
        // SAFETY: `out` is the Vec below, which outlives EnumWindows.
        let out = unsafe { &mut *(out as *mut Vec<(u64, String)>) };
        if let Some(title) = unsafe { shareable(h) } {
            out.push((h as usize as u64, title));
        }
        1
    }
    let mut all: Vec<(u64, String)> = vec![];
    unsafe {
        EnumWindows(Some(each), &mut all as *mut _ as LPARAM);
    }
    all.sort_by_key(|(id, _)| minimised(*id));
    all
}

unsafe fn shareable(h: HWND) -> Option<String> {
    unsafe {
        if IsWindowVisible(h) == 0 {
            return None;
        }
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW != 0 || (!GetWindow(h, GW_OWNER).is_null() && ex & WS_EX_APPWINDOW == 0) {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == GetCurrentProcessId() {
            return None;
        }
        if cloaked(h) || ["Progman", "WorkerW", "Shell_TrayWnd"].contains(&class(h).as_str()) {
            return None;
        }
        let mut text = [0u16; 256];
        let n = GetWindowTextW(h, text.as_mut_ptr(), text.len() as i32).max(0) as usize;
        let title = String::from_utf16_lossy(&text[..n]);
        (!title.trim().is_empty()).then_some(title)
    }
}

/// A picture in memory that Windows can draw on: rows from the top, B,G,R,A.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    bits: *mut u8,
    w: i32,
    h: i32,
}

impl Canvas {
    fn new(w: i32, h: i32) -> Option<Canvas> {
        if w < 1 || h < 1 {
            return None;
        }
        // SAFETY: everything made here is checked, and freed in Drop.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let before = SelectObject(dc, bitmap as HGDIOBJ);
            Some(Canvas { dc, bitmap, before, bits: bits as *mut u8, w, h })
        }
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: a 32-bit DIB of w x h; GdiFlush makes sure the drawing is done.
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts(self.bits, self.w as usize * self.h as usize * 4)
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            DeleteObject(self.bitmap as HGDIOBJ);
            DeleteDC(self.dc);
        }
    }
}

/// One picture of a window: B,G,R,A.
pub struct Shot<'a> {
    pub data: &'a [u8],
    pub stride: usize,
    pub w: usize,
    pub h: usize,
}

impl Shot<'_> {
    /// All black: the window can't be drawn this way.
    pub fn black(&self) -> bool {
        (0..self.h).step_by(4).all(|y| self.data[y * self.stride..][..self.w * 4].chunks_exact(4).step_by(4).all(|p| p[..3] == [0, 0, 0]))
    }
}

/// Takes pictures of one window.
pub struct Grabber {
    h: HWND,
    canvas: Option<Canvas>,
}

impl Grabber {
    pub fn new(id: u64) -> Grabber {
        Grabber { h: hwnd(id), canvas: None }
    }

    /// None when there is no picture right now, for example while the program hangs.
    pub fn grab(&mut self, cursor: bool) -> Option<Shot<'_>> {
        // SAFETY: plain calls with structs of the right size; the window may vanish at any
        // moment, which makes them fail, not crash.
        unsafe {
            if IsHungAppWindow(self.h) != 0 || IsIconic(self.h) != 0 {
                return None;
            }
            let mut r: RECT = std::mem::zeroed();
            if GetWindowRect(self.h, &mut r) == 0 {
                return None;
            }
            // without the see-through edge Windows keeps around a window for resizing
            let mut f: RECT = std::mem::zeroed();
            if DwmGetWindowAttribute(self.h, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut f as *mut _ as *mut _, std::mem::size_of::<RECT>() as u32) != 0 {
                f = r;
            }
            let (rw, rh) = (r.right - r.left, r.bottom - r.top);
            if rw < 2 || rh < 2 {
                return None;
            }
            // Windows enlarges programs that don't know about screen scaling; they draw smaller.
            let scale = drawn_width(self.h).map(|w| w as f64 / rw as f64).filter(|s| (0.2..0.99).contains(s)).unwrap_or(1.0);
            let s = |v: i32| (v as f64 * scale).round() as i32;
            let (w, h) = (s(rw), s(rh));
            if self.canvas.as_ref().is_none_or(|c| (c.w, c.h) != (w, h)) {
                self.canvas = Canvas::new(w, h);
            }
            let canvas = self.canvas.as_ref()?;
            if PrintWindow(self.h, canvas.dc, RENDER_FULL_CONTENT) == 0 {
                return None;
            }
            if cursor {
                self.draw_cursor(canvas, &r, scale);
            }
            let (x0, y0) = (s(f.left - r.left).clamp(0, w - 1), s(f.top - r.top).clamp(0, h - 1));
            let (x1, y1) = (s(f.right - r.left).clamp(x0 + 1, w), s(f.bottom - r.top).clamp(y0 + 1, h));
            let stride = w as usize * 4;
            Some(Shot { data: &canvas.bytes()[y0 as usize * stride + x0 as usize * 4..], stride, w: (x1 - x0) as usize, h: (y1 - y0) as usize })
        }
    }

    unsafe fn draw_cursor(&self, canvas: &Canvas, window: &RECT, scale: f64) {
        unsafe {
            let mut c: CURSORINFO = std::mem::zeroed();
            c.cbSize = std::mem::size_of::<CURSORINFO>() as u32;
            if GetCursorInfo(&mut c) == 0 || c.flags != CURSOR_SHOWING || top_window_at(c.ptScreenPos) != self.h {
                return;
            }
            let mut i: ICONINFO = std::mem::zeroed();
            if GetIconInfo(c.hCursor, &mut i) == 0 {
                return;
            }
            for b in [i.hbmMask, i.hbmColor] {
                if !b.is_null() {
                    DeleteObject(b as HGDIOBJ);
                }
            }
            let at = |v: i32, from: i32, hot: u32| ((v - from) as f64 * scale) as i32 - hot as i32;
            DrawIconEx(canvas.dc, at(c.ptScreenPos.x, window.left, i.xHotspot), at(c.ptScreenPos.y, window.top, i.yHotspot), c.hCursor, 0, 0, 0, null_mut(), DI_NORMAL);
        }
    }
}

/// The window a person sees at a point. Unlike WindowFromPoint it looks past the invisible
/// layers Windows itself sometimes puts over the whole screen.
unsafe fn top_window_at(p: POINT) -> HWND {
    unsafe {
        let mut h = GetTopWindow(null_mut());
        // the order can change meanwhile, so this must not go on for ever
        for _ in 0..2000 {
            if h.is_null() {
                break;
            }
            let mut r: RECT = std::mem::zeroed();
            if IsWindowVisible(h) != 0 && IsIconic(h) == 0 && GetWindowRect(h, &mut r) != 0 && PtInRect(&r, p) != 0 && !see_through(h) {
                return h;
            }
            h = GetWindow(h, GW_HWNDNEXT);
        }
        null_mut()
    }
}

unsafe fn see_through(h: HWND) -> bool {
    unsafe { GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0 || cloaked(h) || class(h) == "Shell_LightDismissOverlay" }
}

/// On another virtual desktop, or an app Windows keeps asleep.
unsafe fn cloaked(h: HWND) -> bool {
    let mut v = 0u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut v as *mut _ as *mut _, 4) == 0 && v != 0 }
}

unsafe fn class(h: HWND) -> String {
    let mut name = [0u16; 64];
    let n = unsafe { GetClassNameW(h, name.as_mut_ptr(), name.len() as i32) }.max(0) as usize;
    String::from_utf16_lossy(&name[..n])
}

/// How wide the program itself draws its window.
unsafe fn drawn_width(h: HWND) -> Option<i32> {
    unsafe {
        let dc = GetWindowDC(h);
        if dc.is_null() {
            return None;
        }
        let mut b: BITMAP = std::mem::zeroed();
        let ok = GetObjectW(GetCurrentObject(dc, OBJ_BITMAP as u32), std::mem::size_of::<BITMAP>() as i32, &mut b as *mut _ as *mut _);
        ReleaseDC(h, dc);
        (ok != 0 && b.bmWidth > 0).then_some(b.bmWidth)
    }
}

/// The program's icon in the middle of a dark picture (R,G,B,A), for windows without a picture.
pub fn icon(id: u64, w: u32, h: u32) -> Option<Vec<u8>> {
    const BACK: [u8; 3] = [0x0b, 0x16, 0x20];
    const SIZE: i32 = 72;
    // SAFETY: as above. The icon belongs to the program and is not freed.
    unsafe {
        let ask = |which: u32| {
            let mut got = 0usize;
            SendMessageTimeoutW(hwnd(id), WM_GETICON, which as usize, 0, SMTO_ABORTIFHUNG | SMTO_BLOCK, 100, &mut got);
            got
        };
        let mut icon = ask(ICON_BIG);
        if icon == 0 {
            icon = GetClassLongPtrW(hwnd(id), GCLP_HICON);
        }
        if icon == 0 {
            icon = ask(ICON_SMALL2);
        }
        if icon == 0 {
            icon = GetClassLongPtrW(hwnd(id), GCLP_HICONSM);
        }
        if icon == 0 {
            icon = LoadIconW(null_mut(), IDI_APPLICATION) as usize;
        }
        let canvas = Canvas::new(w as i32, h as i32)?;
        let brush = CreateSolidBrush(u32::from_le_bytes([BACK[0], BACK[1], BACK[2], 0]));
        FillRect(canvas.dc, &RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 }, brush);
        DeleteObject(brush as HGDIOBJ);
        SetStretchBltMode(canvas.dc, HALFTONE);
        let mut old = POINT { x: 0, y: 0 };
        SetBrushOrgEx(canvas.dc, 0, 0, &mut old);
        if DrawIconEx(canvas.dc, (w as i32 - SIZE) / 2, (h as i32 - SIZE) / 2, icon as HICON, SIZE, SIZE, 0, null::<u8>() as HBRUSH, DI_NORMAL) == 0 {
            return None;
        }
        Some(canvas.bytes().chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 255]).collect())
    }
}
