//! The pictures a camera sends, whatever their format, as RGBA.

use livekit::webrtc::native::yuv_helper;
use livekit::webrtc::video_frame::native::VideoFrameBufferExt;
use livekit::webrtc::video_frame::{I420Buffer, VideoFormatType};

/// How a camera's pictures lie in memory. Formats go by their V4L2 names on both systems; "BGR4" is 32-bit BGR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub four: [u8; 4],
    pub width: u32,
    pub height: u32,
    /// Bytes from one row to the next; 0 when the rows follow each other directly.
    pub stride: u32,
    /// The last row comes first, as in Windows bitmaps.
    pub bottom_up: bool,
}

/// How cheap a format is to read (0: not at all).
pub fn cost(four: &[u8; 4]) -> u32 {
    match four {
        b"NV12" | b"YU12" | b"YV12" => 3,
        b"MJPG" | b"JPEG" => 2,
        b"YUYV" | b"UYVY" | b"RGB3" | b"BGR3" | b"BGR4" => 1,
        _ => 0,
    }
}

/// zune-jpeg, so no C JPEG library is linked next to the one inside WebRTC.
fn jpeg(data: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    use zune_jpeg::zune_core::{colorspace::ColorSpace, options::DecoderOptions};
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(data, options);
    let pixels = decoder.decode().ok()?;
    let info = decoder.info()?;
    Some((pixels, info.width as u32, info.height as u32))
}

fn rgb(data: &[u8]) -> Vec<u8> {
    data.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect()
}

/// Rows without gaps, an even width and height.
fn nv12(data: &[u8], w: u32, h: u32) -> Option<(Vec<u8>, u32, u32)> {
    let px = (w * h) as usize;
    if data.len() < px * 3 / 2 || w % 2 != 0 || h % 2 != 0 {
        return None;
    }
    let (y, uv) = data.split_at(px);
    let mut out = vec![255u8; px * 4];
    // libyuv; its "ABGR" is R,G,B,A in memory
    yuv_helper::nv12_to_abgr(y, w, &uv[..px / 2], w, &mut out, w * 4, w as i32, h as i32);
    Some((out, w, h))
}

/// Makes a picture `height` rows high (libyuv).
pub fn shrink(rgba: &[u8], w: u32, h: u32, height: u32) -> (Vec<u8>, u32, u32) {
    let width = (w as u64 * height as u64 / h as u64) as u32 & !1;
    let mut full = I420Buffer::new(w, h);
    let (sy, su, sv) = full.strides();
    let (y, u, v) = full.data_mut();
    yuv_helper::abgr_to_i420(rgba, w * 4, y, sy, u, su, v, sv, w as i32, h as i32);
    let small = full.scale(width as i32, height as i32);
    let mut out = vec![255u8; (width * height * 4) as usize];
    small.to_argb(VideoFormatType::ABGR, &mut out, width * 4, width as i32, height as i32);
    (out, width, height)
}

/// Copies `rows` rows of `width` bytes out of rows that are `stride` apart.
fn tight(data: &[u8], stride: usize, width: usize, rows: usize) -> Option<Vec<u8>> {
    let stride = stride.max(width);
    if data.len() < stride * rows.saturating_sub(1) + width {
        return None;
    }
    let mut out = Vec::with_capacity(width * rows);
    for r in 0..rows {
        out.extend_from_slice(&data[r * stride..r * stride + width]);
    }
    Some(out)
}

/// V4L2's YUV has black at 16 and white at 235 (as in video) unless a driver says otherwise.
fn yuyv(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() * 2);
    for p in data.chunks_exact(4) {
        let (u, v) = (p[1] as i32 - 128, p[3] as i32 - 128);
        for y in [p[0], p[2]] {
            let y = (y as i32 - 16) * 298 + 128;
            out.extend([y + 409 * v, y - 100 * u - 208 * v, y + 516 * u].map(|c| (c >> 8).clamp(0, 255) as u8));
            out.push(255);
        }
    }
    out
}

