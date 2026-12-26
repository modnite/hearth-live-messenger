// Copyright © SixtyFPS GmbH <info@slint.dev>
// SPDX-License-Identifier: GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0

//! Added by Hearth: smooth scaling for pictures. The renderer picks one source pixel per screen pixel, which leaves photos grainy and
//! small text in screenshots broken. Here every screen pixel is the average of the source pixels it covers, and an enlarged picture is
//! blended between its pixels. That is slow, so a scaled picture is kept (`Kept`) and copied for as long as it is on screen: without it,
//! scrolling a chat smoothed every photo and avatar again for each step.

use super::draw_functions::{PremultipliedRgbaColor, TargetPixel};
use super::scene::{SceneTexture, SceneTextureExtra, SharedBufferData};
use super::target_pixel_buffer::{DrawTextureArgs, TextureDataContainer};
use super::{Fixed, PhysicalRect, RenderingRotation};
use alloc::vec::Vec;
use i_slint_core::graphics::{SharedImageBuffer, TexturePixelFormat};

/// The most screen pixels a kept picture has. A larger one (a photo zoomed in) is smoothed as it is drawn.
const LARGEST: usize = 1 << 20;
/// All kept pictures of a window together, in pixels: 24 MB.
const ROOM: usize = 6 << 20;
/// A picture not drawn for this many frames is let go.
const UNUSED: u32 = 120;

/// A picture at the size it has on screen.
struct Small {
    /// Holding on to it keeps its address from being given to another picture.
    source: SharedImageBuffer,
    source_rect: PhysicalRect,
    width: usize,
    height: usize,
    pixels: Vec<PremultipliedRgbaColor>,
    /// The rows that are drawn. A photo that scrolls into view is smoothed row by row.
    done: Vec<bool>,
    used: u32,
}

/// The scaled pictures of a window.
#[derive(Default)]
pub(crate) struct Kept {
    pictures: Vec<Small>,
    frame: u32,
}

fn bytes(b: &SharedImageBuffer) -> Option<&[u8]> {
    match b {
        SharedImageBuffer::RGB8(b) => Some(b.as_bytes()),
        SharedImageBuffer::RGBA8(b) => Some(b.as_bytes()),
        _ => None,
    }
}

impl Kept {
    pub(crate) fn next_frame(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        let frame = self.frame;
        self.pictures.retain(|p| frame.wrapping_sub(p.used) <= UNUSED);
    }

    /// The part of `args` inside `clip`, ready to be copied, and where it goes. None when this isn't a picture to smooth.
    pub(crate) fn scaled(
        &mut self,
        args: &DrawTextureArgs,
        clip: &PhysicalRect,
    ) -> Option<(SceneTexture<'_>, PhysicalRect)> {
        let TextureDataContainer::Shared {
            buffer: SharedBufferData::SharedImage(source),
            source_rect,
        } = &args.data
        else {
            return None;
        };
        let address = bytes(source)?.as_ptr();
        let (width, height) = (args.dst_width, args.dst_height);
        if args.tiling.is_some()
            || args.colorize.is_some_and(|c| c.alpha() != 0)
            || args.rotation != RenderingRotation::NoRotation
            || width == 0
            || height == 0
            || width.checked_mul(height)? > LARGEST
        {
            return None;
        }
        let (texture, geometry) = SceneTexture::from_target_texture(args, clip)?;
        if geometry.is_empty() {
            return None;
        }
        let left = usize::try_from(geometry.origin.x as isize - args.dst_x).ok()?;
        let top = usize::try_from(geometry.origin.y as isize - args.dst_y).ok()?;
        let (across, down) = (geometry.size.width as usize, geometry.size.height as usize);

        let found = self.pictures.iter().position(|p| {
            bytes(&p.source).is_some_and(|b| b.as_ptr() == address)
                && p.source.size() == source.size()
                && p.source_rect == *source_rect
                && (p.width, p.height) == (width, height)
        });
        let size = texture.source_size().cast::<i32>();
        let (dx, dy) = (
            Fixed::<i32, 8>::from_fixed(texture.extra.dx),
            Fixed::<i32, 8>::from_fixed(texture.extra.dy),
        );
        let draw = |out: &mut [PremultipliedRgbaColor], row: usize| {
            line(
                out,
                texture.data,
                texture.format,
                texture.pixel_stride as usize,
                (size.width, size.height),
                0xff,
                (Fixed::default(), dy * row as i32),
                (dx, dy),
            )
        };
        let index = match found {
            Some(i) => i,
            None => {
                let mut pixels = alloc::vec![PremultipliedRgbaColor::default(); width * height];
                let mut done = alloc::vec![false; height];
                if !draw(&mut pixels[top * width..][..width], top) {
                    return None;
                }
                done[top] = true;
                let mut held: usize = self.pictures.iter().map(|p| p.pixels.len()).sum();
                while held + pixels.len() > ROOM {
                    let frame = self.frame;
                    let oldest = (0..self.pictures.len())
                        .max_by_key(|i| frame.wrapping_sub(self.pictures[*i].used))?;
                    held -= self.pictures.swap_remove(oldest).pixels.len();
                }
                self.pictures.push(Small {
                    source: source.clone(),
                    source_rect: *source_rect,
                    width,
                    height,
                    pixels,
                    done,
                    used: self.frame,
                });
                self.pictures.len() - 1
            }
        };
        let p = &mut self.pictures[index];
        p.used = self.frame;
        for row in top..top + down {
            if !p.done[row] {
                p.done[row] = draw(&mut p.pixels[row * width..][..width], row);
            }
        }
        let one = Fixed::from_integer(1);
        let part = &p.pixels[top * width + left..][..(down - 1) * width + across];
        Some((
            SceneTexture {
                data: bytemuck::cast_slice(part),
                format: TexturePixelFormat::RgbaPremultiplied,
                pixel_stride: width as u16,
                extra: SceneTextureExtra {
                    dx: one,
                    dy: one,
                    off_x: Fixed::default(),
                    off_y: Fixed::default(),
                    ..texture.extra
                },
            },
            geometry,
        ))
    }
}

