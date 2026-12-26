//! A shared screen that stays on the graphics chip, as Secpar does it: Windows hands over the picture as a texture, the
//! chip makes it smaller and turns its colours, and the chip's own H.264 encoder (Quick Sync, NVENC or AMD's, through
//! Media Foundation) compresses it. Done by the processor this took more than a laptop has left during a call.
//! Only shares use the chip. The window is still drawn by the processor, and a PC without such an encoder shares the old way.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use livekit::webrtc::video_frame::{EncodedFrameType, EncodedVideoCodec, EncodedVideoFrame};
use livekit::webrtc::video_source::native::NativeVideoSource;
use livekit::webrtc::video_source::VideoResolution;
use windows::core::{Interface, Result};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{E_FAIL, HWND};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, DXGI_ERROR_WAS_STILL_DRAWING};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

use crate::gpucheck::{self, check, AtWork};
use crate::gpu::{Chip, Encoder, Moved, Scaler};
use crate::h264;
use crate::model::Picture;
use crate::screen::ShareQuality;
use crate::small;

/// The largest picture sent.
const MOST: (u32, u32) = (1920, 1080);

/// The chip failed during a share: the processor does it from now on.
static LOST: AtomicBool = AtomicBool::new(false);

pub fn lost() {
    LOST.store(true, Ordering::SeqCst);
}

/// Whether this PC's graphics chip can compress a shared screen. The first question takes a moment.
pub fn available() -> bool {
    static CAN: OnceLock<bool> = OnceLock::new();
    if LOST.load(Ordering::SeqCst) {
        return false;
    }
    *CAN.get_or_init(|| {
        if std::env::var_os("HEARTH_SHARE_CPU").is_some() {
            return false;
        }
        let begun = Instant::now();
        if AtWork::crashed_before() {
            log::warn!("screen share: the app ended twice while the graphics chip was at work, so the processor does it");
            return false;
        }
        let _work = AtWork::begin(gpucheck::CHECK);
        match Chip::new().and_then(|chip| check(&chip)) {
            Ok(name) => {
                log::info!("screen share: {name} compresses it ({} ms to find out)", begun.elapsed().as_millis());
                true
            }
            Err(e) => {
                log::info!("screen share: the processor compresses it, the graphics chip can't ({e})");
                false
            }
        }
    })
}

/// How large the picture goes out for what the line takes.
struct Fit {
    quality: ShareQuality,
    level: usize,
    since: Instant,
    wants: usize,
}

/// Of the full width and height.
const SIZES: [f64; 4] = [1.0, 2.0 / 3.0, 0.5, 1.0 / 3.0];
/// Bits a pixel of a moving picture needs to look all right.
const BITS: f64 = 0.035;

impl Fit {
    fn new(quality: ShareQuality) -> Fit {
        Fit { quality, level: 0, since: Instant::now(), wants: 0 }
    }

    /// The part of the full size to send now.
    fn look(&mut self, now: Instant, full: (u32, u32), bitrate: u32, moving: bool) -> f64 {
        let need = |level: usize| full.0 as f64 * full.1 as f64 * SIZES[level] * SIZES[level] * self.quality.fps() as f64 * BITS;
        let wants = if self.quality == ShareQuality::Sharp || (!moving && self.quality == ShareQuality::Everyday) {
            0
        } else {
            // going up again takes some room to spare, or it would swing between two sizes
            (0..SIZES.len()).find(|l| bitrate as f64 >= need(*l) * if *l < self.level { 1.3 } else { 1.0 }).unwrap_or(SIZES.len() - 1)
        };
        // a still page gets sharp again soon, a faster line has to last
        let wait = match (wants < self.level, moving) {
            (true, true) => 3000,
            (true, false) => 600,
            _ => 2500,
        };
        if wants != self.wants || wants == self.level {
            (self.wants, self.since) = (wants, now);
        } else if now - self.since >= Duration::from_millis(wait) {
            self.level = wants;
            log::info!("screen share: {:.0} kbit/s, sent at {:.0} % of its size", bitrate as f64 / 1000.0, SIZES[wants] * 100.0);
        }
        SIZES[self.level]
    }
}

