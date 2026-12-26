//! Sharing the screen: WebRTC's own desktop capturer (Windows Graphics Capture / DirectX on
//! Windows, the desktop portal and PipeWire on Wayland, X11 otherwise), fed into a screencast
//! video source at the frame rate of the chosen quality. The same qualities as Hearth Live Messenger for Android.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use livekit::webrtc::desktop_capturer::{CaptureError, DesktopCaptureSourceType, DesktopCapturer, DesktopCapturerOptions};
use livekit::webrtc::native::yuv_helper;
use livekit::webrtc::prelude::{I420Buffer, VideoBuffer, VideoFrame, VideoRotation};
use livekit::webrtc::video_source::native::NativeVideoSource;

use crate::model::Picture;
use crate::sharefit::{Flow, Motion};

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
    /// Whether a moving picture may get smaller where the line or the processor can't keep up (sharefit.rs). Left to
    /// WebRTC it got small at the start of every share and stayed so, on a good line too.
    pub fn may_shrink(self) -> bool {
        self != ShareQuality::Sharp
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareKind {
    Screen,
    Window,
}

/// A screen or a window picked for sharing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharePick {
    pub kind: ShareKind,
    pub id: u64,
}

/// Something the picker offers. Screens have no title.
#[derive(Clone, Debug)]
pub struct ShareChoice {
    pub pick: SharePick,
    pub title: String,
}

/// A small picture of a choice, RGBA.
pub struct Thumb {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

const THUMB_W: u32 = 356;
const THUMB_H: u32 = 200;

fn capturer(kind: DesktopCaptureSourceType, cursor: bool) -> Option<DesktopCapturer> {
    #[cfg(windows)]
    // SAFETY: once per capturing thread; calling it again there is harmless.
    unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(std::ptr::null(), windows_sys::Win32::System::Com::COINIT_MULTITHREADED as u32);
    }
    let mut options = DesktopCapturerOptions::new(kind);
    options.set_include_cursor(cursor);
    DesktopCapturer::new(options)
}

fn source_type(kind: ShareKind) -> DesktopCaptureSourceType {
    match kind {
        ShareKind::Screen => DesktopCaptureSourceType::Screen,
        ShareKind::Window => DesktopCaptureSourceType::Window,
    }
}

/// Lists the screens and windows (`found`, once), then hands over a small picture of each as it
/// comes. Blocks, so it needs a thread of its own; `stop` ends it early. Not for Wayland, where
/// the desktop has its own picker.
pub fn share_choices(stop: &AtomicBool, found: impl FnOnce(Vec<ShareChoice>), mut picture: impl FnMut(SharePick, Thumb)) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    linux::ready()?;
    let mut choices = vec![];
    #[cfg(windows)]
    let kinds = [ShareKind::Screen];
    #[cfg(not(windows))]
    let kinds = [ShareKind::Screen, ShareKind::Window];
    for kind in kinds {
        let Some(c) = capturer(source_type(kind), false) else { continue };
        for s in c.get_source_list() {
            let title = s.title();
            if kind == ShareKind::Window && title.trim().is_empty() {
                continue;
            }
            choices.push(ShareChoice { pick: SharePick { kind, id: s.id() }, title });
        }
    }
    #[cfg(windows)]
    choices.extend(crate::win::list().into_iter().map(|(id, title)| ShareChoice { pick: SharePick { kind: ShareKind::Window, id }, title }));
    if choices.is_empty() {
        return Err("Screen sharing isn't available here.".into());
    }
    let picks: Vec<SharePick> = choices.iter().map(|c| c.pick).collect();
    found(choices);
    for pick in picks {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        #[cfg(windows)]
        let t = if pick.kind == ShareKind::Window { window_thumb(pick.id) } else { thumb(pick, stop) };
        #[cfg(not(windows))]
        let t = thumb(pick, stop);
        if let Some(t) = t {
            picture(pick, t);
        }
    }
    Ok(())
}

