//! The pictures a camera sends, whatever their format, as the I420 that the video encoder takes. They stay in the
//! camera's own kind of colours all the way: a detour over RGB costs more than reading the picture.

use livekit::webrtc::native::yuv_helper;
use livekit::webrtc::prelude::{I420Buffer, VideoBuffer};
use zune_jpeg::zune_core::colorspace::ColorSpace;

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

fn half(n: usize) -> usize {
    n.div_ceil(2)
}

/// Fills a new picture row by row: `y(row, line)`, and `uv(row, u, v)` for every second row.
fn filled(w: usize, h: usize, mut y: impl FnMut(usize, &mut [u8]), mut uv: impl FnMut(usize, &mut [u8], &mut [u8])) -> I420Buffer {
    let mut out = I420Buffer::new(w as u32, h as u32);
    let (sy, su, sv) = out.strides();
    let (py, pu, pv) = out.data_mut();
    for (r, line) in py.chunks_mut(sy as usize).take(h).enumerate() {
        y(r, &mut line[..w]);
    }
    for (r, (u, v)) in pu.chunks_mut(su as usize).zip(pv.chunks_mut(sv as usize)).take(half(h)).enumerate() {
        uv(r, &mut u[..half(w)], &mut v[..half(w)]);
    }
    out
}

/// zune-jpeg, so no C JPEG library is linked next to the one inside WebRTC.
fn jpeg(data: &[u8]) -> Option<I420Buffer> {
    use zune_jpeg::zune_core::bytestream::ZCursor;
    let mut decoder = zune_jpeg::JpegDecoder::new(ZCursor::new(data));
    decoder.decode_headers().ok()?;
    let (w, h) = decoder.info().map(|i| (i.width as usize, i.height as usize))?;
    let colour = decoder.input_colorspace();
    let mut raw = decoder.raw_output();
    let planes = raw.layout()?;
    let shape = |i: usize| (planes[i].width, planes[i].height);
    let (whole, wide, small) = ((w, h), (half(w), h), (half(w), half(h)));
    let known = colour == Some(ColorSpace::YCbCr) && raw.num_components() == Some(3) && shape(0) == whole && shape(1) == shape(2) && [whole, wide, small].contains(&shape(1));
    if w < 2 || h < 2 {
        return None;
    }
    if !known {
        return jpeg_over_rgb(data); // grey, or colours put together in a way no webcam is known to use
    }
    let mut out = I420Buffer::new(w as u32, h as u32);
    let (sy, su, sv) = out.strides();
    let (y, u, v) = out.data_mut();
    if shape(1) == small {
        raw.decode_into_planes_strided(&mut [&mut *y, &mut *u, &mut *v], &[sy as usize, su as usize, sv as usize]).ok()?;
    } else {
        let (cw, ch) = shape(1);
        let (mut fu, mut fv) = (vec![0u8; cw * ch], vec![0u8; cw * ch]);
        raw.decode_into_planes_strided(&mut [&mut *y, &mut fu, &mut fv], &[sy as usize, cw, cw]).ok()?;
        for (from, to, stride) in [(&fu, &mut *u, su as usize), (&fv, &mut *v, sv as usize)] {
            for (r, line) in to.chunks_mut(stride).take(half(h)).enumerate() {
                let up = &from[2 * r * cw..][..cw];
                let low = &from[(2 * r + 1).min(ch - 1) * cw..][..cw];
                if cw == half(w) {
                    average(up, low, line);
                } else {
                    for (x, o) in line.iter_mut().take(half(w)).enumerate() {
                        let next = (2 * x + 1).min(cw - 1);
                        *o = ((up[2 * x] as u16 + up[next] as u16 + low[2 * x] as u16 + low[next] as u16 + 2) / 4) as u8;
                    }
                }
            }
        }
    }
    // JPEG has black at 0 and white at 255; video has them at 16 and 235, and its colours are as much weaker
    y.iter_mut().for_each(|p| *p = ((*p as u16 * 220 + 128) >> 8) as u8 + 16);
    for plane in [u, v] {
        plane.iter_mut().for_each(|p| *p = ((*p as u16 * 225 + 4096) >> 8) as u8);
    }
    Some(out)
}

fn average(a: &[u8], b: &[u8], out: &mut [u8]) {
    for ((o, a), b) in out.iter_mut().zip(a).zip(b) {
        *o = ((*a as u16 + *b as u16 + 1) >> 1) as u8;
    }
}

fn jpeg_over_rgb(data: &[u8]) -> Option<I420Buffer> {
    use zune_jpeg::zune_core::{bytestream::ZCursor, options::DecoderOptions};
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(data), options);
    let pixels = decoder.decode().ok()?;
    let info = decoder.info()?;
    Some(from_rgba(&pixels, info.width as u32, info.height as u32))
}

pub fn from_rgba(rgba: &[u8], w: u32, h: u32) -> I420Buffer {
    let mut out = I420Buffer::new(w, h);
    let (sy, su, sv) = out.strides();
    let (y, u, v) = out.data_mut();
    // libyuv; its "ABGR" is R,G,B,A in memory
    yuv_helper::abgr_to_i420(rgba, w * 4, y, sy, u, su, v, sv, w as i32, h as i32);
    out
}

/// Pictures of `N` bytes a pixel, blue green red or the other way round.
fn from_rgb<const N: usize>(data: &[u8], w: usize, h: usize, stride: usize, blue_first: bool) -> Option<I420Buffer> {
    let stride = stride.max(w * N);
    if data.len() < stride * (h - 1) + w * N {
        return None;
    }
    let mut rgba = vec![255u8; w * h * 4];
    for (out, line) in rgba.chunks_exact_mut(w * 4).zip(data.chunks(stride)) {
        for (o, p) in out.chunks_exact_mut(4).zip(line.chunks_exact(N)) {
            let [r, g, b] = if blue_first { [p[2], p[1], p[0]] } else { [p[0], p[1], p[2]] };
            o[..3].copy_from_slice(&[r, g, b]);
        }
    }
    Some(from_rgba(&rgba, w as u32, h as u32))
}

