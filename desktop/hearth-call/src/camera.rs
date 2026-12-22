//! The webcam, natively: Media Foundation through nokhwa on Windows, V4L2 (`v4l2`) on Linux.
//! A capture thread decodes each picture to RGBA and hands it to a callback.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
#[cfg(not(target_os = "linux"))]
use std::time::Instant;

#[cfg(not(target_os = "linux"))]
use nokhwa::pixel_format::RgbFormat;
#[cfg(any(test, not(target_os = "linux")))]
use nokhwa::utils::CameraFormat;
#[cfg(not(target_os = "linux"))]
use nokhwa::utils::{ApiBackend, RequestedFormat, RequestedFormatType};
use nokhwa::utils::{CameraIndex, FrameFormat};
#[cfg(not(target_os = "linux"))]
use nokhwa::Camera as NCamera;

use crate::model::{MediaDevice, Picture};

pub type PictureSink = Arc<dyn Fn(Picture) + Send + Sync>;

pub struct Camera {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// Keeps Media Foundation and COM running for as long as the app does. nokhwa shuts both down
/// when a camera closes, before it lets go of that camera, and starts them again for the next
/// call. Holding our own reference means its shutdown never really happens.
#[cfg(windows)]
fn keep_media_foundation() {
    #[link(name = "mfplat", kind = "raw-dylib")]
    extern "system" {
        fn MFStartup(version: u32, flags: u32) -> i32;
    }
    #[link(name = "ole32", kind = "raw-dylib")]
    extern "system" {
        fn CoIncrementMTAUsage(cookie: *mut *mut std::ffi::c_void) -> i32;
    }
    const MF_VERSION: u32 = 0x0002_0070;
    const MFSTARTUP_NOSOCKET: u32 = 1;
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let mut cookie = std::ptr::null_mut();
        // SAFETY: plain calls with a valid out pointer; both references are kept until exit.
        let (com, mf) = unsafe { (CoIncrementMTAUsage(&mut cookie), MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)) };
        if com < 0 || mf < 0 {
            log::warn!("camera: Media Foundation did not start (COM {com:#x}, MF {mf:#x})");
        }
    });
}

#[cfg(not(any(windows, target_os = "linux")))]
fn keep_media_foundation() {}

impl Camera {
    /// The cameras, looked up on a thread of their own. On Windows the lookup runs Media
    /// Foundation and driver code that may handle window messages while it waits, which must
    /// not happen on the UI thread in the middle of opening a call.
    pub fn list() -> Vec<MediaDevice> {
        std::thread::Builder::new()
            .name("hearth-camera-list".into())
            .spawn(Self::list_here)
            .ok()
            .and_then(|t| t.join().ok())
            .unwrap_or_default()
    }

    #[cfg(target_os = "linux")]
    fn list_here() -> Vec<MediaDevice> {
        crate::v4l2::list()
    }

    #[cfg(not(target_os = "linux"))]
    fn list_here() -> Vec<MediaDevice> {
        keep_media_foundation();
        match nokhwa::query(ApiBackend::Auto) {
            Ok(list) => list
                .into_iter()
                .map(|c| MediaDevice { id: c.index().to_string(), name: c.human_name() })
                .collect(),
            Err(e) => {
                log::warn!("camera: could not list cameras: {e}");
                Vec::new()
            }
        }
    }

