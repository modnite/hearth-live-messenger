//! The webcam, natively: Media Foundation (`mf`) and DirectShow for virtual cameras (`dshow`) on
//! Windows, V4L2 (`v4l2`) on Linux.
//!
//! Three threads, so that no step holds up the next picture: one only takes pictures off the
//! camera, one decodes them, one changes the background and sends. A step that can't keep up
//! skips to the newest picture.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};

use livekit::webrtc::prelude::{I420Buffer, VideoBuffer};

use crate::model::{now_us, MediaDevice};
use crate::pixels::{self, Layout};

/// Gets every picture, when it was taken (a moment from `now_us`) and how many the camera promised per second.
pub type PictureSink = Arc<dyn Fn(I420Buffer, i64, u32) + Send + Sync>;
type Decoded = (I420Buffer, i64, u32);

/// One picture as the camera sent it.
pub struct Raw {
    pub layout: Layout,
    pub data: Vec<u8>,
    pub captured_us: i64,
    /// Pictures per second the camera promised.
    pub rate: u32,
}

impl Raw {
    pub fn new(layout: Layout, data: &[u8], rate: u32) -> Raw {
        Raw { layout, data: data.to_vec(), captured_us: now_us(), rate }
    }
}

/// Room for the newest item only.
pub struct Latest<T> {
    slot: Mutex<(Option<T>, bool)>,
    news: Condvar,
}

impl<T> Latest<T> {
    fn new() -> Arc<Self> {
        Arc::new(Latest { slot: Mutex::new((None, false)), news: Condvar::new() })
    }

    pub fn put(&self, item: T) {
        self.slot.lock().0 = Some(item);
        self.news.notify_one();
    }

    fn close(&self) {
        self.slot.lock().1 = true;
        self.news.notify_one();
    }

    /// Waits for the next item; None once closed.
    fn take(&self) -> Option<T> {
        let mut slot = self.slot.lock();
        loop {
            if slot.1 {
                return None;
            }
            if let Some(item) = slot.0.take() {
                return Some(item);
            }
            self.news.wait(&mut slot);
        }
    }
}

/// Closes the slot however its thread ends, so the next thread ends too.
struct Closes<T>(Arc<Latest<T>>);

impl<T> Drop for Closes<T> {
    fn drop(&mut self) {
        self.0.close();
    }
}

