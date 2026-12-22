//! Webcams on Linux, straight through V4L2.
//!
//! nokhwa's own Linux side lists infrared and metadata nodes as cameras, skips frame rates such
//! as 30000/1001, can't read the planar pictures virtual cameras send, and never notices that a
//! webcam was unplugged.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use nokhwa::utils::FrameFormat;
use v4l::capability::Flags;
use v4l::frameinterval::FrameIntervalEnum;
use v4l::framesize::FrameSizeEnum;
use v4l::io::traits::CaptureStream;
use v4l::video::capture::Parameters;
use v4l::video::Capture;
use v4l::{Device, Format, FourCC, Fraction};

use crate::camera::{message, rank, to_rgba, PictureSink};
use crate::model::{MediaDevice, Picture};

/// No picture for this long: the camera is stuck or gone.
const SILENT: Duration = Duration::from_secs(6);

/// The picture formats Hearth can read and how cheap each is (0: not at all).
fn cost(f: FourCC) -> u32 {
    match &f.repr {
        b"NV12" => 3,
        b"YU12" | b"YV12" => 3,
        b"MJPG" | b"JPEG" => 2,
        b"YUYV" | b"UYVY" => 1,
        b"RGB3" | b"BGR3" => 1,
        _ => 0,
    }
}

fn sysfs(n: usize, what: &str) -> PathBuf {
    PathBuf::from(format!("/sys/class/video4linux/video{n}/{what}"))
}

fn read(n: usize, what: &str) -> String {
    std::fs::read_to_string(sysfs(n, what)).unwrap_or_default().trim().to_string()
}

/// "Integrated Camera: Integrated C" (the kernel puts the product and a cut-off function name
/// together) is "Integrated Camera".
fn short_name(full: &str) -> &str {
    full.split_once(": ").map_or(full, |(product, _)| product).trim()
}

/// The infrared camera for face unlock, which many laptops (ThinkPads too) show as a second one.
/// Windows keeps it away from apps.
fn infrared(names: &[&str]) -> bool {
    names.iter().any(|n| n.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w.eq_ignore_ascii_case("ir") || w.eq_ignore_ascii_case("infrared")))
        // the kernel cuts "Integrated IR Camera" short to this
        || names.iter().any(|n| n.ends_with(": Integrated I"))
}