    /// Opens the camera (None = the first) at up to 720p and starts delivering pictures.
    /// Returns once the camera really opened, or with a readable error.
    pub fn start(device: Option<&str>, sink: PictureSink) -> Result<Camera, String> {
        let index = match device {
            Some(id) => match id.parse::<u32>() {
                Ok(n) => CameraIndex::Index(n),
                Err(_) => CameraIndex::String(id.to_string()),
            },
            // the first real camera (on Linux /dev/video0 is not always one)
            None => match Self::list().first().and_then(|d| d.id.parse::<u32>().ok()) {
                Some(n) => CameraIndex::Index(n),
                None => return Err("No camera was found.".into()),
            },
        };
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let stop2 = stop.clone();
        let thread = std::thread::Builder::new()
            .name("hearth-camera".into())
            .spawn(move || {
                #[cfg(target_os = "linux")]
                {
                    let n = index.as_index().map_or(usize::MAX, |n| n as usize);
                    crate::v4l2::run(n, &stop2, |r| drop(ready_tx.send(r)), sink);
                }
                #[cfg(not(target_os = "linux"))]
                {
                keep_media_foundation();
                // Open with the camera's default, then pick a smooth format ourselves: nokhwa's
                // "Closest" needs an exact 1280x720 MJPEG mode and otherwise fell back to the
                // highest frame rate (often 1080p MJPEG at 60 fps: far too heavy to decode and
                // encode on the CPU, which made sent video slow and choppy).
                // If a mode is refused (some V4L2 cameras list modes they then won't start),
                // the next best one is tried.
                let opened = Instant::now();
                let mut cam = match NCamera::new(index.clone(), RequestedFormat::new::<RgbFormat>(RequestedFormatType::None))
                    .or_else(|_| NCamera::new(index, RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestFrameRate)))
                {
                    Ok(c) => c,
                    Err(e) => {
                        log::warn!("camera: open failed: {e}");
                        let _ = ready_tx.send(Err(message(&e.to_string())));
                        return;
                    }
                };
                let ranked = cam.compatible_camera_formats().map(|f| rank_formats(&f)).unwrap_or_default();
                let mut last_error = None;
                let mut started = false;
                for fmt in ranked.iter().take(6) {
                    if let Err(e) = cam.set_camera_requset(RequestedFormat::new::<RgbFormat>(RequestedFormatType::Exact(*fmt))) {
                        log::warn!("camera: could not select {fmt}: {e}");
                        last_error = Some(e.to_string());
                        continue;
                    }
                    match cam.open_stream() {
                        Ok(()) => {
                            started = true;
                            break;
                        }
                        Err(e) => {
                            log::warn!("camera: {fmt} would not start: {e}");
                            last_error = Some(e.to_string());
                        }
                    }
                }
                if !started {
                    // whatever the camera chose itself
                    if let Err(e) = cam.open_stream() {
                        log::warn!("camera: would not start: {e}");
                        let _ = ready_tx.send(Err(message(&last_error.unwrap_or_else(|| e.to_string()))));
                        return;
                    }
                }
                log::info!("camera: using {} (started in {} ms)", cam.camera_format(), opened.elapsed().as_millis());
                let _ = ready_tx.send(Ok(()));
                while !stop2.load(Ordering::Relaxed) {
                    let frame = match cam.frame() {
                        Ok(f) => f,
                        Err(_) => {
                            std::thread::sleep(std::time::Duration::from_millis(30));
                            continue;
                        }
                    };
                    let res = frame.resolution();
                    if let Some(rgba) = to_rgba(frame.source_frame_format(), frame.buffer(), res.width(), res.height()) {
                        sink(Picture::new(rgba.1, rgba.2, rgba.0));
                    }
                }
                let _ = cam.stop_stream();
                }
            })
            .map_err(|e| e.to_string())?;