/// The largest size inside `most`, in even numbers and never larger than it is.
fn fitted((w, h): (u32, u32), part: f64) -> (u32, u32) {
    let scale = (MOST.0 as f64 / w as f64).min(MOST.1 as f64 / h as f64).min(1.0) * part;
    let even = |v: u32| (((v as f64 * scale).round() as u32) & !1).max(128);
    (even(w), even(h))
}

/// The size a picture is sent at when the line takes it.
pub fn whole(full: (u32, u32)) -> (u32, u32) {
    fitted(full, 1.0)
}

/// Somebody who can't read a picture asks for a whole new one. Now and then that is a lost packet or a newcomer; second after
/// second it is the pictures.
fn unreadable(asked: &VecDeque<Instant>) -> bool {
    let Some(first) = asked.front() else { return false };
    let mut seconds: Vec<u64> = asked.iter().map(|t| (*t - *first).as_secs()).collect();
    seconds.dedup();
    seconds.len() >= 10
}

/// What the encoder's thread tells about the pictures that went out.
#[derive(Default)]
struct Went {
    bytes: AtomicU64,
}

/// An encoder with what makes the pictures its size, and its number.
type Working = (Encoder, Scaler, u32);
/// The same for the small size.
type WorkingSmall = (Encoder, Scaler);

/// The small size for people on a slow line (small.rs). The share goes on without it when the chip has no room for one more.
struct Small {
    encoder: Option<WorkingSmall>,
    next: Option<Receiver<Result<Moved<WorkingSmall>>>>,
    /// How many were opened, and whose pictures go out.
    opened: u32,
    current: Arc<parking_lot::Mutex<u32>>,
    /// When what is shared last got another size.
    resized: Option<Instant>,
    last: Option<Instant>,
    /// Its encoder is new, or somebody needs a whole picture.
    key: bool,
    off: bool,
}

impl Small {
    fn new() -> Small {
        small::begin();
        Small { encoder: None, next: None, opened: 0, current: Arc::default(), resized: None, last: None, key: true, off: false }
    }

    fn close(&mut self) {
        if let Some(old) = self.encoder.take() {
            let old = Moved(old);
            std::thread::spawn(move || drop(old.get()));
        }
    }

    /// With every picture of the share, whose full size is `full`.
    fn add(&mut self, chip: &Arc<Chip>, from: &ID3D11Texture2D, full: (u32, u32), time: i64, now: Instant) {
        if self.off {
            return;
        }
        let Some((bitrate, key)) = small::wanted() else {
            self.next = None;
            return self.close();
        };
        self.key |= key;
        if self.last.is_some_and(|l| now - l < Duration::from_micros(900_000 / small::FPS as u64)) {
            return;
        }
        if let Err(e) = self.make(chip, from, full, time, now, bitrate) {
            log::info!("screen share: no small size for slow lines ({e})");
            self.next = None;
            self.close();
            self.off = true;
        } else {
            self.last = Some(now);
        }
    }

