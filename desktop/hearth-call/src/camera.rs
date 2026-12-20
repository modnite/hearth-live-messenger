//! The webcam, natively (Media Foundation on Windows, V4L2 on Linux) through nokhwa.
//! A capture thread decodes each picture to RGBA and hands it to a callback.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

use nokhwa::pixel_format::RgbFormat;
use nokhwa::utils::{
    ApiBackend, CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType, Resolution,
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

    /// Opens the camera (None = the first) at up to 1280x720 and starts delivering pictures.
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
                // Closest to 720p at 30 fps the camera offers; MJPEG or YUYV are both fine.
                let wanted = RequestedFormat::new::<RgbFormat>(RequestedFormatType::Closest(CameraFormat::new(
                    Resolution::new(1280, 720),
                    FrameFormat::MJPEG,
                    30,
                )));
                let mut cam = match NCamera::new(index.clone(), wanted) {
                    Ok(c) => c,
                    Err(_) => match NCamera::new(
                        index,
                        RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestFrameRate),
                    ) {
                        Ok(c) => c,
                        Err(e) => {
                            let _ = ready_tx.send(Err(message(&e.to_string())));
                            return;
                        }
                    },
                };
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
            if data.len() < px * 3 / 2 {
                return None;
            }
            let (yp, uv) = data.split_at(px);
            let mut out = vec![255u8; px * 4];
            for row in 0..h as usize {
                for col in 0..w as usize {
                    let y = yp[row * w as usize + col] as f32;
                    let c = (row / 2) * w as usize + (col / 2) * 2;
                    let (u, v) = (uv[c] as f32 - 128.0, uv[c + 1] as f32 - 128.0);
                    let o = (row * w as usize + col) * 4;
                    out[o] = clamp(y + 1.402 * v);
                    out[o + 1] = clamp(y - 0.344 * u - 0.714 * v);
                    out[o + 2] = clamp(y + 1.772 * u);
                }
            }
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

fn clamp(v: f32) -> u8 {
    v.max(0.0).min(255.0) as u8
}