/// A window's picture without Windows' yellow border flashing around it, or the program's icon
/// when it is minimised or can't be drawn this way.
#[cfg(windows)]
fn window_thumb(id: u64) -> Option<Thumb> {
    let mut grabber = crate::win::Grabber::new(id);
    if let Some(shot) = grabber.grab(false).filter(|s| !s.black()) {
        if let Some(t) = shrink(shot.data, shot.stride, shot.w, shot.h) {
            return Some(t);
        }
    }
    crate::win::icon(id, THUMB_W, THUMB_H).map(|rgba| Thumb { rgba, width: THUMB_W, height: THUMB_H })
}

fn thumb(pick: SharePick, stop: &AtomicBool) -> Option<Thumb> {
    let mut c = capturer(source_type(pick.kind), false)?;
    let source = c.get_source_list().into_iter().find(|s| s.id() == pick.id)?;
    let (tx, rx) = std::sync::mpsc::channel();
    c.start_capture(Some(source), move |r| {
        let _ = tx.send(match r {
            Ok(f) => Ok(shrink(f.data(), f.stride() as usize, f.width().max(0) as usize, f.height().max(0) as usize)),
            Err(CaptureError::Temporary) => Ok(None),
            Err(CaptureError::Permanent) => Err(()),
        });
    });
    // The first pictures can be missing or blank while the capture warms up.
    let until = Instant::now() + Duration::from_millis(600);
    let mut last = None;
    while Instant::now() < until && !stop.load(Ordering::SeqCst) {
        c.capture_frame();
        std::thread::sleep(Duration::from_millis(30));
        while let Ok(r) = rx.try_recv() {
            match r {
                Ok(Some(t)) => {
                    let blank = t.rgba.chunks_exact(4).all(|p| p == &t.rgba[..4]);
                    last = Some(t);
                    if !blank {
                        return last;
                    }
                }
                Ok(None) => {}
                Err(()) => return last,
            }
        }
    }
    last
}

/// A B,G,R,A picture made small enough for the picker, as R,G,B,A without see-through parts.
fn shrink(data: &[u8], stride: usize, w: usize, h: usize) -> Option<Thumb> {
    if w == 0 || h == 0 || data.len() < stride * (h - 1) + w * 4 {
        return None;
    }
    let scale = (THUMB_W as f64 / w as f64).min(THUMB_H as f64 / h as f64).min(1.0);
    let (tw, th) = (((w as f64 * scale) as usize).max(1), ((h as f64 * scale) as usize).max(1));
    let mut rgba = Vec::with_capacity(tw * th * 4);
    for y in 0..th {
        let (y0, y1) = (y * h / th, ((y + 1) * h / th).max(y * h / th + 1));
        for x in 0..tw {
            let (x0, x1) = (x * w / tw, ((x + 1) * w / tw).max(x * w / tw + 1));
            let (mut sum, mut n) = ([0u32; 3], 0u32);
            // a few points of each block are enough for a picture this small
            for sy in (y0..y1).step_by(((y1 - y0) / 4).max(1)) {
                for sx in (x0..x1).step_by(((x1 - x0) / 4).max(1)) {
                    let at = sy * stride + sx * 4;
                    for (s, v) in sum.iter_mut().zip(&data[at..at + 3]) {
                        *s += *v as u32;
                    }
                    n += 1;
                }
            }
            rgba.extend([(sum[2] / n) as u8, (sum[1] / n) as u8, (sum[0] / n) as u8, 255]);
        }
    }
    Some(Thumb { rgba, width: tw as u32, height: th as u32 })
}

/// The largest picture sent.
const MOST: (f64, f64) = (1920.0, 1080.0);

/// The sharer's own view: the window is drawn without the graphics card, so it gets no more than
/// 30 pictures a second.
const PREVIEW_EVERY: Duration = Duration::from_millis(33);

/// The sharer's side of a share: their own view, and how the pictures get through.
pub struct Preview {
    pub flow: Arc<Flow>,
    /// The size to make a picture in, given its full size.
    pub size: Box<dyn Fn((u32, u32)) -> (u32, u32) + Send>,
    pub show: Box<dyn Fn(Picture, &AtomicBool) + Send>,
}

