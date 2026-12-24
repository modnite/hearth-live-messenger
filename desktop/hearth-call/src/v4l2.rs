//! Webcams on Linux, straight through V4L2.
//!
//! Infrared and metadata nodes are left out, rates such as 30000/1001 count, virtual cameras'
//! planar pictures are read, and a webcam that was unplugged carries on once it is back.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use v4l::capability::Flags;
use v4l::control::{Control, Value};
use v4l::frameinterval::FrameIntervalEnum;
use v4l::framesize::FrameSizeEnum;
use v4l::io::traits::CaptureStream;
use v4l::video::capture::Parameters;
use v4l::video::Capture;
use v4l::{Device, Format, FourCC, Fraction};

use crate::camera::{message, rank, Latest, Raw, MAX_RATE};
use crate::model::MediaDevice;
use crate::pixels::{cost, Layout};

/// No picture for this long: the camera is stuck or gone.
const SILENT: Duration = Duration::from_secs(6);

/// "Exposure, dynamic framerate": in a dim room the camera takes fewer, longer exposed pictures.
const FEWER_WHEN_DARK: u32 = 0x009a_0903;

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
                if !caps.capabilities.contains(Flags::VIDEO_CAPTURE) || !dev.enum_formats().is_ok_and(|l| l.iter().any(|f| cost(&f.fourcc.repr) > 0)) {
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

/// The rate to ask for when any from `slowest` to `fastest` will do: the fastest up to `MAX_RATE`.
/// A virtual camera (`fed`) sends what it is being fed with, whatever it is asked for.
fn rate_in(fastest: Fraction, slowest: Fraction, fed: Option<Fraction>) -> Fraction {
    match fed {
        Some(f) if (1..=fps(fastest)).contains(&fps(f)) => f,
        _ if fps(fastest) > MAX_RATE && fps(slowest) <= MAX_RATE => Fraction::new(1, MAX_RATE),
        _ => fastest,
    }
}

/// Every usable mode, best first.
fn modes(dev: &Device) -> Vec<Mode> {
    let fed = match dev.query_caps() {
        Ok(c) if c.driver.contains("loopback") => dev.params().ok().map(|p| p.interval),
        _ => None,
    };
    let mut all = Vec::new();
    for d in dev.enum_formats().unwrap_or_default() {
        if cost(&d.fourcc.repr) == 0 {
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
                        FrameIntervalEnum::Stepwise(r) => rates.push(Some(rate_in(r.min, r.max, fed))),
                    }
                }
                if rates.is_empty() {
                    rates.push(fed.filter(|f| fps(*f) > 0));
                }
                all.extend(rates.into_iter().map(|interval| Mode { fourcc: d.fourcc, width, height, interval }));
            }
        }
    }
    all.retain(|m| m.interval.map_or(30, fps) > 0);
    all.sort_by_key(|m| rank(m.interval.map_or(30, fps), m.width, m.height, cost(&m.fourcc.repr)));
    all
}

/// Sets a mode and waits for its first picture.
fn begin<'a>(dev: &Device, mode: Option<&Mode>) -> std::io::Result<(v4l::io::mmap::Stream<'a>, Layout, u32)> {
    let mut rate = None;
    let format = match mode {
        Some(m) => {
            let got = dev.set_format(&Format::new(m.width, m.height, m.fourcc))?;
            if let Some(i) = m.interval {
                // some cameras have a fixed rate and refuse this: fine
                rate = Some(dev.set_params(&Parameters::new(i)).map_or(i, |p| p.interval));
            }
            got
        }
        None => dev.format()?,
    };
    if cost(&format.fourcc.repr) == 0 {
        return Err(std::io::Error::other(format!("unknown picture format {}", format.fourcc)));
    }
    let mut stream = v4l::io::mmap::Stream::with_buffers(dev, v4l::buffer::Type::VideoCapture, 4)?;
    stream.set_timeout(SILENT);
    stream.next()?;
    let rate = rate.or_else(|| dev.params().ok().map(|p| p.interval)).map(fps).filter(|r| *r > 0).unwrap_or(30);
    let layout = Layout { four: format.fourcc.repr, width: format.width, height: format.height, stride: format.stride, bottom_up: false };
    Ok((stream, layout, rate))
}

