//! The webcam, natively (Media Foundation on Windows, V4L2 on Linux) through nokhwa.
//! A capture thread decodes each picture to RGBA and hands it to a callback.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use std::thread::JoinHandle;

use nokhwa::pixel_format::RgbFormat;
use nokhwa::utils::{
    ApiBackend, CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType,
};
use nokhwa::Camera as NCamera;

use crate::model::{MediaDevice, Picture};

pub type PictureSink = Arc<dyn Fn(Picture) + Send + Sync>;

pub struct Camera {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Camera {
    pub fn list() -> Vec<MediaDevice> {
        match nokhwa::query(ApiBackend::Auto) {
            Ok(list) => list
                .into_iter()
                .map(|c| MediaDevice { id: c.index().to_string(), name: c.human_name() })
                .collect(),
            Err(_) => Vec::new(),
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
            None => CameraIndex::Index(0),
        };
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let stop2 = stop.clone();
        let thread = std::thread::Builder::new()
            .name("hearth-camera".into())
            .spawn(move || {
                // Open with the camera's default, then pick a smooth format ourselves: nokhwa's
                // "Closest" needs an exact 1280x720 MJPEG mode and otherwise fell back to the
                // highest frame rate (often 1080p MJPEG at 60 fps: far too heavy to decode and
                // encode on the CPU, which made sent video slow and choppy).
                let opened = Instant::now();
                let mut cam = match NCamera::new(index, RequestedFormat::new::<RgbFormat>(RequestedFormatType::None)) {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = ready_tx.send(Err(message(&e.to_string())));
                        return;
                    }
                };
                if let Ok(formats) = cam.compatible_camera_formats() {
                    if let Some(best) = pick_format(&formats) {
                        if let Err(e) = cam.set_camera_requset(RequestedFormat::new::<RgbFormat>(RequestedFormatType::Exact(best))) {
                            log::warn!("camera: could not select {best}: {e}");
                        }
                    }
                }
                log::info!("camera: using {} (opened in {} ms)", cam.camera_format(), opened.elapsed().as_millis());
                if let Err(e) = cam.open_stream() {
                    let _ = ready_tx.send(Err(message(&e.to_string())));
                    return;
                }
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

fn message(raw: &str) -> String {
    let lower = raw.to_lowercase();
    if lower.contains("no device") || lower.contains("not found") || lower.contains("index") {
        "No camera was found.".into()
    } else if lower.contains("busy") || lower.contains("in use") || lower.contains("access") {
        "Your camera is being used by another app.".into()
    } else {
        format!("Your camera could not be opened ({raw}).")
    }
}

/// Raw camera bytes to RGBA (MJPEG through zune-jpeg, the uncompressed formats by hand), so no
/// C JPEG library is linked next to the one inside WebRTC.
fn to_rgba(format: FrameFormat, data: &[u8], w: u32, h: u32) -> Option<(Vec<u8>, u32, u32)> {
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

fn pick_format(formats: &[CameraFormat]) -> Option<CameraFormat> {
    let cost = |f: FrameFormat| match f {
        FrameFormat::NV12 => 3,
        FrameFormat::MJPEG => 2,
        FrameFormat::YUYV => 1,
        _ => 0,
    };
    let usable: Vec<&CameraFormat> = formats.iter().filter(|f| cost(f.format()) > 0 && f.frame_rate() > 0).collect();
    let within = usable.iter().filter(|f| f.resolution().height() <= MAX_HEIGHT).max_by_key(|f| {
        let fps = f.frame_rate();
        (fps >= 24, f.resolution().height(), f.resolution().width(), std::cmp::Reverse(fps.max(30)), cost(f.format()))
    });
    within
        .or_else(|| usable.iter().min_by_key(|f| (f.frame_rate() < 24, f.resolution().height(), std::cmp::Reverse(cost(f.format())))))
        .map(|f| **f)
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
}
