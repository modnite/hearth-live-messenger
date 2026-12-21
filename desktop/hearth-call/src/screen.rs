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

/// Largest picture sent, as on Android (1920 x 1080); bigger screens are scaled down.
const MAX_W: u32 = 1920;
const MAX_H: u32 = 1080;

pub struct ScreenShare {
    stop: Arc<AtomicBool>,
}

impl ScreenShare {
    /// Starts capturing on its own thread. `ended` runs once if the capture cannot start or the
    /// person stops it outside the app (the portal's or the system's own Stop).
    pub fn start(
        source: NativeVideoSource,
        quality: ShareQuality,
        ended: impl FnOnce(Option<String>) + Send + 'static,
    ) -> ScreenShare {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::Builder::new()
            .name("screen-share".into())
            .spawn(move || run(source, quality, flag, ended))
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

fn run(source: NativeVideoSource, quality: ShareQuality, stop: Arc<AtomicBool>, ended: impl FnOnce(Option<String>)) {
    // Wayland: the desktop portal's own picker (a screen or a window). Elsewhere: the whole screen.
    let portal = wayland();
    #[cfg(target_os = "linux")]
    let kind = if portal { DesktopCaptureSourceType::Generic } else { DesktopCaptureSourceType::Screen };
    #[cfg(not(target_os = "linux"))]
    let kind = DesktopCaptureSourceType::Screen;
    let mut options = DesktopCapturerOptions::new(kind);
    options.set_include_cursor(true);
    let Some(mut capturer) = DesktopCapturer::new(options) else {
        ended(Some("Screen sharing isn't available here.".into()));
        return;
    };
    let pick = if portal { None } else { capturer.get_source_list().into_iter().next() };

    let failed = Arc::new(AtomicBool::new(false));
    let fail = failed.clone();
    let started = Instant::now();
    let mut first = true;
    capturer.start_capture(pick, move |result| match result {
        Ok(frame) => {
            let (w, h) = (frame.width().max(0) as u32, frame.height().max(0) as u32);
            if w < 2 || h < 2 {
                return;
            }
            if first {
                first = false;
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
        if failed.load(Ordering::SeqCst) {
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

fn wayland() -> bool {
    cfg!(target_os = "linux")
        && (std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").map(|v| v == "wayland").unwrap_or(false))
}