    fn make(&mut self, chip: &Arc<Chip>, from: &ID3D11Texture2D, full: (u32, u32), time: i64, now: Instant, bitrate: u32) -> Result<()> {
        let size = fitted(full, 0.5);
        if let Some(next) = self.next.take() {
            match next.try_recv() {
                Ok(made) => {
                    let new = made?.get();
                    self.close();
                    *self.current.lock() = self.opened;
                    self.encoder = Some(new);
                    self.key = true;
                }
                Err(TryRecvError::Empty) => self.next = Some(next),
                Err(_) => return Err(E_FAIL.into()),
            }
        }
        if let Some((e, s)) = self.encoder.as_mut().filter(|(_, s)| s.from != full) {
            // while a window is being dragged to another size its encoder stays
            *s = Scaler::new(chip, full, e.size, true)?;
            self.resized = Some(now);
        }
        let dragged = self.resized.is_some_and(|r| now - r < Duration::from_millis(700));
        if self.next.is_none() && !dragged && self.encoder.as_ref().is_none_or(|(e, _)| e.size != size) {
            self.open(chip, full, size, bitrate);
        }
        let Some((encoder, scaler)) = &mut self.encoder else { return Ok(()) };
        encoder.set_bitrate(bitrate);
        if encoder.is_broken() || encoder.is_stuck() {
            return Err(E_FAIL.into());
        }
        if !encoder.ready() {
            return Ok(());
        }
        encoder.encode(time, std::mem::take(&mut self.key), |to| scaler.draw(chip, from, to))
    }

    /// On another thread, as it takes up to 0.3 s.
    fn open(&mut self, chip: &Arc<Chip>, full: (u32, u32), size: (u32, u32), bitrate: u32) {
        self.opened += 1;
        let (mine, current, chip) = (self.opened, self.current.clone(), Moved(chip.clone()));
        let (tx, next) = mpsc::channel();
        std::thread::spawn(move || {
            let chip = chip.get();
            let out = move |data: &[u8], _: i64, key: bool| {
                // a late picture of the encoder before would spoil this one's
                let current = current.lock();
                if *current == mine {
                    small::picture(&h264::tidy(data), key, size);
                }
            };
            let made = Encoder::open(&chip, size, small::FPS, bitrate, out).and_then(|e| {
                e.settle();
                Ok(Moved((e, Scaler::new(&chip, full, size, true)?)))
            });
            let _ = tx.send(made);
        });
        self.next = Some(next);
    }
}

impl Drop for Small {
    fn drop(&mut self) {
        // nothing of this share may go out with the next one
        *self.current.lock() = 0;
    }
}

/// What a picture was captured at and is sent at.
type Shape = ((u32, u32), (u32, u32));

/// Sends pictures to the call through the chip.
pub struct GpuOut {
    chip: Arc<Chip>,
    source: NativeVideoSource,
    stop: Arc<AtomicBool>,
    quality: ShareQuality,
    encoder: Option<Working>,
    /// The next one, for another size. Opening one takes up to 0.3 s, so the one before goes on meanwhile.
    next: Option<(Shape, Receiver<Result<Moved<Working>>>)>,
    /// The last picture, as it was captured.
    kept: Option<(ID3D11Texture2D, (u32, u32))>,
    /// A new size of what is shared, and since when: while a window is being dragged to another size its encoder stays.
    resized: Option<((u32, u32), Instant)>,
    fit: Fit,
    small: Small,
    target: u32,
    went: Arc<Went>,
    /// Which encoder's pictures go out.
    current: Arc<parking_lot::Mutex<u32>>,
    opened: u32,
    /// Pictures given to the encoder since `looked`, and how many a second it was.
    given: u32,
    pace: f64,
    looked: (Instant, u64),
    moving: bool,
    key: bool,
    /// When somebody asked for a whole new picture lately.
    asked: VecDeque<Instant>,
    _work: AtWork,
}

// SAFETY: the device takes calls from several threads (`Chip::new`), and one share uses this one at a time.
unsafe impl Send for GpuOut {}

impl GpuOut {
    pub fn new(source: NativeVideoSource, quality: ShareQuality, stop: Arc<AtomicBool>) -> Result<GpuOut> {
        Ok(GpuOut {
            chip: Arc::new(Chip::new()?),
            source,
            stop,
            quality,
            encoder: None,
            next: None,
            kept: None,
            resized: None,
            fit: Fit::new(quality),
            small: Small::new(),
            target: 2_500_000,
            went: Arc::default(),
            current: Arc::default(),
            opened: 0,
            given: 0,
            pace: quality.fps() as f64,
            looked: (Instant::now(), 0),
            moving: true,
            key: true,
            asked: VecDeque::new(),
            _work: AtWork::begin(gpucheck::SHARE),
        })
    }