pub struct ScreenShare {
    stop: Arc<AtomicBool>,
    id: u64,
    pick: Option<SharePick>,
    fps: Arc<AtomicU32>,
}

impl ScreenShare {
    /// Starts capturing on its own thread. `ended` runs once if the capture cannot start or the
    /// person stops it outside the app (the portal's or the system's own Stop). `showing` runs
    /// once the first picture is there (on Wayland: after the person picked a screen). `preview`
    /// gets what the others see, in the size it is shown in, for the sharer's own call window.
    pub fn start(
        source: NativeVideoSource,
        quality: ShareQuality,
        pick: Option<SharePick>,
        showing: impl FnOnce(u64) + Send + 'static,
        preview: Preview,
        ended: impl FnOnce(u64, Option<String>) + Send + 'static,
    ) -> ScreenShare {
        static IDS: AtomicU64 = AtomicU64::new(1);
        let id = IDS.fetch_add(1, Ordering::Relaxed);
        let showing = move || showing(id);
        let ended = move |why| ended(id, why);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let fps = Arc::new(AtomicU32::new(quality.fps()));
        let pace = fps.clone();
        std::thread::Builder::new()
            .name("screen-share".into())
            .spawn(move || run(source, pick, pace, flag, showing, preview, ended))
            .expect("screen share thread");
        ScreenShare { stop, id, pick, fps }
    }

    /// What is shared. None: the first screen, or what the desktop asked for itself.
    pub fn pick(&self) -> Option<SharePick> {
        self.pick
    }

    /// Another number of pictures a second, for a share that can't be started anew.
    pub fn set_fps(&self, fps: u32) {
        self.fps.store(fps, Ordering::Relaxed);
    }

    /// What `showing` and `ended` are told, to know which share they are about.
    pub fn id(&self) -> u64 {
        self.id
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

#[allow(clippy::too_many_arguments)]
fn run(source: NativeVideoSource, picked: Option<SharePick>, fps: Arc<AtomicU32>, stop: Arc<AtomicBool>, showing: impl FnOnce() + Send + 'static, preview: Preview, ended: impl FnOnce(Option<String>)) {
    #[cfg(target_os = "linux")]
    if let Err(why) = linux::ready() {
        log::warn!("screen share: {why}");
        ended(Some(why));
        return;
    }
    // Wayland: the desktop portal's own picker (a screen or a window). Elsewhere: what was picked
    // in the app, or else the first screen.
    let portal = wayland();
    #[cfg(target_os = "linux")]
    let kind = if portal { DesktopCaptureSourceType::Generic } else { source_type(picked.map_or(ShareKind::Screen, |p| p.kind)) };
    #[cfg(not(target_os = "linux"))]
    let kind = source_type(picked.map_or(ShareKind::Screen, |p| p.kind));
    let sender = Arc::new(parking_lot::Mutex::new(Sender::new(source, showing, preview, stop.clone())));
    let period = || Duration::from_micros(1_000_000 / fps.load(Ordering::Relaxed).max(1) as u64);
    #[cfg(windows)]
    if let Some(p) = picked.filter(|p| p.kind == ShareKind::Window) {
        if crate::win::minimised(p.id) {
            crate::win::restore(p.id);
            let until = Instant::now() + Duration::from_secs(1);
            while crate::win::minimised(p.id) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            // it is drawn anew
            std::thread::sleep(Duration::from_millis(250));
        }
        if !crate::win::borderless_capture() {
            match grab_window(p.id, period(), &stop, &sender) {
                Grabbed::Stopped => return,
                Grabbed::Closed => {
                    log::warn!("screen share: capture ended");
                    ended(None);
                    return;
                }
                Grabbed::Unfit(why) => log::info!("screen share: using Windows' own capture, with its border: {why}"),
            }
        }
    }
    let Some(mut capturer) = capturer(kind, true) else {
        ended(Some("Screen sharing isn't available here.".into()));
        return;
    };
    let pick = if portal { None } else { capturer.get_source_list().into_iter().find(|s| picked.is_none_or(|p| p.id == s.id())) };
    if pick.is_none() && picked.is_some() && !portal {
        ended(Some("That window or screen isn't there any more.".into()));
        return;
    }

    let failed = Arc::new(AtomicBool::new(false));
    let fail = failed.clone();
    let to = sender.clone();
    capturer.start_capture(pick, move |result| match result {
        // Windows repeats the last picture of a minimised window
        Ok(_) if picked.is_some_and(minimised) => {}
        Ok(frame) => to.lock().send(frame.data(), frame.stride(), frame.width().max(0) as u32, frame.height().max(0) as u32),
        Err(CaptureError::Temporary) => {}
        Err(CaptureError::Permanent) => fail.store(true, Ordering::SeqCst),
    });

    let mut next = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        capturer.capture_frame();
        if failed.load(Ordering::SeqCst) || picked.is_some_and(closed) {
            log::warn!("screen share: capture ended");
            ended(None);
            return;
        }
        if picked.is_some_and(minimised) {
            sender.lock().pause();
        }
        next += period();
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now;
        }
    }
}