        match ready_rx.recv_timeout(std::time::Duration::from_secs(8)) {
            Ok(Ok(())) => Ok(Camera { stop, thread: Some(thread) }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                // A camera that hangs while opening: give up on it, the thread ends by itself.
                stop.store(true, Ordering::Relaxed);
                Err("Your camera did not start.".into())
            }
        }
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub(crate) fn message(raw: &str) -> String {
    let lower = raw.to_lowercase();
    if lower.contains("no device") || lower.contains("no such") || lower.contains("not found") || lower.contains("index") {
        "No camera was found.".into()
    } else if cfg!(target_os = "linux") && lower.contains("permission") {
        "This user isn't allowed to use the camera.".into()
    } else if lower.contains("busy") || lower.contains("in use") || lower.contains("access") {
        "Your camera is being used by another app.".into()
    } else {
        format!("Your camera could not be opened ({raw}).")
    }
}

/// Raw camera bytes to RGBA (MJPEG through zune-jpeg, the uncompressed formats by hand), so no
/// C JPEG library is linked next to the one inside WebRTC.
pub(crate) fn to_rgba(format: FrameFormat, data: &[u8], w: u32, h: u32) -> Option<(Vec<u8>, u32, u32)> {
    let px = (w * h) as usize;
    match format {
        FrameFormat::MJPEG => {
            use zune_jpeg::zune_core::colorspace::ColorSpace;
            use zune_jpeg::zune_core::options::DecoderOptions;
            let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
            let mut decoder = zune_jpeg::JpegDecoder::new_with_options(data, options);
            let pixels = decoder.decode().ok()?;
            let info = decoder.info()?;
            Some((pixels, info.width as u32, info.height as u32))
        }
        FrameFormat::YUYV => {
            if data.len() < px * 2 {
                return None;
            }
            let mut out = vec![255u8; px * 4];
            for (i, chunk) in data[..px * 2].chunks_exact(4).enumerate() {
                let (y0, u, y1, v) = (chunk[0] as f32, chunk[1] as f32 - 128.0, chunk[2] as f32, chunk[3] as f32 - 128.0);
                for (k, y) in [y0, y1].into_iter().enumerate() {
                    let o = (i * 2 + k) * 4;
                    out[o] = clamp(y + 1.402 * v);
                    out[o + 1] = clamp(y - 0.344 * u - 0.714 * v);
                    out[o + 2] = clamp(y + 1.772 * u);
                }
            }
            Some((out, w, h))
        }
        FrameFormat::NV12 => {
            if data.len() < px * 3 / 2 || w % 2 != 0 || h % 2 != 0 {
                return None;
            }
            let (yp, uv) = data.split_at(px);
            let mut out = vec![255u8; px * 4];
            // libyuv; its "ABGR" is R,G,B,A in memory
            livekit::webrtc::native::yuv_helper::nv12_to_abgr(yp, w, &uv[..px / 2], w, &mut out, w * 4, w as i32, h as i32);
            Some((out, w, h))
        }
        FrameFormat::RAWRGB => {
            let mut out = vec![255u8; px * 4];
            for (i, p) in data.chunks_exact(3).take(px).enumerate() {
                out[i * 4..i * 4 + 3].copy_from_slice(p);
            }
            Some((out, w, h))
        }
        FrameFormat::GRAY => {
            let mut out = vec![255u8; px * 4];
            for (i, g) in data.iter().take(px).enumerate() {
                out[i * 4] = *g;
                out[i * 4 + 1] = *g;
                out[i * 4 + 2] = *g;
            }
            Some((out, w, h))
        }
        _ => None,
    }
}

/// The smoothest sensible mode: at least 24 fps first, then the largest picture up to 720p,
/// then no more than 30 fps (more only costs CPU), then the cheapest format to decode.
const MAX_HEIGHT: u32 = 720;

/// Sorts modes best first; `cost` is higher for formats that are cheaper to decode.
pub(crate) fn rank(fps: u32, w: u32, h: u32, cost: u32) -> impl Ord {
    let fits = h <= MAX_HEIGHT;
    // fitting modes by size (largest first); oversized ones after, smallest first
    let size = if fits { u32::MAX - h * 10_000 - w } else { h };
    (fps < 24, !fits, size, fps.max(30), std::cmp::Reverse(cost))
}

/// Every usable mode, best first.
#[cfg(any(test, not(target_os = "linux")))]
fn rank_formats(formats: &[CameraFormat]) -> Vec<CameraFormat> {
    let cost = |f: FrameFormat| match f {
        FrameFormat::NV12 => 3,
        FrameFormat::MJPEG => 2,
        FrameFormat::YUYV => 1,
        _ => 0,
    };
    let mut usable: Vec<CameraFormat> = formats.iter().copied().filter(|f| cost(f.format()) > 0 && f.frame_rate() > 0).collect();
    usable.sort_by_key(|f| {
        rank(f.frame_rate(), f.resolution().width(), f.resolution().height(), cost(f.format()))
    });
    usable.dedup();
    usable
}

#[cfg(test)]
fn pick_format(formats: &[CameraFormat]) -> Option<CameraFormat> {
    rank_formats(formats).first().copied()
}

fn clamp(v: f32) -> u8 {
    v.max(0.0).min(255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use nokhwa::utils::Resolution;

    fn f(w: u32, h: u32, fmt: FrameFormat, fps: u32) -> CameraFormat {
        CameraFormat::new(Resolution::new(w, h), fmt, fps)
    }

    #[test]
    fn picks_smooth_720p_not_heavy_1080p60() {
        let formats = [
            f(1920, 1080, FrameFormat::MJPEG, 60),
            f(1280, 720, FrameFormat::YUYV, 10),
            f(1280, 720, FrameFormat::MJPEG, 30),
            f(1280, 720, FrameFormat::MJPEG, 60),
            f(960, 540, FrameFormat::MJPEG, 30),
            f(640, 480, FrameFormat::YUYV, 30),
        ];
        assert_eq!(pick_format(&formats), Some(f(1280, 720, FrameFormat::MJPEG, 30)));
    }

    #[test]
    fn prefers_frame_rate_over_size() {
        let formats = [f(1280, 720, FrameFormat::YUYV, 10), f(640, 480, FrameFormat::YUYV, 30)];
        assert_eq!(pick_format(&formats), Some(f(640, 480, FrameFormat::YUYV, 30)));
    }

    #[test]
    fn ranks_fallbacks_in_order() {
        let formats = [
            f(1920, 1080, FrameFormat::MJPEG, 30),
            f(1280, 720, FrameFormat::MJPEG, 30),
            f(1280, 720, FrameFormat::YUYV, 10),
            f(640, 480, FrameFormat::YUYV, 30),
        ];
        let r = rank_formats(&formats);
        assert_eq!(r[0], f(1280, 720, FrameFormat::MJPEG, 30));
        assert_eq!(r[1], f(640, 480, FrameFormat::YUYV, 30));
        assert_eq!(r[2], f(1920, 1080, FrameFormat::MJPEG, 30));
        assert_eq!(r[3], f(1280, 720, FrameFormat::YUYV, 10));
    }
}