pub struct Camera {
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Camera {
    /// The cameras, looked up on a thread of their own. On Windows the lookup runs Media
    /// Foundation and driver code that may handle window messages while it waits, which must
    /// not happen on the UI thread in the middle of opening a call.
    pub fn list() -> Vec<MediaDevice> {
        std::thread::Builder::new()
            .name("hearth-camera-list".into())
            .spawn(list_here)
            .ok()
            .and_then(|t| t.join().ok())
            .unwrap_or_default()
    }

    /// Opens the camera (None = the first) and starts delivering pictures.
    /// Returns once the camera really opened, or with a readable error.
    pub fn start(device: Option<&str>, sink: PictureSink) -> Result<Camera, String> {
        let id = match device {
            Some(id) => id.to_string(),
            // the first real camera (on Linux /dev/video0 is not always one)
            None => Self::list().first().map(|d| d.id.clone()).ok_or("No camera was found.")?,
        };
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let (raws, pictures) = (Latest::<Raw>::new(), Latest::<Decoded>::new());
        let spawn = |name: &str, work: Box<dyn FnOnce() + Send>| std::thread::Builder::new().name(name.into()).spawn(work).map_err(|e| e.to_string());

        let (stop2, out) = (stop.clone(), Closes(raws.clone()));
        let grab = spawn("hearth-camera", Box::new(move || run(&id, &stop2, |r| drop(ready_tx.send(r)), &out.0)))?;
        let (from, out) = (raws, Closes(pictures.clone()));
        let decode = spawn("hearth-camera-decode", Box::new(move || decode(&from, &out.0)))?;
        let send = spawn(
            "hearth-camera-send",
            Box::new(move || {
                while let Some((picture, captured_us, rate)) = pictures.take() {
                    sink(picture, captured_us, rate);
                }
            }),
        )?;

        match ready_rx.recv_timeout(Duration::from_secs(8)) {
            Ok(Ok(())) => Ok(Camera { stop, threads: vec![grab, decode, send] }),
            Ok(Err(e)) => Err(e),
            Err(_) => {
                // A camera that hangs while opening: give up on it, the threads end by themselves.
                stop.store(true, Ordering::Relaxed);
                Err("Your camera did not start.".into())
            }
        }
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(feature = "test-camera")]
fn list_here() -> Vec<MediaDevice> {
    vec![MediaDevice { id: "0".into(), name: "Test camera".into() }]
}

#[cfg(all(target_os = "linux", not(feature = "test-camera")))]
fn list_here() -> Vec<MediaDevice> {
    crate::v4l2::list()
}

#[cfg(all(windows, not(feature = "test-camera")))]
fn list_here() -> Vec<MediaDevice> {
    let mut all = crate::mf::list();
    let more = crate::dshow::list(&all);
    all.extend(more);
    all
}

#[cfg(not(any(windows, target_os = "linux", feature = "test-camera")))]
fn list_here() -> Vec<MediaDevice> {
    Vec::new()
}

/// Captures until `stop`. `ready` hears once whether the camera started.
fn run(id: &str, stop: &AtomicBool, ready: impl FnOnce(Result<(), String>), out: &Arc<Latest<Raw>>) {
    #[cfg(feature = "test-camera")]
    if let Some(folder) = std::env::var_os("HEARTH_TEST_CAMERA") {
        return pretend(folder.as_ref(), stop, ready, out);
    }
    #[cfg(target_os = "linux")]
    crate::v4l2::run(id.parse().unwrap_or(usize::MAX), stop, ready, out);
    #[cfg(windows)]
    match id.strip_prefix(crate::dshow::ID) {
        Some(name) => crate::dshow::run(name, stop, ready, out),
        None => crate::mf::run(id.parse().unwrap_or(usize::MAX), stop, ready, out),
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (id, stop, out);
        ready(Err("No camera was found.".into()));
    }
}

/// Plays a folder of 1280x720 .jpg files as a webcam that sends 30 pictures a second, for measuring calls on a
/// computer without a camera: HEARTH_TEST_CAMERA=<folder>, built with --features test-camera. Never in a release.
#[cfg(feature = "test-camera")]
fn pretend(folder: &std::path::Path, stop: &AtomicBool, ready: impl FnOnce(Result<(), String>), out: &Arc<Latest<Raw>>) {
    let mut files: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "jpg")).collect();
    files.sort();
    let pictures: Vec<Vec<u8>> = files.iter().filter_map(|p| std::fs::read(p).ok()).collect();
    if pictures.is_empty() {
        return ready(Err("No camera was found.".into()));
    }
    ready(Ok(()));
    let layout = Layout { four: *b"MJPG", width: 1280, height: 720, stride: 0, bottom_up: false };
    let mut next = Instant::now();
    for data in pictures.iter().cycle() {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        out.put(Raw::new(layout, data, 30));
        next += Duration::from_micros(33_333);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

/// Above this rate a picture taller than `MAX_HEIGHT` is made smaller, or it could not be sent at full rate.
const CALM_RATE: u32 = 30;
/// How long pictures are counted before the log says how many really came.
const COUNTED: Duration = Duration::from_secs(10);

fn decode(from: &Latest<Raw>, out: &Latest<Decoded>) {
    let (mut since, mut count) = (Instant::now(), 0u32);
    let mut told = false;
    while let Some(raw) = from.take() {
        let Some(mut picture) = pixels::to_i420(&raw.layout, &raw.data) else { continue };
        let (w, h) = (picture.width(), picture.height());
        if raw.rate > CALM_RATE && h > MAX_HEIGHT && w > h {
            let width = (w as u64 * MAX_HEIGHT as u64 / h as u64) as i32 & !1;
            picture = picture.scale(width, MAX_HEIGHT as i32);
        }
        out.put((picture, raw.captured_us, raw.rate));
        count += 1;
        if count == 1 {
            since = Instant::now();
        } else if !told && since.elapsed() > COUNTED {
            told = true;
            log::info!("camera: {:.1} of {} pictures a second", (count - 1) as f64 / since.elapsed().as_secs_f64(), raw.rate);
        }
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

/// The tallest picture worth asking a camera for.
const MAX_HEIGHT: u32 = 720;
/// The highest rate worth asking for: what screens show.
pub(crate) const MAX_RATE: u32 = 60;

/// Sorts modes best first: at least 24 pictures a second, then the largest up to 720p, then the
/// highest rate up to 60, then the cheapest format to decode (`cost` is higher for cheaper ones).
pub(crate) fn rank(fps: u32, w: u32, h: u32, cost: u32) -> impl Ord {
    let fits = h <= MAX_HEIGHT;
    // fitting modes by size (largest first); oversized ones after, smallest first
    let size = if fits { u32::MAX - h * 10_000 - w } else { h };
    let rate = if fps <= MAX_RATE { MAX_RATE - fps } else { fps };
    (fps < 24, !fits, size, rate, std::cmp::Reverse(cost))
}

#[cfg(test)]
mod tests {
    use super::*;

    const YUYV: u32 = 1;
    const MJPG: u32 = 2;

    fn best(mut modes: Vec<(u32, u32, u32, u32)>) -> Vec<(u32, u32, u32, u32)> {
        modes.sort_by_key(|m| rank(m.0, m.1, m.2, m.3));
        modes
    }

    #[test]
    fn picks_the_full_rate_at_720p() {
        let r = best(vec![(60, 1920, 1080, MJPG), (10, 1280, 720, YUYV), (30, 1280, 720, MJPG), (60, 1280, 720, MJPG), (120, 1280, 720, MJPG), (60, 640, 480, YUYV)]);
        assert_eq!(r[0], (60, 1280, 720, MJPG));
        assert_eq!(r[1], (30, 1280, 720, MJPG));
        assert_eq!(r[2], (120, 1280, 720, MJPG));
    }

    #[test]
    fn prefers_a_smooth_picture_over_a_large_one() {
        let r = best(vec![(30, 1920, 1080, MJPG), (30, 1280, 720, MJPG), (10, 1280, 720, YUYV), (30, 640, 480, YUYV)]);
        assert_eq!(r, vec![(30, 1280, 720, MJPG), (30, 640, 480, YUYV), (30, 1920, 1080, MJPG), (10, 1280, 720, YUYV)]);
    }

    /// Reading and decoding must not wait for a slow step after them, and all of it must end.
    #[test]
    fn a_slow_step_gets_the_newest_picture() {
        let slot = Latest::new();
        for n in 0..5 {
            slot.put(n);
        }
        assert_eq!(slot.take(), Some(4));
        let (raws, pictures) = (Latest::new(), Latest::new());
        let (from, out) = (raws.clone(), Closes(pictures.clone()));
        let t = std::thread::spawn(move || decode(&from, &out.0));
        let layout = Layout { four: *b"NV12", width: 1920, height: 1080, stride: 0, bottom_up: false };
        raws.put(Raw::new(layout, &vec![128; 1920 * 1080 * 3 / 2], 60));
        let (p, _, rate) = pictures.take().unwrap();
        assert_eq!((p.width(), p.height(), rate), (1280, 720, 60));
        raws.close();
        t.join().unwrap();
        assert!(pictures.take().is_none());
    }

    /// Every camera of this computer, five seconds each, with nothing and with a slow step after it:
    /// cargo test --release -p hearth-call real_cameras -- --ignored --nocapture
    #[test]
    #[ignore = "needs a camera"]
    fn real_cameras() {
        for d in Camera::list() {
            for slow_ms in [0, 15] {
                let got = Arc::new(Mutex::new((0u32, 0u32, 0u32, 0u32, None::<Instant>)));
                let g = got.clone();
                let sink: PictureSink = Arc::new(move |p, _, rate| {
                    std::thread::sleep(Duration::from_millis(slow_ms));
                    let mut g = g.lock();
                    let since = g.4.unwrap_or_else(Instant::now);
                    *g = (g.0 + 1, p.width(), p.height(), rate, Some(since));
                });
                match Camera::start(Some(&d.id), sink) {
                    Err(e) => println!("{} ({}): {e}", d.name, d.id),
                    Ok(camera) => {
                        std::thread::sleep(Duration::from_secs(5));
                        camera.stop();
                        let g = got.lock();
                        let rate = g.4.map_or(0.0, |t| (g.0 - 1) as f64 / t.elapsed().as_secs_f64());
                        println!("{} ({}): {}x{}, {rate:.1} of {} a second with {slow_ms} ms of work", d.name, d.id, g.1, g.2, g.3);
                    }
                }
            }
        }
    }
}