/// Turns captured pictures into the call's video.
struct Sender<F: FnOnce()> {
    source: NativeVideoSource,
    showing: Option<F>,
    started: Instant,
    /// The last picture, sent dimmed while the window is minimised.
    last: Option<Shared>,
    paused: Option<Instant>,
    own: OwnView,
    motion: Motion,
    flow: Arc<Flow>,
}

impl<F: FnOnce()> Sender<F> {
    fn new(source: NativeVideoSource, showing: F, preview: Preview, stop: Arc<AtomicBool>) -> Self {
        let flow = preview.flow.clone();
        let own = OwnView::start(preview, stop);
        Sender { source, showing: Some(showing), started: Instant::now(), last: None, paused: None, own, motion: Motion::default(), flow }
    }

    /// `data` is B,G,R,A.
    fn send(&mut self, data: &[u8], stride: u32, w: u32, h: u32) {
        if w < 2 || h < 2 {
            return;
        }
        if let Some(showing) = self.showing.take() {
            showing();
            log::info!("screen share: first picture {w}x{h} after {} ms", self.started.elapsed().as_millis());
        }
        // even sizes for I420
        let (w, h) = (w & !1, h & !1);
        let mut buffer = I420Buffer::new(w, h);
        let (sy, su, sv) = buffer.strides();
        let (y, u, v) = buffer.data_mut();
        // The desktop frame is 32-bit B,G,R,A in memory: libyuv's "ARGB".
        yuv_helper::argb_to_i420(data, stride, y, sy, u, su, v, sv, w as i32, h as i32);
        self.flow.took(self.motion.look(Instant::now(), y, sy as usize, w as usize, h as usize));
        // bigger screens are scaled down, to 1920 x 1080 as on Android or less on a slow line
        let scale = (MOST.0 / w as f64).min(MOST.1 / h as f64).min(1.0) * self.flow.part();
        let buffer = if scale < 1.0 {
            let sw = ((w as f64 * scale) as i32) & !1;
            let sh = ((h as f64 * scale) as i32) & !1;
            buffer.scale(sw.max(2), sh.max(2))
        } else {
            buffer
        };
        self.paused = None;
        let frame = VideoFrame { rotation: VideoRotation::VideoRotation0, timestamp_us: self.time(), frame_metadata: None, buffer };
        self.source.capture_frame(&frame);
        let frame = Arc::new(parking_lot::Mutex::new(frame));
        self.own.put(&frame);
        self.last = Some(frame);
    }

    /// The window is minimised, so there is nothing to show: its last picture, dimmed, with a
    /// pause sign. Repeated twice a second for people who join meanwhile.
    fn pause(&mut self) {
        if self.paused.is_some_and(|at| at.elapsed() < Duration::from_millis(500)) {
            return;
        }
        let time = self.time();
        let Some(shared) = self.last.as_ref() else { return };
        let mut frame = shared.lock();
        if self.paused.is_none() {
            dim(&mut frame.buffer);
            log::info!("screen share: paused, the window is minimised");
        }
        self.paused = Some(Instant::now());
        frame.timestamp_us = time;
        self.source.capture_frame(&*frame);
        drop(frame);
        self.own.put(shared);
    }