    fn keep(&mut self, size: (u32, u32)) -> Result<ID3D11Texture2D> {
        if self.kept.as_ref().is_none_or(|k| k.1 != size) {
            self.kept = Some((self.chip.texture(size, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE, false)?, size));
        }
        Ok(self.kept.as_ref().unwrap().0.clone())
    }

    /// A picture that is in normal memory, as B,G,R,A.
    pub fn send(&mut self, data: &[u8], stride: u32, w: u32, h: u32, time: i64) -> Result<()> {
        assert!(data.len() >= stride as usize * (h as usize - 1) + w as usize * 4);
        let to = self.keep((w, h))?;
        // SAFETY: the texture has this size and `data` holds that many lines.
        unsafe { self.chip.context.UpdateSubresource(&to, 0, None, data.as_ptr() as *const _, stride, 0) };
        self.again(time)
    }

    fn send_texture(&mut self, from: &ID3D11Texture2D, w: u32, h: u32, time: i64) -> Result<()> {
        let to = self.keep((w, h))?;
        let part = D3D11_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 };
        // SAFETY: the part lies inside both textures, checked by the caller.
        unsafe { self.chip.context.CopySubresourceRegion(&to, 0, 0, 0, 0, from, 0, Some(&part)) };
        self.again(time)
    }

    /// Sends the last picture (once more).
    pub fn again(&mut self, time: i64) -> Result<()> {
        let Some((from, full)) = self.kept.clone() else { return Ok(()) };
        let now = Instant::now();
        if let Some(rate) = self.source.take_rate_control_request() {
            self.target = (rate.target_bitrate_bps.min(self.quality.bitrate()) as u32).max(100_000);
        }
        if self.source.take_keyframe_request() {
            self.key = true;
            self.asked.push_back(now);
            self.asked.retain(|t| now - *t < Duration::from_secs(15));
            if unreadable(&self.asked) {
                log::warn!("screen share: the others can't read what the graphics chip makes");
                return Err(E_FAIL.into());
            }
        }
        let since = now - self.looked.0;
        if since >= Duration::from_secs(1) {
            let bytes = self.went.bytes.load(Ordering::Relaxed);
            let used = (bytes - self.looked.1) as f64 * 8.0 / since.as_secs_f64();
            self.moving = used > self.target as f64 * 0.5;
            self.looked = (now, bytes);
            self.pace = std::mem::take(&mut self.given) as f64 / since.as_secs_f64();
        }
        let part = self.fit.look(now, full, self.target, self.moving);
        let size = fitted(full, part);
        let fits = self.encoder.as_ref().is_some_and(|(_, s, _)| s.from == full && s.to == size);
        if !fits {
            match &mut self.encoder {
                None => {
                    let opened = self.opening((full, size));
                    self.take(opened()?);
                    self.settle();
                }
                Some((e, s, _)) => {
                    if s.from != full {
                        *s = Scaler::new(&self.chip, full, e.size, true)?;
                        self.resized = Some((full, now));
                    }
                    let dragged = self.resized.is_some_and(|r| now - r.1 < Duration::from_millis(300));
                    if !dragged {
                        self.change((full, size))?;
                    }
                }
            }
        }
        if fits {
            self.next = None;
        }
        let (encoder, scaler, _) = self.encoder.as_mut().unwrap();
        // it shares its bits out over the full number of pictures; with fewer, each may be larger
        let more = (self.quality.fps() as f64 / self.pace.max(1.0)).clamp(1.0, 2.0);
        encoder.set_bitrate((self.target as f64 * more) as u32);
        if encoder.is_broken() || encoder.is_stuck() {
            log::warn!("screen share: the graphics chip gives no more pictures");
            return Err(E_FAIL.into());
        }
        if !encoder.ready() {
            return Ok(()); // it is still busy with the ones before
        }
        self.given += 1;
        let chip = &self.chip;
        self.small.add(chip, &from, full, time, now);
        encoder.encode(time, std::mem::take(&mut self.key), |to| scaler.draw(chip, &from, to))
    }

    /// Goes on with an encoder for another size once there is one.
    fn change(&mut self, shape: Shape) -> Result<()> {
        if let Some((_, next)) = self.next.take_if(|n| n.0 == shape) {
            match next.try_recv() {
                Err(TryRecvError::Empty) => self.next = Some((shape, next)),
                Ok(Ok(e)) if e.0 .0.ready() => self.take(e),
                other => {
                    // some chips take only so many at a time
                    if let Ok(Err(e)) = other {
                        log::info!("screen share: no second encoder ({e})");
                    }
                    self.encoder = None;
                    let opened = self.opening(shape);
                    self.take(opened()?);
                    self.settle();
                }
            }
            return Ok(());
        }
        let (tx, next) = mpsc::channel();
        let opening = Moved(self.opening(shape));
        std::thread::spawn(move || {
            let made = opening.get()();
            if let Ok(e) = &made {
                e.0 .0.settle();
            }
            let _ = tx.send(made);
        });
        self.next = Some((shape, next));
        Ok(())
    }

    fn take(&mut self, new: Moved<Working>) {
        let new = new.get();
        *self.current.lock() = new.2;
        self.key = true;
        if let Some(old) = self.encoder.replace(new) {
            let old = Moved(old);
            std::thread::spawn(move || drop(old.get()));
        }
    }

    fn settle(&self) {
        if let Some(e) = &self.encoder {
            e.0.settle();
        }
    }

    fn opening(&mut self, (full, size): Shape) -> impl FnOnce() -> Result<Moved<Working>> + 'static + use<> {
        let (source, stop, went, current) = (self.source.clone(), self.stop.clone(), self.went.clone(), self.current.clone());
        self.opened += 1;
        let mine = self.opened;
        let resolution = VideoResolution { width: size.0, height: size.1 };
        let out = move |data: &[u8], time: i64, key: bool| {
            // another share may have taken over this one's video, or another encoder: a late picture of the old one
            // would spoil the new one's
            let current = current.lock();
            if *current != mine || stop.load(Ordering::SeqCst) {
                return;
            }
            went.bytes.fetch_add(data.len() as u64, Ordering::Relaxed);
            source.capture_encoded_frame(&EncodedVideoFrame {
                codec: EncodedVideoCodec::H264,
                payload: &h264::tidy(data),
                timestamp_us: time,
                frame_type: if key { EncodedFrameType::Key } else { EncodedFrameType::Delta },
                resolution: resolution.clone(),
                frame_metadata: None,
            });
        };
        let (chip, fps, target) = (self.chip.clone(), self.quality.fps(), self.target);
        move || {
            let encoder = Encoder::open(&chip, size, fps, target, out)?;
            Ok(Moved((encoder, Scaler::new(&chip, full, size, true)?, mine)))
        }
    }

    /// The size the last picture is sent at.
    pub fn sent_size(&self) -> Option<(u32, u32)> {
        self.kept.as_ref().map(|k| fitted(k.1, 1.0))
    }

    /// Makes my own view of the pictures, on another thread.
    pub fn view(&self) -> View {
        View { chip: self.chip.clone(), made: None }
    }

    /// The last picture where it lies, for `View`.
    pub fn picture(&self) -> Option<Lying> {
        self.kept.as_ref().map(|k| Lying(k.0.clone(), k.1))
    }

    /// The last picture as B,G,R,A, at the size it is sent.
    pub fn last(&self) -> Result<Option<Picture>> {
        let (Some((from, full)), Some(size)) = (&self.kept, self.sent_size()) else { return Ok(None) };
        let drawn = self.chip.texture(size, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_RENDER_TARGET, false)?;
        let read = self.chip.texture(size, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_FLAG(0), true)?;
        Scaler::new(&self.chip, *full, size, false)?.draw(&self.chip, from, &drawn)?;
        // SAFETY: as in `own_view`.
        unsafe { self.chip.context.CopyResource(&read, &drawn) };
        read_pixels(&self.chip, &read, size, false).map(Some)
    }
}

