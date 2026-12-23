//! Sharing the screen: WebRTC's own desktop capturer (Windows Graphics Capture / DirectX on
//! Windows, the desktop portal and PipeWire on Wayland, X11 otherwise), fed into a screencast
//! video source at the frame rate of the chosen quality. The same qualities as Ember Android.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use livekit::webrtc::desktop_capturer::{CaptureError, DesktopCaptureSourceType, DesktopCapturer, DesktopCapturerOptions};
use livekit::webrtc::native::yuv_helper;
use livekit::webrtc::prelude::{I420Buffer, VideoFrame, VideoRotation};
use livekit::webrtc::video_source::native::NativeVideoSource;

/// Android's three: (label, frames a second, bits a second).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareQuality {
    Gaming,
    Everyday,
    Sharp,
}

impl ShareQuality {
    pub const ALL: [ShareQuality; 3] = [ShareQuality::Gaming, ShareQuality::Everyday, ShareQuality::Sharp];
    pub fn label(self) -> &'static str {
        match self {
            ShareQuality::Gaming => "Gaming",
            ShareQuality::Everyday => "Everyday",
            ShareQuality::Sharp => "Sharp text",
        }
    }
    pub fn note(self) -> &'static str {
        match self {
            ShareQuality::Gaming => "60 frames a second",
            ShareQuality::Everyday => "30 frames a second",
            ShareQuality::Sharp => "15 frames a second",
        }
    }
    pub fn fps(self) -> u32 {
        match self {
            ShareQuality::Gaming => 60,
            ShareQuality::Everyday => 30,
            ShareQuality::Sharp => 15,
        }
    }
    pub fn bitrate(self) -> u64 {
        match self {
            ShareQuality::Gaming => 9_000_000,
            ShareQuality::Everyday => 4_500_000,
            ShareQuality::Sharp => 3_500_000,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            ShareQuality::Gaming => "Gaming",
            ShareQuality::Everyday => "Everyday",
            ShareQuality::Sharp => "Sharp",
        }
    }
    pub fn from_key(k: &str) -> ShareQuality {
        Self::ALL.into_iter().find(|q| q.key() == k).unwrap_or(ShareQuality::Everyday)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareKind {
    Screen,
    Window,
}

/// A screen or a window picked for sharing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharePick {
    pub kind: ShareKind,
    pub id: u64,
}

/// Something the picker offers. Screens have no title.
#[derive(Clone, Debug)]
pub struct ShareChoice {
    pub pick: SharePick,
    pub title: String,
}

/// A small picture of a choice, RGBA.
pub struct Thumb {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

const THUMB_W: u32 = 356;
const THUMB_H: u32 = 200;

fn capturer(kind: DesktopCaptureSourceType, cursor: bool) -> Option<DesktopCapturer> {
    #[cfg(windows)]
    // SAFETY: once per capturing thread; calling it again there is harmless.
    unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(std::ptr::null(), windows_sys::Win32::System::Com::COINIT_MULTITHREADED as u32);
    }
    let mut options = DesktopCapturerOptions::new(kind);
    options.set_include_cursor(cursor);
    DesktopCapturer::new(options)
}

fn source_type(kind: ShareKind) -> DesktopCaptureSourceType {
    match kind {
        ShareKind::Screen => DesktopCaptureSourceType::Screen,
        ShareKind::Window => DesktopCaptureSourceType::Window,
    }
}

/// Lists the screens and windows (`found`, once), then hands over a small picture of each as it
/// comes. Blocks, so it needs a thread of its own; `stop` ends it early. Not for Wayland, where
/// the desktop has its own picker.
pub fn share_choices(stop: &AtomicBool, found: impl FnOnce(Vec<ShareChoice>), mut picture: impl FnMut(SharePick, Thumb)) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    linux::ready()?;
    let mut choices = vec![];
    for kind in [ShareKind::Screen, ShareKind::Window] {
        let Some(c) = capturer(source_type(kind), false) else { continue };
        for s in c.get_source_list() {
            let title = s.title();
            if kind == ShareKind::Window && title.trim().is_empty() {
                continue;
            }
            choices.push(ShareChoice { pick: SharePick { kind, id: s.id() }, title });
        }
    }
    if choices.is_empty() {
        return Err("Screen sharing isn't available here.".into());
    }
    let picks: Vec<SharePick> = choices.iter().map(|c| c.pick).collect();
    found(choices);
    for pick in picks {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        if let Some(t) = thumb(pick, stop) {
            picture(pick, t);
        }
    }
    Ok(())
}