    /// One clock for every share: a share that takes another's place goes on in the same video.
    fn time(&self) -> i64 {
        static CLOCK: LazyLock<Instant> = LazyLock::new(Instant::now);
        CLOCK.elapsed().as_micros() as i64 + 1
    }
}

/// A picture as it is sent.
type Shared = Arc<parking_lot::Mutex<VideoFrame<I420Buffer>>>;

/// Makes the sharer's own view on a thread of its own, so that it never holds up what the others get.
struct OwnView {
    slot: Arc<Slot>,
}

#[derive(Default)]
struct Slot {
    waiting: parking_lot::Mutex<(Option<Shared>, bool)>,
    news: parking_lot::Condvar,
}

impl OwnView {
    fn start(preview: Preview, stop: Arc<AtomicBool>) -> OwnView {
        let slot = Arc::new(Slot::default());
        let from = slot.clone();
        std::thread::Builder::new().name("own-screen".into()).spawn(move || Self::run(&from, preview, &stop)).expect("own screen thread");
        OwnView { slot }
    }

    /// A newer picture takes the place of one that wasn't made yet.
    fn put(&self, frame: &Shared) {
        self.slot.waiting.lock().0 = Some(frame.clone());
        self.slot.news.notify_one();
    }

    fn run(slot: &Slot, preview: Preview, stop: &AtomicBool) {
        let mut last: Option<(Shared, (u32, u32))> = None;
        while !stop.load(Ordering::SeqCst) {
            let new = {
                let mut waiting = slot.waiting.lock();
                if waiting.0.is_none() && !waiting.1 {
                    slot.news.wait_for(&mut waiting, crate::RESIZED);
                }
                if waiting.1 {
                    return;
                }
                waiting.0.take()
            };
            let begun = Instant::now();
            // without a new picture the last one is made again if the space it is shown in changed
            let made = if new.is_some() { None } else { last.as_ref().map(|l| l.1) };
            let Some(shared) = new.or_else(|| last.as_ref().map(|l| l.0.clone())) else { continue };
            let picture = {
                let mut frame = shared.lock();
                let size = (preview.size)((frame.buffer.width(), frame.buffer.height()));
                if made == Some(size) {
                    continue;
                }
                picture_in(&mut frame.buffer, size)
            };
            last = Some((shared, (picture.width, picture.height)));
            (preview.show)(picture, stop);
            // a little early is fine, or a 30 a second share would lose every other picture
            if let Some(rest) = (PREVIEW_EVERY * 3 / 4).checked_sub(begun.elapsed()) {
                std::thread::sleep(rest);
            }
        }
    }
}

impl Drop for OwnView {
    fn drop(&mut self) {
        self.slot.waiting.lock().1 = true;
        self.slot.news.notify_one();
    }
}

/// A picture for the window, made in this size: the window itself scales by leaving out pixels.
pub(crate) fn picture_in(buffer: &mut I420Buffer, size: (u32, u32)) -> Picture {
    if size == (buffer.width(), buffer.height()) {
        return rgba(buffer);
    }
    rgba(&buffer.scale(size.0 as i32, size.1 as i32))
}

fn rgba(buffer: &I420Buffer) -> Picture {
    let (w, h) = (buffer.width(), buffer.height());
    let mut out = vec![0u8; (w * h * 4) as usize];
    let ((sy, su, sv), (y, u, v)) = (buffer.strides(), buffer.data());
    // libyuv's "ABGR" is R,G,B,A in memory
    yuv_helper::i420_to_abgr(y, sy, u, su, v, sv, &mut out, w * 4, w as i32, h as i32);
    Picture::new(w, h, out)
}