/// The source pixels under one screen pixel that starts at `at` (1/256 px) and is `step` wide, with their shares, which add up to 65536.
fn cover(at: i64, step: i64, size: i64, mut each: impl FnMut(usize, u32)) {
    // a pixel narrower than the source's is widened to one of them, which blends the nearest two
    let width = step.max(256);
    let from = at + step / 2 - width / 2;
    let to = from + width;
    let mut left = 65536;
    let mut p = from >> 8;
    while p << 8 < to {
        let part = to.min((p + 1) << 8) - from.max(p << 8);
        let last = (p + 1) << 8 >= to;
        let share = if last { left } else { part * 65536 / width };
        left -= share;
        each(p.clamp(0, size - 1) as usize, share as u32);
        p += 1;
    }
}

/// Draws one line of a scaled picture. `x` and `y` are where it starts in the source, `dx` and `dy` the source pixels per screen pixel.
/// False when this isn't a picture to smooth: it is a tile, or not scaled at all.
pub(super) fn line(
    out: &mut [impl TargetPixel],
    data: &[u8],
    format: TexturePixelFormat,
    stride: usize,
    (width, height): (i32, i32),
    alpha: u8,
    (x, y): (Fixed<i32, 8>, Fixed<i32, 8>),
    (dx, dy): (Fixed<i32, 8>, Fixed<i32, 8>),
) -> bool {
    let bpp = match format {
        // the only enlarged one is the QR code, whose squares stay sharp
        TexturePixelFormat::Rgb if dx.0 >= 256 => 3,
        // (calls hand over their pictures premultiplied: many a second, which this would slow down)
        TexturePixelFormat::Rgba => 4,
        _ => return false,
    };
    let (x, y, dx, dy) = (x.0 as i64, y.0 as i64, dx.0 as i64, dy.0 as i64);
    let (w, h) = (width as i64, height as i64);
    let end = x + dx * out.len() as i64;
    // a rounding step off its own size counts as not scaled
    if ((dx - 256).abs() <= 1 && (dy - 256).abs() <= 1)
        || w == 0
        || h == 0
        || end > (w << 8) + dx
        || y >= h << 8
    {
        return false;
    }
    let first = ((x >> 8) - 1).clamp(0, w - 1) as usize;
    let last = ((end >> 8) + 1).clamp(0, w - 1) as usize;

    // the rows this line covers, added up
    let mut sums: Vec<u32> = alloc::vec![0; (last + 1 - first) * bpp];
    let mut opaque = true;
    cover(y, dy, h, |row, share| {
        let row = &data[(row * stride + first) * bpp..][..sums.len()];
        if bpp == 3 {
            sums.iter_mut()
                .zip(row)
                .for_each(|(s, p)| *s += *p as u32 * share);
            return;
        }
        let solid = row.chunks_exact(4).fold(255, |a, p| a & p[3]) == 255;
        opaque &= solid;
        if solid {
            sums.iter_mut()
                .zip(row)
                .for_each(|(s, p)| *s += *p as u32 * share);
        } else {
            for (s, p) in sums.chunks_exact_mut(4).zip(row.chunks_exact(4)) {
                let a = p[3] as u32;
                for c in 0..3 {
                    s[c] += p[c] as u32 * a / 255 * share;
                }
                s[3] += a * share;
            }
        }
    });

    let mut at = x;
    for pix in out {
        let mut c = [1u32 << 23; 4];
        if dx <= 256 && bpp == 4 {
            // enlarged: always two neighbours, so without the bookkeeping
            let from = at + dx / 2 - 128;
            let right = (from & 255) as u32 * 256;
            let near = |p: i64| {
                let p = ((p.clamp(0, w - 1) as usize).clamp(first, last) - first) * 4;
                [sums[p], sums[p + 1], sums[p + 2], sums[p + 3]]
            };
            let (a, b) = (near(from >> 8), near((from >> 8) + 1));
            for i in 0..4 {
                c[i] += (a[i] >> 8) * (65536 - right) + (b[i] >> 8) * right;
            }
        } else {
            cover(at, dx, w, |col, share| {
                let p = &sums[(col.clamp(first, last) - first) * bpp..][..bpp];
                for (c, p) in c.iter_mut().zip(p) {
                    *c += (*p >> 8) * share;
                }
            });
        }
        at += dx;
        let [red, green, blue, a] = c.map(|c| (c >> 24) as u8);
        if opaque && alpha == 0xff {
            *pix = TargetPixel::from_rgb(red, green, blue);
        } else {
            let part = |v: u8| (v as u16 * alpha as u16 / 255) as u8;
            let a = if opaque { 255 } else { a };
            pix.blend(PremultipliedRgbaColor {
                red: part(red),
                green: part(green),
                blue: part(blue),
                alpha: part(a),
            });
        }
    }
    true
}