pub fn list() -> Vec<MediaDevice> {
    let mut nodes: Vec<usize> = v4l::context::enum_devices().iter().map(|n| n.index()).collect();
    nodes.sort_unstable();
    let mut seen = Vec::new();
    let mut found: Vec<(usize, String)> = Vec::new();
    for n in nodes {
        let mut full = read(n, "name");
        match Device::new(n) {
            Ok(dev) => {
                let Ok(caps) = dev.query_caps() else { continue };
                if full.is_empty() {
                    full = caps.card.clone();
                }
                // Metadata nodes and the sending end of a virtual camera can't capture; grey-only
                // ones are infrared or depth sensors.
                if !caps.capabilities.contains(Flags::VIDEO_CAPTURE) || !dev.enum_formats().is_ok_and(|l| l.iter().any(|f| cost(f.fourcc) > 0)) {
                    continue;
                }
            }
            // Not allowed or in use: still a camera, and starting it says what is wrong.
            Err(e) => {
                log::warn!("camera: /dev/video{n}: {e}");
                if !matches!(read(n, "index").as_str(), "0" | "") {
                    continue;
                }
            }
        }
        if infrared(&[&full, &read(n, "device/interface")]) {
            continue;
        }
        // One row per camera, also when it has a second capture node.
        if let Ok(parent) = std::fs::canonicalize(sysfs(n, "device")) {
            if seen.contains(&parent) {
                continue;
            }
            seen.push(parent);
        }
        found.push((n, full));
    }
    let short: Vec<String> = found.iter().map(|(_, f)| short_name(f).to_string()).collect();
    found
        .into_iter()
        .zip(&short)
        .map(|((n, full), s)| {
            let clash = short.iter().filter(|o| *o == s).count() > 1;
            MediaDevice { id: n.to_string(), name: if clash || s.is_empty() { full } else { s.clone() } }
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
struct Mode {
    fourcc: FourCC,
    width: u32,
    height: u32,
    interval: Option<Fraction>,
}

fn fps(f: Fraction) -> u32 {
    if f.numerator == 0 { 0 } else { (f.denominator as f64 / f.numerator as f64).round() as u32 }
}

/// Every usable mode, best first.
fn modes(dev: &Device) -> Vec<Mode> {
    let mut all = Vec::new();
    for d in dev.enum_formats().unwrap_or_default() {
        if cost(d.fourcc) == 0 {
            continue;
        }
        for s in dev.enum_framesizes(d.fourcc).unwrap_or_default() {
            let sizes = match s.size {
                FrameSizeEnum::Discrete(s) => vec![(s.width, s.height)],
                FrameSizeEnum::Stepwise(r) => {
                    let ok = |w, h| (r.min_width..=r.max_width).contains(&w) && (r.min_height..=r.max_height).contains(&h);
                    let mut v: Vec<(u32, u32)> = [(1280, 720), (640, 480)].into_iter().filter(|s| ok(s.0, s.1)).collect();
                    // what a virtual camera is being fed with
                    if let Ok(now) = dev.format() {
                        if !v.contains(&(now.width, now.height)) && ok(now.width, now.height) {
                            v.push((now.width, now.height));
                        }
                    }
                    v
                }
            };
            for (width, height) in sizes {
                let mut rates: Vec<Option<Fraction>> = Vec::new();
                for i in dev.enum_frameintervals(d.fourcc, width, height).unwrap_or_default() {
                    match i.interval {
                        FrameIntervalEnum::Discrete(f) => rates.push(Some(f)),
                        // any rate in a range (min is the shortest time, so the highest rate)
                        FrameIntervalEnum::Stepwise(r) => rates.push(Some(if fps(r.min) >= 30 && fps(r.max) <= 30 { Fraction::new(1, 30) } else { r.min })),
                    }
                }
                if rates.is_empty() {
                    rates.push(None);
                }
                all.extend(rates.into_iter().map(|interval| Mode { fourcc: d.fourcc, width, height, interval }));
            }
        }
    }
    all.retain(|m| m.interval.map_or(30, fps) > 0);
    all.sort_by_key(|m| rank(m.interval.map_or(30, fps), m.width, m.height, cost(m.fourcc)));
    all
}

/// Sets a mode and waits for its first picture.
fn begin<'a>(dev: &Device, mode: Option<&Mode>) -> std::io::Result<(v4l::io::mmap::Stream<'a>, Format)> {
    let format = match mode {
        Some(m) => {
            let got = dev.set_format(&Format::new(m.width, m.height, m.fourcc))?;
            if let Some(i) = m.interval {
                // some cameras have a fixed rate and refuse this: fine
                let _ = dev.set_params(&Parameters::new(i));
            }
            got
        }
        None => dev.format()?,
    };
    if cost(format.fourcc) == 0 {
        return Err(std::io::Error::other(format!("unknown picture format {}", format.fourcc)));
    }
    let mut stream = v4l::io::mmap::Stream::with_buffers(dev, v4l::buffer::Type::VideoCapture, 4)?;
    stream.set_timeout(SILENT);
    stream.next()?;
    Ok((stream, format))
}

fn open(n: usize) -> std::io::Result<(Device, v4l::io::mmap::Stream<'static>, Format)> {
    let started = Instant::now();
    let dev = Device::new(n)?;
    let modes = modes(&dev);
    let mut last = None;
    // Some cameras list modes they then won't start: the next best one is tried.
    for mode in modes.iter().take(6).map(Some).chain([None]) {
        match begin(&dev, mode) {
            Ok((stream, format)) => {
                log::info!("camera: /dev/video{n} at {}x{} {} (started in {} ms)", format.width, format.height, format.fourcc, started.elapsed().as_millis());
                return Ok((dev, stream, format));
            }
            Err(e) => {
                log::warn!("camera: {mode:?} would not start: {e}");
                // Busy or gone is the same in every mode; a camera that hangs is given up on.
                let stop = matches!(e.raw_os_error(), Some(libc_errno::EBUSY | libc_errno::ENODEV)) || e.kind() == std::io::ErrorKind::TimedOut;
                last = Some(e);
                if stop {
                    break;
                }
            }
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("no picture format")))
}

mod libc_errno {
    pub const EBUSY: i32 = 16;
    pub const ENODEV: i32 = 19;
}

/// Captures until `stop`. `ready` hears once whether the camera started.
pub fn run(n: usize, stop: &AtomicBool, ready: impl FnOnce(Result<(), String>), sink: PictureSink) {
    let mut camera = match open(n) {
        Ok(c) => Some(c),
        Err(e) => {
            log::warn!("camera: /dev/video{n}: {e}");
            return ready(Err(message(&e.to_string())));
        }
    };
    ready(Ok(()));
    while !stop.load(Ordering::Relaxed) {
        let Some((_, stream, format)) = &mut camera else {
            // Unplugged or stuck: carry on as soon as it is back.
            std::thread::sleep(Duration::from_millis(500));
            camera = open(n).ok();
            continue;
        };
        match stream.next() {
            Ok((data, meta)) => {
                let used = if meta.bytesused == 0 { data.len() } else { (meta.bytesused as usize).min(data.len()) };
                if let Some((rgba, w, h)) = picture(format, &data[..used]) {
                    sink(Picture::new(w, h, rgba));
                }
            }
            Err(e) => {
                log::warn!("camera: /dev/video{n} stopped: {e}");
                camera = None;
            }
        }
    }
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

/// One camera buffer as RGBA.
fn picture(f: &Format, data: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let (w, h) = (f.width as usize, f.height as usize);
    let stride = f.stride as usize;
    match &f.fourcc.repr {
        b"MJPG" | b"JPEG" => to_rgba(FrameFormat::MJPEG, data, f.width, f.height),
        b"YUYV" => Some((yuyv(&tight(data, stride, w * 2, h)?), f.width, f.height)),
        b"UYVY" => {
            let mut d = tight(data, stride, w * 2, h)?;
            d.chunks_exact_mut(2).for_each(|p| p.swap(0, 1));
            Some((yuyv(&d), f.width, f.height))
        }
        b"RGB3" => to_rgba(FrameFormat::RAWRGB, &tight(data, stride, w * 3, h)?, f.width, f.height),
        b"BGR3" => {
            let mut d = tight(data, stride, w * 3, h)?;
            d.chunks_exact_mut(3).for_each(|p| p.swap(0, 2));
            to_rgba(FrameFormat::RAWRGB, &d, f.width, f.height)
        }
        b"NV12" => {
            let stride = stride.max(w);
            let mut d = tight(data, stride, w, h)?;
            d.extend(tight(data.get(stride * h..)?, stride, w, h / 2)?);
            to_rgba(FrameFormat::NV12, &d, f.width, f.height)
        }
        four @ (b"YU12" | b"YV12") => {
            let stride = stride.max(w);
            let (cw, ch, cs) = (w / 2, h / 2, stride / 2);
            let mut d = tight(data, stride, w, h)?;
            let first = tight(data.get(stride * h..)?, cs, cw, ch)?;
            let second = tight(data.get(stride * h + cs * ch..)?, cs, cw, ch)?;
            let (u, v) = if four == b"YU12" { (first, second) } else { (second, first) };
            d.extend(u.iter().zip(&v).flat_map(|(u, v)| [*u, *v]));
            to_rgba(FrameFormat::NV12, &d, f.width, f.height)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_names() {
        assert_eq!(short_name("Integrated Camera: Integrated C"), "Integrated Camera");
        assert_eq!(short_name("HD Pro Webcam C920"), "HD Pro Webcam C920");
        assert!(infrared(&["Integrated Camera: Integrated I", ""]));
        assert!(infrared(&["Integrated Camera: Integrated C", "Integrated IR Camera"]));
        assert!(!infrared(&["Integrated Camera: Integrated C", "Integrated Camera"]));
        assert!(!infrared(&["Mirror Cam: Iris", ""]));
    }

    /// The same solid colour must come out of every format, also with padded rows.
    #[test]
    fn every_format_gives_the_same_colour() {
        let (w, h) = (4u32, 2u32);
        let (y, u, v) = (120u8, 90u8, 200u8);
        let make = |four: &[u8; 4], stride: u32, data: Vec<u8>| {
            let mut f = Format::new(w, h, FourCC::new(four));
            f.stride = stride;
            let (rgba, pw, ph) = picture(&f, &data).unwrap_or_else(|| panic!("{:?}", std::str::from_utf8(four)));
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
    }

    /// With a real webcam plugged in: what is listed, and two seconds of the first one.
    #[test]
    #[ignore = "needs a camera"]
    fn real_camera() {
        let found = list();
        println!("{found:?}");
        for d in &found {
            let stop = std::sync::Arc::new(AtomicBool::new(false));
            let got = std::sync::Arc::new(parking_lot::Mutex::new((0, 0, 0)));
            let (s, g, n) = (stop.clone(), got.clone(), d.id.parse().unwrap());
            let t = std::thread::spawn(move || {
                run(n, &s, |r| println!("{n}: {r:?}"), std::sync::Arc::new(move |p: Picture| {
                    let mut g = g.lock();
                    *g = (g.0 + 1, p.width, p.height);
                }))
            });
            std::thread::sleep(Duration::from_secs(5));
            stop.store(true, Ordering::Relaxed);
            t.join().unwrap();
            println!("{}: {:?} pictures, width, height", d.name, *got.lock());
            assert!(got.lock().0 > 0);
        }
    }
}