fn thumb(pick: SharePick, stop: &AtomicBool) -> Option<Thumb> {
    let mut c = capturer(source_type(pick.kind), false)?;
    let source = c.get_source_list().into_iter().find(|s| s.id() == pick.id)?;
    let (tx, rx) = std::sync::mpsc::channel();
    c.start_capture(Some(source), move |r| {
        let _ = tx.send(match r {
            Ok(f) => Ok(shrink(f.data(), f.stride() as usize, f.width().max(0) as usize, f.height().max(0) as usize)),
            Err(CaptureError::Temporary) => Ok(None),
            Err(CaptureError::Permanent) => Err(()),
        });
    });
    // The first pictures can be missing or blank while the capture warms up.
    let until = Instant::now() + Duration::from_millis(600);
    let mut last = None;
    while Instant::now() < until && !stop.load(Ordering::SeqCst) {
        c.capture_frame();
        std::thread::sleep(Duration::from_millis(30));
        while let Ok(r) = rx.try_recv() {
            match r {
                Ok(Some(t)) => {
                    let blank = t.rgba.chunks_exact(4).all(|p| p == &t.rgba[..4]);
                    last = Some(t);
                    if !blank {
                        return last;
                    }
                }
                Ok(None) => {}
                Err(()) => return last,
            }
        }
    }
    last
}

/// A B,G,R,A picture made small enough for the picker, as R,G,B,A without see-through parts.
fn shrink(data: &[u8], stride: usize, w: usize, h: usize) -> Option<Thumb> {
    if w == 0 || h == 0 || data.len() < stride * (h - 1) + w * 4 {
        return None;
    }
    let scale = (THUMB_W as f64 / w as f64).min(THUMB_H as f64 / h as f64).min(1.0);
    let (tw, th) = (((w as f64 * scale) as usize).max(1), ((h as f64 * scale) as usize).max(1));
    let mut rgba = Vec::with_capacity(tw * th * 4);
    for y in 0..th {
        let (y0, y1) = (y * h / th, ((y + 1) * h / th).max(y * h / th + 1));
        for x in 0..tw {
            let (x0, x1) = (x * w / tw, ((x + 1) * w / tw).max(x * w / tw + 1));
            let (mut sum, mut n) = ([0u32; 3], 0u32);
            // a few points of each block are enough for a picture this small
            for sy in (y0..y1).step_by(((y1 - y0) / 4).max(1)) {
                for sx in (x0..x1).step_by(((x1 - x0) / 4).max(1)) {
                    let at = sy * stride + sx * 4;
                    for (s, v) in sum.iter_mut().zip(&data[at..at + 3]) {
                        *s += *v as u32;
                    }
                    n += 1;
                }
            }
            rgba.extend([(sum[2] / n) as u8, (sum[1] / n) as u8, (sum[0] / n) as u8, 255]);
        }
    }
    Some(Thumb { rgba, width: tw as u32, height: th as u32 })
}

/// Largest picture sent, as on Android (1920 x 1080); bigger screens are scaled down.
const MAX_W: u32 = 1920;
const MAX_H: u32 = 1080;

pub struct ScreenShare {
    stop: Arc<AtomicBool>,
}