/// A picture on the chip.
pub struct Lying(ID3D11Texture2D, pub (u32, u32));
// SAFETY: as for `GpuOut`.
unsafe impl Send for Lying {}

/// My own view of what I share: made smaller by the chip, then read for the window.
pub struct View {
    chip: Arc<Chip>,
    made: Option<(Scaler, ID3D11Texture2D, ID3D11Texture2D, bool)>,
}
// SAFETY: as for `GpuOut`.
unsafe impl Send for View {}

impl View {
    pub fn make(&mut self, from: &Lying, size: (u32, u32)) -> Result<Picture> {
        let size = (size.0.max(2), size.1.max(2));
        if self.made.as_ref().is_none_or(|(s, ..)| s.from != from.1 || s.to != size) {
            // the window's own order of colours where the chip can make it
            self.made = Some(self.with(from, size, DXGI_FORMAT_R8G8B8A8_UNORM).or_else(|_| self.with(from, size, DXGI_FORMAT_B8G8R8A8_UNORM))?);
        }
        let (scaler, drawn, read, turn) = self.made.as_ref().unwrap();
        scaler.draw(&self.chip, &from.0, drawn)?;
        // SAFETY: two textures of one size and format.
        unsafe {
            self.chip.context.CopyResource(read, drawn);
            self.chip.context.Flush();
        }
        read_pixels(&self.chip, read, size, *turn)
    }