/// Keeps the camera's rate the same in a dim room. Gives the setting back when the camera closes.
struct SteadyRate(Option<Device>);

impl SteadyRate {
    fn hold(n: usize) -> SteadyRate {
        // a second handle, as the setting outlives the one that streams
        let dev = Device::new(n).ok().filter(|d| {
            matches!(d.control(FEWER_WHEN_DARK).map(|c| c.value), Ok(Value::Boolean(true) | Value::Integer(1..))) && Self::set(d, false).is_ok()
        });
        SteadyRate(dev)
    }

    fn set(dev: &Device, fewer: bool) -> std::io::Result<()> {
        dev.set_control(Control { id: FEWER_WHEN_DARK, value: Value::Boolean(fewer) })
            .or_else(|_| dev.set_control(Control { id: FEWER_WHEN_DARK, value: Value::Integer(fewer as i64) }))
    }
}

impl Drop for SteadyRate {
    fn drop(&mut self) {
        if let Some(d) = &self.0 {
            let _ = Self::set(d, true);
        }
    }
}

struct Open {
    stream: v4l::io::mmap::Stream<'static>,
    layout: Layout,
    rate: u32,
    _steady: SteadyRate,
}

fn open(n: usize) -> std::io::Result<Open> {
    let started = Instant::now();
    let dev = Device::new(n)?;
    let modes = modes(&dev);
    let mut last = None;
    // Some cameras list modes they then won't start: the next best one is tried.
    for mode in modes.iter().take(6).map(Some).chain([None]) {
        match begin(&dev, mode) {
            Ok((stream, layout, rate)) => {
                let steady = SteadyRate::hold(n);
                log::info!(
                    "camera: /dev/video{n} at {}x{} {} {rate} fps (started in {} ms{})",
                    layout.width,
                    layout.height,
                    String::from_utf8_lossy(&layout.four),
                    started.elapsed().as_millis(),
                    if steady.0.is_some() { ", rate kept in dim light" } else { "" }
                );
                return Ok(Open { stream, layout, rate, _steady: steady });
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
pub fn run(n: usize, stop: &AtomicBool, ready: impl FnOnce(Result<(), String>), out: &Latest<Raw>) {
    let mut camera = match open(n) {
        Ok(c) => Some(c),
        Err(e) => {
            log::warn!("camera: /dev/video{n}: {e}");
            return ready(Err(message(&e.to_string())));
        }
    };
    ready(Ok(()));
    while !stop.load(Ordering::Relaxed) {
        let Some(Open { stream, layout, rate, .. }) = &mut camera else {
            // Unplugged or stuck: carry on as soon as it is back.
            std::thread::sleep(Duration::from_millis(500));
            camera = open(n).ok();
            continue;
        };
        match stream.next() {
            Ok((data, meta)) => {
                let used = if meta.bytesused == 0 { data.len() } else { (meta.bytesused as usize).min(data.len()) };
                out.put(Raw::new(*layout, &data[..used], *rate));
            }
            Err(e) => {
                log::warn!("camera: /dev/video{n} stopped: {e}");
                camera = None;
            }
        }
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

    #[test]
    fn rates_in_a_range() {
        let f = Fraction::new;
        assert_eq!(fps(rate_in(f(1, 1000), f(1, 1), None)), 60);
        assert_eq!(fps(rate_in(f(1, 30), f(1, 5), None)), 30);
        assert_eq!(fps(rate_in(f(1, 1000), f(1, 1), Some(f(1, 50)))), 50);
        assert_eq!(fps(rate_in(f(1, 1000), f(1, 1), Some(f(0, 0)))), 60);
        assert_eq!(fps(f(1001, 30000)), 30);
    }
}