impl ScreenShare {
    /// Starts capturing on its own thread. `ended` runs once if the capture cannot start or the
    /// person stops it outside the app (the portal's or the system's own Stop). `showing` runs
    /// once the first picture is there (on Wayland: after the person picked a screen).
    pub fn start(
        source: NativeVideoSource,
        quality: ShareQuality,
        pick: Option<SharePick>,
        showing: impl FnOnce() + Send + 'static,
        ended: impl FnOnce(Option<String>) + Send + 'static,
    ) -> ScreenShare {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::Builder::new()
            .name("screen-share".into())
            .spawn(move || run(source, quality, pick, flag, showing, ended))
            .expect("screen share thread");
        ScreenShare { stop }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

impl Drop for ScreenShare {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run(source: NativeVideoSource, quality: ShareQuality, picked: Option<SharePick>, stop: Arc<AtomicBool>, showing: impl FnOnce() + Send + 'static, ended: impl FnOnce(Option<String>)) {
    #[cfg(target_os = "linux")]
    if let Err(why) = linux::ready() {
        log::warn!("screen share: {why}");
        ended(Some(why));
        return;
    }
    // Wayland: the desktop portal's own picker (a screen or a window). Elsewhere: what was picked
    // in the app, or else the first screen.
    let portal = wayland();
    #[cfg(target_os = "linux")]
    let kind = if portal { DesktopCaptureSourceType::Generic } else { source_type(picked.map_or(ShareKind::Screen, |p| p.kind)) };
    #[cfg(not(target_os = "linux"))]
    let kind = source_type(picked.map_or(ShareKind::Screen, |p| p.kind));
    let Some(mut capturer) = capturer(kind, true) else {
        ended(Some("Screen sharing isn't available here.".into()));
        return;
    };
    let pick = if portal { None } else { capturer.get_source_list().into_iter().find(|s| picked.is_none_or(|p| p.id == s.id())) };
    if pick.is_none() && picked.is_some() && !portal {
        ended(Some("That window or screen isn't there any more.".into()));
        return;
    }

    let failed = Arc::new(AtomicBool::new(false));
    let fail = failed.clone();
    let started = Instant::now();
    let mut showing = Some(showing);
    capturer.start_capture(pick, move |result| match result {
        Ok(frame) => {
            let (w, h) = (frame.width().max(0) as u32, frame.height().max(0) as u32);
            if w < 2 || h < 2 {
                return;
            }
            if let Some(showing) = showing.take() {
                showing();
                log::info!("screen share: first picture {w}x{h} after {} ms", started.elapsed().as_millis());
            }
            // even sizes for I420
            let (w, h) = (w & !1, h & !1);
            let mut buffer = I420Buffer::new(w, h);
            let (sy, su, sv) = buffer.strides();
            let (y, u, v) = buffer.data_mut();
            // The desktop frame is 32-bit B,G,R,A in memory: libyuv's "ARGB".
            yuv_helper::argb_to_i420(frame.data(), frame.stride(), y, sy, u, su, v, sv, w as i32, h as i32);
            let scale = (MAX_W as f64 / w as f64).min(MAX_H as f64 / h as f64).min(1.0);
            let buffer = if scale < 1.0 {
                let sw = ((w as f64 * scale) as i32) & !1;
                let sh = ((h as f64 * scale) as i32) & !1;
                buffer.scale(sw.max(2), sh.max(2))
            } else {
                buffer
            };
            let frame = VideoFrame {
                rotation: VideoRotation::VideoRotation0,
                timestamp_us: started.elapsed().as_micros() as i64 + 1,
                frame_metadata: None,
                buffer,
            };
            source.capture_frame(&frame);
        }
        Err(CaptureError::Temporary) => {}
        Err(CaptureError::Permanent) => fail.store(true, Ordering::SeqCst),
    });

    let period = Duration::from_micros(1_000_000 / quality.fps() as u64);
    let mut next = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        capturer.capture_frame();
        if failed.load(Ordering::SeqCst) || picked.is_some_and(closed) {
            log::warn!("screen share: capture ended");
            ended(None);
            return;
        }
        next += period;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now;
        }
    }
}

/// Whether a shared window is gone. Windows' capture keeps giving its last picture then, without
/// an error; on X11 the capture itself reports it.
fn closed(pick: SharePick) -> bool {
    #[cfg(windows)]
    // SAFETY: only asks whether the handle still belongs to a window; any value is allowed.
    return pick.kind == ShareKind::Window && unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(pick.id as usize as windows_sys::Win32::Foundation::HWND) } == 0;
    #[cfg(not(windows))]
    {
        let _ = pick;
        false
    }
}