    fn with(&self, from: &Lying, size: (u32, u32), format: DXGI_FORMAT) -> Result<(Scaler, ID3D11Texture2D, ID3D11Texture2D, bool)> {
        let scaler = Scaler::new(&self.chip, from.1, size, false)?;
        let drawn = self.chip.texture(size, format, D3D11_BIND_RENDER_TARGET, false)?;
        scaler.draw(&self.chip, &from.0, &drawn)?;
        Ok((scaler, drawn, self.chip.texture(size, format, D3D11_BIND_FLAG(0), true)?, format == DXGI_FORMAT_B8G8R8A8_UNORM))
    }
}

/// A readable texture's pixels. `turn`: from B,G,R,A to R,G,B,A.
fn read_pixels(chip: &Chip, from: &ID3D11Texture2D, (w, h): (u32, u32), turn: bool) -> Result<Picture> {
    let line = w as usize * 4;
    let mut out = Vec::with_capacity(line * h as usize);
    // SAFETY: a readable texture of this size; each line is read inside its pitch.
    unsafe {
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        // a waiting call would keep the others of this device waiting too, the encoder's among them
        let until = Instant::now() + Duration::from_millis(500);
        while let Err(e) = chip.context.Map(from, 0, D3D11_MAP_READ, D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32, Some(&mut map)) {
            if e.code() != DXGI_ERROR_WAS_STILL_DRAWING || Instant::now() > until {
                return Err(e);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        for y in 0..h as usize {
            out.extend_from_slice(std::slice::from_raw_parts((map.pData as *const u8).add(y * map.RowPitch as usize), line));
        }
        chip.context.Unmap(from, 0);
    }
    if turn {
        for p in out.chunks_exact_mut(4) {
            p.swap(0, 2);
        }
    }
    Ok(Picture::new(w, h, out))
}

/// Windows' own capture of a window or a screen, which hands over textures.
pub struct Capture {
    device: IDirect3DDevice,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    size: SizeInt32,
    news: Arc<(parking_lot::Mutex<bool>, parking_lot::Condvar)>,
}

const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

impl Capture {
    pub fn new(out: &GpuOut, id: u64, window: bool) -> Result<Capture> {
        // SAFETY: a handle Windows checks itself, and a live device.
        let (item, device): (GraphicsCaptureItem, IDirect3DDevice) = unsafe {
            let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
            let item = if window { interop.CreateForWindow(HWND(id as usize as *mut _))? } else { interop.CreateForMonitor(HMONITOR(id as usize as *mut _))? };
            (item, CreateDirect3D11DeviceFromDXGIDevice(&out.chip.device.cast::<IDXGIDevice>()?)?.cast()?)
        };
        let size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, FORMAT, 2, size)?;
        let news: Arc<(parking_lot::Mutex<bool>, parking_lot::Condvar)> = Arc::default();
        let told = news.clone();
        pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
            *told.0.lock() = true;
            told.1.notify_one();
            Ok(())
        }))?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsBorderRequired(false);
        session.StartCapture()?;
        Ok(Capture { device, pool, session, size, news })
    }

    /// Waits for something new on the screen.
    pub fn wait(&self, most: Duration) -> bool {
        let mut new = self.news.0.lock();
        if !*new {
            self.news.1.wait_for(&mut new, most);
        }
        std::mem::take(&mut *new)
    }

    /// Sends the newest picture. False when there is none.
    pub fn send(&mut self, out: &mut GpuOut, time: i64) -> Result<bool> {
        let mut newest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            newest = Some(frame);
        }
        let Some(frame) = newest else { return Ok(false) };
        let now = frame.ContentSize()?;
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        // SAFETY: the surface of a live frame.
        let texture: ID3D11Texture2D = unsafe { access.GetInterface()? };
        let (w, h) = (now.Width.min(self.size.Width), now.Height.min(self.size.Height));
        let sent = w >= 2 && h >= 2;
        if sent {
            out.send_texture(&texture, w as u32, h as u32, time)?;
        }
        let _ = frame.Close();
        if now.Width != self.size.Width || now.Height != self.size.Height {
            self.size = SizeInt32 { Width: now.Width.max(1), Height: now.Height.max(1) };
            self.pool.Recreate(&self.device, FORMAT, 2, self.size)?;
        }
        Ok(sent)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_lost_pictures_are_not_an_unreadable_share() {
        let t = Instant::now();
        let at = |ms: &[u64]| ms.iter().map(|m| t + Duration::from_millis(*m)).collect::<VecDeque<_>>();
        assert!(!unreadable(&at(&[])));
        assert!(!unreadable(&at(&[0, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950, 4000])));
        assert!(unreadable(&at(&[0, 1100, 2100, 3100, 4100, 5100, 6100, 7100, 8100, 9100])));
    }

    #[test]
    fn a_slow_line_gets_a_smaller_moving_picture_but_a_whole_page() {
        let mut fit = Fit::new(ShareQuality::Everyday);
        let begun = Instant::now();
        let at = |s: u64| begun + Duration::from_secs(s);
        assert_eq!(fit.look(at(0), (1920, 1080), 1_000_000, true), 1.0);
        assert_eq!(fit.look(at(4), (1920, 1080), 1_000_000, true), 2.0 / 3.0);
        fit.look(at(5), (1920, 1080), 1_000_000, false);
        assert_eq!(fit.look(at(6), (1920, 1080), 1_000_000, false), 1.0);
        let mut game = Fit::new(ShareQuality::Gaming);
        game.look(at(0), (1920, 1080), 9_000_000, true);
        assert_eq!(game.look(at(9), (1920, 1080), 9_000_000, true), 1.0);
    }

    #[test]
    fn pictures_keep_their_shape() {
        assert_eq!(fitted((1125, 634), 1.0), (1124, 634));
        assert_eq!(fitted((3840, 2160), 1.0), (1920, 1080));
        let r = crate::gpu::place((1000, 1000), (200, 100));
        assert_eq!((r.left, r.right, r.top, r.bottom), (50, 150, 0, 100));
    }
}