/// Darkens a picture and draws two white bars on a dark disc in its middle.
fn dim(buffer: &mut I420Buffer) {
    let (w, h) = (buffer.width() as i32, buffer.height() as i32);
    let (sy, su, sv) = buffer.strides();
    let (y, u, v) = buffer.data_mut();
    let radius = (w.min(h) / 7).max(4);
    let (bar_in, bar_out, bar_h) = (radius * 2 / 15, radius * 6 / 15, radius * 7 / 15);
    for (row, line) in y.chunks_mut(sy as usize).take(h as usize).enumerate() {
        for (col, p) in line.iter_mut().take(w as usize).enumerate() {
            let (dx, dy) = ((col as i32 - w / 2).abs(), (row as i32 - h / 2).abs());
            *p = if dx >= bar_in && dx < bar_out && dy < bar_h {
                235
            } else if dx * dx + dy * dy < radius * radius {
                28
            } else {
                16 + ((*p as i32 - 16).max(0) * 35 / 100) as u8
            };
        }
    }
    for (plane, stride) in [(u, su), (v, sv)] {
        for (row, line) in plane.chunks_mut(stride as usize).take((h as usize).div_ceil(2)).enumerate() {
            for (col, p) in line.iter_mut().take((w as usize).div_ceil(2)).enumerate() {
                let (dx, dy) = (col as i32 * 2 - w / 2, row as i32 * 2 - h / 2);
                *p = if dx * dx + dy * dy < radius * radius { 128 } else { (128 + (*p as i32 - 128) * 35 / 100) as u8 };
            }
        }
    }
}

#[cfg(windows)]
enum Grabbed {
    Stopped,
    Closed,
    /// The window can't be shared well this way.
    Unfit(&'static str),
}

/// Shares a window without the yellow border. Gives up on windows that stay black and on ones
/// that take too long to draw.
#[cfg(windows)]
fn grab_window<F: FnOnce()>(id: u64, period: Duration, stop: &AtomicBool, sender: &parking_lot::Mutex<Sender<F>>) -> Grabbed {
    let mut grabber = crate::win::Grabber::new(id);
    let begun = Instant::now();
    let mut good = false;
    let (mut n, mut spent) = (0u32, Duration::ZERO);
    let mut next = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        if crate::win::closed(id) {
            return Grabbed::Closed;
        }
        if crate::win::minimised(id) {
            sender.lock().pause();
        } else {
            let at = Instant::now();
            if let Some(shot) = grabber.grab(true) {
                good = good || !shot.black();
                if good {
                    sender.lock().send(shot.data, shot.stride as u32, shot.w as u32, shot.h as u32);
                    n += 1;
                    spent += at.elapsed();
                    if n == 60 {
                        log::info!("screen share: {:.1} ms a picture", spent.as_secs_f64() * 1000.0 / 60.0);
                        // still better than the border; a program that reads the screen
                        // meanwhile (a recorder) can double the time
                        if spent / 60 > Duration::from_millis(66) {
                            return Grabbed::Unfit("too slow");
                        }
                    }
                }
            }
            if !good && begun.elapsed() > Duration::from_millis(700) {
                return Grabbed::Unfit("no picture");
            }
        }
        next += period;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now;
        }
    }
    Grabbed::Stopped
}

/// Whether a shared window is gone. Windows' capture keeps giving its last picture then, without
/// an error; on X11 the capture itself reports it.
fn closed(pick: SharePick) -> bool {
    #[cfg(windows)]
    return pick.kind == ShareKind::Window && crate::win::closed(pick.id);
    #[cfg(not(windows))]
    {
        let _ = pick;
        false
    }
}

/// Whether a shared window is minimised, so that Windows has no picture of it.
fn minimised(pick: SharePick) -> bool {
    #[cfg(windows)]
    return pick.kind == ShareKind::Window && crate::win::minimised(pick.id);
    #[cfg(not(windows))]
    {
        let _ = pick;
        false
    }
}

/// Whether the person first picks what to share in the desktop's own dialog.
pub fn wayland() -> bool {
    #[cfg(target_os = "linux")]
    return linux::wayland();
    #[cfg(not(target_os = "linux"))]
    false
}