/// Whether the person first picks what to share in the desktop's own dialog.
pub fn wayland() -> bool {
    #[cfg(target_os = "linux")]
    return linux::wayland();
    #[cfg(not(target_os = "linux"))]
    false
}

#[cfg(target_os = "linux")]
pub mod linux {
    /// The compositor the app is really running on: WAYLAND_DISPLAY can be left over from an
    /// earlier session, so it has to answer.
    fn compositor() -> bool {
        let Some(name) = std::env::var_os("WAYLAND_DISPLAY").filter(|n| !n.is_empty()) else { return false };
        // An absolute name stands on its own when joined.
        let path = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default()).join(name);
        std::os::unix::net::UnixStream::connect(path).is_ok()
    }

    pub fn wayland() -> bool {
        compositor() || std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland")
    }

    /// WebRTC only uses the portal when XDG_SESSION_TYPE says "wayland", but a compositor started
    /// from a console login (sway and Hyprland often are) leaves it at "tty". Must run before
    /// the app starts any thread, as it changes the environment.
    pub fn prepare_session() {
        if compositor() && std::env::var("XDG_SESSION_TYPE").map_or(true, |v| v != "wayland") {
            std::env::set_var("XDG_SESSION_TYPE", "wayland");
        }
    }

    /// Checks what WebRTC needs for capturing, because it reports a missing portal like a
    /// cancelled picker, and ends the whole app when one of these libraries is missing.
    pub fn ready() -> Result<(), String> {
        let portal = wayland();
        let needed: &[&str] = if portal {
            &["libX11.so.6", "libXext.so.6", "libXfixes.so.3", "libXdamage.so.1", "libXrandr.so.2", "libXcomposite.so.1", "libgbm.so.1", "libdrm.so.2", "libpipewire-0.3.so.0"]
        } else {
            &["libX11.so.6", "libXext.so.6", "libXfixes.so.3", "libXdamage.so.1", "libXrandr.so.2", "libXcomposite.so.1"]
        };
        for lib in needed {
            // SAFETY: plain system libraries, the ones WebRTC is about to load itself.
            if unsafe { libloading::Library::new(lib) }.is_err() {
                return Err(format!("Your screen can't be shared: {lib} is not installed."));
            }
        }
        if portal {
            return screen_cast().map_err(|e| {
                log::warn!("screen share: portal: {e}");
                "Your screen can't be shared: this desktop's screen sharing portal (xdg-desktop-portal) isn't available.".into()
            });
        }
        Ok(())
    }

    fn screen_cast() -> zbus::Result<()> {
        let bus = zbus::blocking::Connection::session()?;
        let portal: zbus::blocking::Proxy = zbus::blocking::proxy::Builder::new(&bus)
            .destination("org.freedesktop.portal.Desktop")?
            .path("/org/freedesktop/portal/desktop")?
            .interface("org.freedesktop.portal.ScreenCast")?
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()?;
        portal.get_property::<u32>("version").map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrink_keeps_shape_and_colours() {
        // blue left half, red right half, with padding at the end of each row
        let (w, h, stride) = (800usize, 400usize, 800 * 4 + 16);
        let mut data = vec![0u8; stride * h];
        for y in 0..h {
            for x in 0..w {
                let at = y * stride + x * 4;
                data[at..at + 4].copy_from_slice(if x < w / 2 { &[255, 0, 0, 0] } else { &[0, 0, 255, 0] });
            }
        }
        let t = shrink(&data, stride, w, h).unwrap();
        assert_eq!((t.width, t.height), (356, 178));
        assert_eq!(t.rgba[..4], [0, 0, 255, 255]);
        assert_eq!(t.rgba[t.rgba.len() - 4..], [255, 0, 0, 255]);
        assert_eq!(shrink(&[1, 2, 3, 0], 4, 1, 1).unwrap().rgba, [3, 2, 1, 255]);
        assert!(shrink(&[], 0, 0, 0).is_none());
    }
}