/// Two pixels share their colours, `Y` says where in each pair of bytes the brightness is.
/// V4L2's YUV has black at 16 and white at 235 (as in video) unless a driver says otherwise.
fn packed<const Y: usize>(data: &[u8], w: usize, h: usize, stride: usize) -> Option<I420Buffer> {
    let stride = stride.max(w * 2);
    if w % 2 != 0 || data.len() < stride * (h - 1) + w * 2 {
        return None;
    }
    let row = |r: usize| &data[r * stride..][..w * 2];
    Some(filled(
        w,
        h,
        |r, y| y.iter_mut().zip(row(r).chunks_exact(2)).for_each(|(o, p)| *o = p[Y]),
        |r, u, v| {
            let (up, low) = (row(2 * r), row((2 * r + 1).min(h - 1)));
            for ((u, v), (a, b)) in u.iter_mut().zip(v).zip(up.chunks_exact(4).zip(low.chunks_exact(4))) {
                *u = ((a[1 - Y] as u16 + b[1 - Y] as u16 + 1) >> 1) as u8;
                *v = ((a[3 - Y] as u16 + b[3 - Y] as u16 + 1) >> 1) as u8;
            }
        },
    ))
}

/// The brightness first, then the colours: in one piece (U and V in turn) or in two.
fn planar(four: &[u8; 4], data: &[u8], w: usize, h: usize, stride: usize) -> Option<I420Buffer> {
    let stride = stride.max(w);
    let (cw, ch) = (w / 2, h / 2);
    let together = four == b"NV12";
    let cs = if together { stride } else { stride / 2 };
    let (first, second) = (stride * h, stride * h + cs * ch);
    let end = if together { first + cs * (ch - 1) + w } else { second + cs * (ch - 1) + cw };
    if w % 2 != 0 || h % 2 != 0 || data.len() < end {
        return None;
    }
    let (at_u, at_v) = if four == b"YV12" { (second, first) } else { (first, second) };
    Some(filled(
        w,
        h,
        |r, y| y.copy_from_slice(&data[r * stride..][..w]),
        |r, u, v| {
            if together {
                for ((u, v), p) in u.iter_mut().zip(v).zip(data[first + r * cs..][..w].chunks_exact(2)) {
                    (*u, *v) = (p[0], p[1]);
                }
            } else {
                u.copy_from_slice(&data[at_u + r * cs..][..cw]);
                v.copy_from_slice(&data[at_v + r * cs..][..cw]);
            }
        },
    ))
}

fn turned(mut from: I420Buffer) -> I420Buffer {
    let (w, h) = (from.width() as usize, from.height() as usize);
    let (sy, su, sv) = from.strides();
    let (y, u, v) = from.data_mut();
    let row = |plane: &[u8], stride: u32, r: usize, out: &mut [u8]| out.copy_from_slice(&plane[r * stride as usize..][..out.len()]);
    filled(w, h, |r, o| row(y, sy, h - 1 - r, o), |r, ou, ov| {
        row(u, su, half(h) - 1 - r, ou);
        row(v, sv, half(h) - 1 - r, ov);
    })
}

/// One camera buffer as I420. None for a broken one.
pub fn to_i420(f: &Layout, data: &[u8]) -> Option<I420Buffer> {
    let (w, h, stride) = (f.width as usize, f.height as usize, f.stride as usize);
    if w < 2 || h < 2 {
        return None;
    }
    let picture = match &f.four {
        b"MJPG" | b"JPEG" => jpeg(data),
        b"YUYV" => packed::<0>(data, w, h, stride),
        b"UYVY" => packed::<1>(data, w, h, stride),
        b"RGB3" => from_rgb::<3>(data, w, h, stride, false),
        b"BGR3" => from_rgb::<3>(data, w, h, stride, true),
        b"BGR4" => from_rgb::<4>(data, w, h, stride, true),
        b"NV12" | b"YU12" | b"YV12" => planar(&f.four, data, w, h, stride),
        _ => None,
    }?;
    Some(if f.bottom_up { turned(picture) } else { picture })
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
            let mut made = to_i420(&f, &data).unwrap_or_else(|| panic!("{:?}", std::str::from_utf8(four)));
            let p = crate::screen::picture_in(&mut made, (w, h));
            let rgba = &p.rgba;
            assert_eq!((p.width, p.height, rgba.len()), (w, h, 32));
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
        let made = to_i420(&f, &[[10; 6], [200; 6]].concat()).unwrap();
        let (y, stride) = (made.data().0, made.strides().0 as usize);
        assert!(y[0] > 150 && y[stride] < 50, "{} {}", y[0], y[stride]);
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
                std::hint::black_box(to_i420(&f, &data)).unwrap();
            }
            println!("{}: {:.2} ms", String::from_utf8_lossy(four), began.elapsed().as_secs_f64() * 20.0);
        }
        // HEARTH_TEST_CAMERA: a folder of .jpg files, as for the test camera
        let files = std::env::var("HEARTH_TEST_CAMERA").ok().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten();
        let pictures: Vec<_> = files.take(50).filter_map(|f| std::fs::read(f.path()).ok()).collect();
        let began = std::time::Instant::now();
        for p in &pictures {
            std::hint::black_box(jpeg(p)).unwrap();
        }
        println!("MJPG: {:.2} ms", began.elapsed().as_secs_f64() * 1000.0 / pictures.len().max(1) as f64);
    }
}