/// One camera buffer as RGBA. None for a broken one.
pub fn to_rgba(f: &Layout, data: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let (w, h) = (f.width as usize, f.height as usize);
    let stride = f.stride as usize;
    if w < 2 || h < 2 {
        return None;
    }
    let picture = match &f.four {
        b"MJPG" | b"JPEG" => jpeg(data),
        b"YUYV" => Some((yuyv(&tight(data, stride, w * 2, h)?), f.width, f.height)),
        b"UYVY" => {
            let mut d = tight(data, stride, w * 2, h)?;
            d.chunks_exact_mut(2).for_each(|p| p.swap(0, 1));
            Some((yuyv(&d), f.width, f.height))
        }
        b"RGB3" => Some((rgb(&tight(data, stride, w * 3, h)?), f.width, f.height)),
        b"BGR3" => {
            let mut d = tight(data, stride, w * 3, h)?;
            d.chunks_exact_mut(3).for_each(|p| p.swap(0, 2));
            Some((rgb(&d), f.width, f.height))
        }
        b"BGR4" => {
            let mut d = tight(data, stride, w * 4, h)?;
            d.chunks_exact_mut(4).for_each(|p| {
                p.swap(0, 2);
                p[3] = 255;
            });
            Some((d, f.width, f.height))
        }
        b"NV12" => {
            let stride = stride.max(w);
            let mut d = tight(data, stride, w, h)?;
            d.extend(tight(data.get(stride * h..)?, stride, w, h / 2)?);
            nv12(&d, f.width, f.height)
        }
        four @ (b"YU12" | b"YV12") => {
            let stride = stride.max(w);
            let (cw, ch, cs) = (w / 2, h / 2, stride / 2);
            let mut d = tight(data, stride, w, h)?;
            let first = tight(data.get(stride * h..)?, cs, cw, ch)?;
            let second = tight(data.get(stride * h + cs * ch..)?, cs, cw, ch)?;
            let (u, v) = if four == b"YU12" { (first, second) } else { (second, first) };
            d.extend(u.iter().zip(&v).flat_map(|(u, v)| [*u, *v]));
            nv12(&d, f.width, f.height)
        }
        _ => None,
    }?;
    if f.bottom_up {
        let row = picture.1 as usize * 4;
        let turned = picture.0.chunks_exact(row).rev().flatten().copied().collect();
        return Some((turned, picture.1, picture.2));
    }
    Some(picture)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same solid colour must come out of every format, also with padded rows.
    #[test]
    fn every_format_gives_the_same_colour() {
        let (w, h) = (4u32, 2u32);
        let (y, u, v) = (120u8, 90u8, 200u8);
        let make = |four: &[u8; 4], stride: u32, data: Vec<u8>| {
            let f = Layout { four: *four, width: w, height: h, stride, bottom_up: false };
            let (rgba, pw, ph) = to_rgba(&f, &data).unwrap_or_else(|| panic!("{:?}", std::str::from_utf8(four)));
            assert_eq!((pw, ph, rgba.len()), (w, h, 32));
            assert!(rgba.chunks(4).all(|p| p == &rgba[..4]), "{four:?} {rgba:?}");
            // the two converters round differently
            assert!(rgba.iter().zip([236u8, 77, 45, 255]).all(|(a, b)| a.abs_diff(b) <= 3), "{four:?} {rgba:?}");
        };
        let row = |px: [u8; 4], pad: usize| [px.as_slice(), &px, &vec![7u8; pad]].concat();
        make(b"YUYV", 8, row([y, u, y, v], 0).repeat(2));
        let want = [236, 77, 45];
        make(b"YUYV", 12, row([y, u, y, v], 4).repeat(2));
        make(b"UYVY", 8, row([u, y, v, y], 0).repeat(2));
        let luma = |pad: usize| [vec![y; 4], vec![7; pad]].concat().repeat(2);
        make(b"NV12", 4, [luma(0), vec![u, v, u, v]].concat());
        make(b"NV12", 6, [luma(2), vec![u, v, u, v, 7, 7]].concat());
        make(b"YU12", 4, [luma(0), vec![u, u, v, v]].concat());
        make(b"YV12", 4, [luma(0), vec![v, v, u, u]].concat());
        make(b"YU12", 6, [luma(2), vec![u, u, 7, v, v, 7]].concat());
        make(b"RGB3", 12, [want, want, want, want].concat().repeat(2));
        let bgr = [want[2], want[1], want[0]];
        make(b"BGR3", 12, [bgr, bgr, bgr, bgr].concat().repeat(2));
        let bgr4 = [want[2], want[1], want[0], 0];
        make(b"BGR4", 16, bgr4.repeat(8));
    }

    #[test]
    fn bottom_up_rows_are_turned() {
        let f = Layout { four: *b"RGB3", width: 2, height: 2, stride: 6, bottom_up: true };
        let (rgba, ..) = to_rgba(&f, &[1, 1, 1, 1, 1, 1, 9, 9, 9, 9, 9, 9]).unwrap();
        assert_eq!((rgba[0], rgba[8]), (9, 1));
    }

    #[test]
    fn shrinks_full_hd() {
        let (rgba, w, h) = shrink(&[200, 60, 30, 255].repeat(1920 * 1080), 1920, 1080, 720);
        assert_eq!((w, h, rgba.len()), (1280, 720, 1280 * 720 * 4));
        assert!(rgba.chunks(4).all(|p| p[0].abs_diff(200) < 5 && p[1].abs_diff(60) < 5 && p[2].abs_diff(30) < 5 && p[3] == 255));
    }

    /// cargo test --release -p hearth-call speed -- --ignored --nocapture
    #[test]
    #[ignore = "measures"]
    fn speed() {
        for (four, bytes) in [(b"NV12", 3), (b"YU12", 3), (b"YUYV", 4), (b"BGR3", 6), (b"BGR4", 8)] {
            let f = Layout { four: *four, width: 1280, height: 720, stride: 0, bottom_up: false };
            let data = vec![100u8; 1280 * 720 * bytes / 2];
            let began = std::time::Instant::now();
            for _ in 0..50 {
                std::hint::black_box(to_rgba(&f, &data)).unwrap();
            }
            println!("{}: {:.2} ms", String::from_utf8_lossy(four), began.elapsed().as_secs_f64() * 20.0);
        }
        let full = vec![100u8; 1920 * 1080 * 4];
        let began = std::time::Instant::now();
        for _ in 0..50 {
            std::hint::black_box(shrink(&full, 1920, 1080, 720));
        }
        println!("shrink 1080p: {:.2} ms", began.elapsed().as_secs_f64() * 20.0);
    }
}