#[cfg(target_os = "linux")]
pub mod linux {
    /// The compositor the app is really running on: WAYLAND_DISPLAY can be left over from an
    /// earlier session, so it has to answer.
    fn compositor() -> bool {
        let Some(name) = std::env::var_os("WAYLAND_DISPLAY").filter(|n| !n.is_empty()) else { return false };
        // An absolute name stands on its own when joined.
        let path = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default()).join(name);
        std::os::unix::net::UnixStream::connect(path).is_ok()
    }

    pub fn wayland() -> bool {
        compositor() || std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland")
    }

    /// WebRTC only uses the portal when XDG_SESSION_TYPE says "wayland", but a compositor started
    /// from a console login (sway and Hyprland often are) leaves it at "tty". Must run before
    /// the app starts any thread, as it changes the environment.
    pub fn prepare_session() {
        if compositor() && std::env::var("XDG_SESSION_TYPE").map_or(true, |v| v != "wayland") {
            std::env::set_var("XDG_SESSION_TYPE", "wayland");
        }
    }

    /// Checks what WebRTC needs for capturing, because it reports a missing portal like a
    /// cancelled picker, and ends the whole app when one of these libraries is missing.
    pub fn ready() -> Result<(), String> {
        let portal = wayland();
        let needed: &[&str] = if portal {
            &["libX11.so.6", "libXext.so.6", "libXfixes.so.3", "libXdamage.so.1", "libXrandr.so.2", "libXcomposite.so.1", "libgbm.so.1", "libdrm.so.2", "libpipewire-0.3.so.0"]
        } else {
            &["libX11.so.6", "libXext.so.6", "libXfixes.so.3", "libXdamage.so.1", "libXrandr.so.2", "libXcomposite.so.1"]
        };
        for lib in needed {
            // SAFETY: plain system libraries, the ones WebRTC is about to load itself.
            if unsafe { libloading::Library::new(lib) }.is_err() {
                return Err(format!("Your screen can't be shared: {lib} is not installed."));
            }
        }
        if portal {
            return screen_cast().map_err(|e| {
                log::warn!("screen share: portal: {e}");
                "Your screen can't be shared: this desktop's screen sharing portal (xdg-desktop-portal) isn't available.".into()
            });
        }
        Ok(())
    }

    fn screen_cast() -> zbus::Result<()> {
        let bus = zbus::blocking::Connection::session()?;
        let portal: zbus::blocking::Proxy = zbus::blocking::proxy::Builder::new(&bus)
            .destination("org.freedesktop.portal.Desktop")?
            .path("/org/freedesktop/portal/desktop")?
            .interface("org.freedesktop.portal.ScreenCast")?
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()?;
        portal.get_property::<u32>("version").map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrink_keeps_shape_and_colours() {
        // blue left half, red right half, with padding at the end of each row
        let (w, h, stride) = (800usize, 400usize, 800 * 4 + 16);
        let mut data = vec![0u8; stride * h];
        for y in 0..h {
            for x in 0..w {
                let at = y * stride + x * 4;
                data[at..at + 4].copy_from_slice(if x < w / 2 { &[255, 0, 0, 0] } else { &[0, 0, 255, 0] });
            }
        }
        let t = shrink(&data, stride, w, h).unwrap();
        assert_eq!((t.width, t.height), (356, 178));
        assert_eq!(t.rgba[..4], [0, 0, 255, 255]);
        assert_eq!(t.rgba[t.rgba.len() - 4..], [255, 0, 0, 255]);
        assert_eq!(shrink(&[1, 2, 3, 0], 4, 1, 1).unwrap().rgba, [3, 2, 1, 255]);
        assert!(shrink(&[], 0, 0, 0).is_none());
    }

    #[test]
    fn a_paused_picture_is_dark_with_a_pause_sign() {
        let mut b = I420Buffer::new(640, 360);
        let (sy, ..) = b.strides();
        b.data_mut().0.fill(235);
        dim(&mut b);
        let y = b.data().0;
        let at = |x: usize, row: usize| y[row * sy as usize + x];
        assert_eq!(at(10, 10), 16 + 76);
        assert_eq!(at(320, 180), 28); // between the bars
        assert_eq!((at(320 - 13, 180), at(320 + 13, 180)), (235, 235));
        assert_eq!(at(320, 180 - 45), 28);
    }
}
