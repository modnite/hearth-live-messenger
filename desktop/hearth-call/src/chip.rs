//! Video compressed by the graphics chip: the camera, and on Linux the shared screen too (Windows shares through gpushare.rs).
//! WebRTC opens one encoder here for each size of the camera, as it does with its own
//! (patches/webrtc-sys/src/chip_video_encoder.cpp), so a size nobody watches still costs nothing. When the chip fails the
//! processor goes on in the same video. It is sent as H.264 then, which every client reads.

use std::ffi::c_void;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

/// A picture: brightness, then the two colours at half the size, each with the length of its lines.
pub struct Planes<'a> {
    pub y: (&'a [u8], usize),
    pub u: (&'a [u8], usize),
    pub v: (&'a [u8], usize),
}

pub enum Took {
    Yes,
    /// Not now: this picture is left out.
    Busy,
    Broken,
}

/// Gets each finished picture: its bytes, its time and whether it can be read without the ones before.
pub type Out = Box<dyn FnMut(&[u8], i64, bool) + Send>;

pub trait Encode: Send {
    fn encode(&mut self, picture: &Planes, time: i64, key: bool) -> Took;
    fn rate(&mut self, bitrate: u32);
}

/// Opens an encoder for one size of the camera, on a thread where that may take a while.
type Open = fn(size: (u32, u32), fps: u32, bitrate: u32, out: Out) -> Result<Box<dyn Encode>, String>;

/// Longer than this no driver may take to open.
const OPENS_IN: Duration = Duration::from_secs(3);

enum State {
    Opening(Instant),
    Open(Box<dyn Encode>),
    Failed,
    Closed,
}

struct Shared {
    state: Mutex<State>,
    bitrate: Mutex<u32>,
}

struct Slot {
    shared: Arc<Shared>,
    size: (usize, usize),
    /// HEARTH_TEST_CHIP_FAILS=<n>: it breaks after n pictures, to see what the call does then.
    #[cfg(feature = "test-camera")]
    lasts: std::cell::Cell<Option<u32>>,
}

/// Where the pictures go in WebRTC.
struct To {
    to: *mut c_void,
    out: extern "C" fn(*mut c_void, *const u8, usize, i64, bool),
    done: extern "C" fn(*mut c_void),
}
// SAFETY: chip_video_encoder.cpp takes pictures from any thread.
unsafe impl Send for To {}

impl To {
    fn send(&self, data: &[u8], time: i64, key: bool) {
        (self.out)(self.to, data.as_ptr(), data.len(), time, key);
    }
}

impl Drop for To {
    fn drop(&mut self) {
        (self.done)(self.to);
    }
}

/// `HearthChip` in chip_video_encoder.h.
#[repr(C)]
struct Table {
    open: extern "C" fn(i32, i32, u32, u32, *mut c_void, extern "C" fn(*mut c_void, *const u8, usize, i64, bool), extern "C" fn(*mut c_void)) -> *mut c_void,
    encode: unsafe extern "C" fn(*mut c_void, *const u8, i32, *const u8, i32, *const u8, i32, i64, bool) -> i32,
    rate: unsafe extern "C" fn(*mut c_void, u32),
    close: unsafe extern "C" fn(*mut c_void),
}

extern "C" {
    fn hearth_set_chip(table: *const Table);
}

static OPEN: Mutex<Option<Open>> = Mutex::new(None);
static TABLE: Table = Table { open, encode, rate, close };

/// From now on the calls may use the chip.
fn offer(how: Open) {
    *OPEN.lock() = Some(how);
    // SAFETY: the table is there for good.
    unsafe { hearth_set_chip(&TABLE) };
}

extern "C" fn open(w: i32, h: i32, fps: u32, bitrate: u32, to: *mut c_void, out: extern "C" fn(*mut c_void, *const u8, usize, i64, bool), done: extern "C" fn(*mut c_void)) -> *mut c_void {
    let to = To { to, out, done };
    let Some(how) = *OPEN.lock() else { return std::ptr::null_mut() };
    let shared = Arc::new(Shared { state: Mutex::new(State::Opening(Instant::now())), bitrate: Mutex::new(bitrate) });
    let theirs = shared.clone();
    // Opening takes up to 0.3 s, and WebRTC would wait for it with every other size too.
    let begun = std::thread::Builder::new().name("camera-chip".into()).spawn(move || {
        let size = (w as u32, h as u32);
        let opened = how(size, fps, bitrate, Box::new(move |data, time, key| to.send(data, time, key)));
        let bitrate = *theirs.bitrate.lock();
        let mut state = theirs.state.lock();
        match (opened, &*state) {
            (Ok(mut encoder), State::Opening(_)) => {
                encoder.rate(bitrate);
                *state = State::Open(encoder);
            }
            (Ok(encoder), _) => {
                drop(state);
                drop(encoder);
            }
            (Err(why), _) => {
                log::warn!("video: the graphics chip can't do {w}x{h} ({why})");
                *state = State::Failed;
            }
        }
    });
    match begun {
        Ok(_) => Box::into_raw(Box::new(Slot {
            shared,
            size: (w as usize, h as usize),
            #[cfg(feature = "test-camera")]
            lasts: std::cell::Cell::new(std::env::var("HEARTH_TEST_CHIP_FAILS").ok().and_then(|n| n.parse().ok())),
        })) as *mut c_void,
        Err(_) => std::ptr::null_mut(),
    }
}

/// SAFETY: `slot` comes from `open`, and each plane has all the lines of a picture of that size.
unsafe extern "C" fn encode(slot: *mut c_void, y: *const u8, sy: i32, u: *const u8, su: i32, v: *const u8, sv: i32, time: i64, key: bool) -> i32 {
    let slot = &*(slot as *const Slot);
    #[cfg(feature = "test-camera")]
    if let Some(left) = slot.lasts.get() {
        slot.lasts.set(Some(left.saturating_sub(1)));
        if left == 0 {
            log::warn!("video: the chip fails on purpose at {}x{}, the processor goes on", slot.size.0, slot.size.1);
            return 2;
        }
    }
    let Slot { shared, size: (w, h), .. } = slot;
    let plane = |at: *const u8, line: i32, (w, h): (usize, usize)| (std::slice::from_raw_parts(at, line as usize * (h - 1) + w), line as usize);
    let half = (w.div_ceil(2), h.div_ceil(2));
    let picture = Planes { y: plane(y, sy, (*w, *h)), u: plane(u, su, half), v: plane(v, sv, half) };
    let took = match &mut *shared.state.lock() {
        State::Opening(since) if since.elapsed() < OPENS_IN => Took::Busy,
        // a panic must not leave through WebRTC
        State::Open(encoder) => std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| encoder.encode(&picture, time, key))).unwrap_or(Took::Broken),
        _ => Took::Broken,
    };
    match took {
        Took::Yes => 0,
        Took::Busy => 1,
        Took::Broken => {
            log::warn!("video: the graphics chip gave up at {w}x{h}, the processor goes on");
            2
        }
    }
}

/// SAFETY: `slot` comes from `open`.
unsafe extern "C" fn rate(slot: *mut c_void, bitrate: u32) {
    let slot = &*(slot as *const Slot);
    *slot.shared.bitrate.lock() = bitrate;
    if let State::Open(encoder) = &mut *slot.shared.state.lock() {
        encoder.rate(bitrate);
    }
}

/// SAFETY: `slot` comes from `open` and is not used again.
unsafe extern "C" fn close(slot: *mut c_void) {
    let slot = Box::from_raw(slot as *mut Slot);
    log::info!("video: the chip is let go at {}x{}", slot.size.0, slot.size.1);
    let state = std::mem::replace(&mut *slot.shared.state.lock(), State::Closed);
    if let State::Open(encoder) = state {
        // a driver may take its time, and the call doesn't wait
        let _ = std::thread::Builder::new().name("camera-chip-end".into()).spawn(move || drop(encoder));
    }
}

/// Whether the camera goes through the graphics chip. The first question takes a moment, so not on a thread others wait for.
pub fn available() -> bool {
    #[cfg(feature = "test-camera")]
    if tried() {
        return true;
    }
    if std::env::var_os("HEARTH_CAMERA_CPU").is_some() {
        return false;
    }
    #[cfg(windows)]
    if crate::gpushare::available() {
        offer(win::open);
        return true;
    }
    #[cfg(target_os = "linux")]
    return linux::available();
    #[cfg(not(target_os = "linux"))]
    false
}

/// The same for a shared screen that WebRTC gets as ordinary pictures. Windows has its own way for those (gpushare.rs).
#[cfg(not(windows))]
pub fn available_for_screens() -> bool {
    if std::env::var_os("HEARTH_SHARE_CPU").is_some() {
        return false;
    }
    #[cfg(feature = "test-camera")]
    if tried() {
        return true;
    }
    #[cfg(target_os = "linux")]
    return linux::available();
    #[cfg(not(target_os = "linux"))]
    false
}

/// HEARTH_TEST_CHIP: a made-up chip. HEARTH_TEST_VULKAN=1: Vulkan without asking first, also on Windows.
#[cfg(feature = "test-camera")]
fn tried() -> bool {
    if test::wanted() {
        offer(test::open);
        return true;
    }
    if std::env::var_os("HEARTH_TEST_VULKAN").is_some() {
        offer(crate::vulkan::open);
        return true;
    }
    false
}

/// The check in patches/webrtc-sys/src/chip_check.cpp.
#[cfg(any(target_os = "linux", feature = "test-camera"))]
mod check {
    extern "C" {
        fn hearth_check_chip(which: i32) -> i32;
    }

    #[derive(Clone, Copy)]
    #[repr(i32)]
    pub enum Which {
        #[cfg(target_os = "linux")]
        VaApi = 0,
        #[cfg(test)]
        Processor = 1,
        /// What was given to `offer`.
        Offered = 2,
    }

    /// 0 when each picture came out as it went in.
    pub fn run(which: Which) -> i32 {
        // SAFETY: takes and keeps nothing.
        unsafe { hearth_check_chip(which as i32) }
    }
}

/// Tries Vulkan as Linux does before a call uses it, `times` over, to find what stays behind. Prints how it went.
#[cfg(feature = "test-camera")]
pub fn try_vulkan(times: u32) -> bool {
    offer(crate::vulkan::open);
    (0..times).all(|n| {
        let begun = Instant::now();
        let result = check::run(check::Which::Offered);
        println!("{n}: {result} after {} ms", begun.elapsed().as_millis());
        result == 0
    })
}

/// Linux: LiveKit brings an encoder that reaches Intel and AMD chips through VA-API. Vulkan does it on NVIDIA.
#[cfg(target_os = "linux")]
pub mod linux {
    use super::check::{self, Which};
    use super::*;
    use livekit::options::VideoEncoderBackend;
    use std::process::{Command, Stdio};
    use std::sync::OnceLock;

    /// The app, started with this and a way to the chip, only tries that and says how it went.
    pub const TRY: &str = "--try-graphics-chip";
    /// Its answer when there is no such chip.
    const NONE: i32 = 10;
    const VAAPI: &str = "va-api";
    const VULKAN: &str = "vulkan";

    /// First thing in `main`. With that argument it doesn't come back.
    pub fn answer() {
        let mut args = std::env::args().skip(1);
        if args.next().as_deref() != Some(TRY) {
            return;
        }
        let which = if args.next().as_deref() == Some(VULKAN) {
            let Ok(chip) = crate::vulkan::hold() else { std::process::exit(NONE) };
            std::mem::forget(chip);
            offer(crate::vulkan::open);
            Which::Offered
        } else {
            Which::VaApi
        };
        std::process::exit(check::run(which));
    }

    /// Asked in a process of its own: a driver may take the program down or never answer.
    pub(super) fn available() -> bool {
        static CAN: OnceLock<bool> = OnceLock::new();
        *CAN.get_or_init(|| {
            let begun = Instant::now();
            let vaapi = if VideoEncoderBackend::list_available().into_iter().any(|b| b == VideoEncoderBackend::Vaapi) { ask(VAAPI) } else { Err("there is none".into()) };
            let (way, result) = match vaapi {
                Ok(()) => (VAAPI, Ok(())),
                Err(first) => {
                    let vulkan = ask(VULKAN);
                    if vulkan.is_ok() {
                        // WebRTC takes what is offered before its own VA-API
                        offer(crate::vulkan::open);
                    }
                    (VULKAN, vulkan.map_err(|second| format!("{VAAPI}: {first}, {VULKAN}: {second}")))
                }
            };
            let took = begun.elapsed().as_millis();
            match &result {
                Ok(()) => log::info!("video: the graphics chip compresses it through {way} ({took} ms to find out)"),
                Err(why) => log::info!("video: the processor compresses it ({why}, {took} ms to find out)"),
            }
            result.is_ok()
        })
    }

    fn ask(way: &str) -> Result<(), String> {
        let app = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut child = Command::new(app).args([TRY, way]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
        let until = Instant::now() + Duration::from_secs(6);
        loop {
            match child.try_wait() {
                Ok(Some(end)) if end.success() => return Ok(()),
                Ok(Some(end)) if end.code() == Some(NONE) => return Err("there is none".into()),
                Ok(Some(end)) => return Err(format!("it can't be trusted ({end})")),
                Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(10)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("no answer".into());
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// The check itself, with the processor in place of the chip.
        #[test]
        fn good_pictures_pass() {
            assert_eq!(check::run(Which::Processor), 0);
        }
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use crate::gpu::{Chip, Encoder};
    use crate::gpucheck::{self, AtWork};
    use crate::h264;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Weak;
    use windows::Win32::Graphics::Direct3D11::*;

    /// Pictures on their way to the chip at once.
    const WAY: usize = 3;

    struct Camera {
        encoder: Encoder,
        chip: Arc<Chip>,
        way: Vec<ID3D11Texture2D>,
        next: usize,
        /// A driver that takes the app down does so early.
        start: Option<(AtWork, u32)>,
    }
    // SAFETY: the textures belong to a device that takes calls from several threads.
    unsafe impl Send for Camera {}

    fn chip() -> windows::core::Result<Arc<Chip>> {
        static CHIP: Mutex<Weak<Chip>> = Mutex::new(Weak::new());
        let mut kept = CHIP.lock();
        if let Some(chip) = kept.upgrade() {
            return Ok(chip);
        }
        let chip = Arc::new(Chip::new()?);
        *kept = Arc::downgrade(&chip);
        Ok(chip)
    }

    pub fn open(size: (u32, u32), fps: u32, bitrate: u32, mut out: Out) -> Result<Box<dyn Encode>, String> {
        static FIRST: AtomicBool = AtomicBool::new(true);
        let start = FIRST.swap(false, Ordering::SeqCst).then(|| (AtWork::begin(gpucheck::CAMERA), 0));
        let made = || -> windows::core::Result<Camera> {
            let chip = chip()?;
            let way = (0..WAY).map(|_| chip.upload(size)).collect::<windows::core::Result<Vec<_>>>()?;
            let encoder = Encoder::open(&chip, size, fps, bitrate, move |data, time, key| out(&h264::tidy(data), time, key))?;
            log::info!("video: {} compresses {}x{}", encoder.name, size.0, size.1);
            Ok(Camera { encoder, chip, way, next: 0, start })
        };
        made().map(|c| Box::new(c) as Box<dyn Encode>).map_err(|e| e.to_string())
    }

    impl Camera {
        fn fill(&self, to: &ID3D11Texture2D, picture: &Planes) -> windows::core::Result<()> {
            let (w, h) = (self.encoder.size.0 as usize, self.encoder.size.1 as usize);
            let mut there = D3D11_MAPPED_SUBRESOURCE::default();
            // SAFETY: the texture is made for writing, has this size, and the two colours follow the brightness.
            unsafe {
                self.chip.context.Map(to, 0, D3D11_MAP_WRITE, 0, Some(&mut there))?;
                let (at, line) = (there.pData as *mut u8, there.RowPitch as usize);
                for y in 0..h {
                    std::slice::from_raw_parts_mut(at.add(y * line), w).copy_from_slice(&picture.y.0[y * picture.y.1..][..w]);
                }
                for y in 0..h / 2 {
                    let both = std::slice::from_raw_parts_mut(at.add((h + y) * line), w);
                    let (u, v) = (&picture.u.0[y * picture.u.1..][..w / 2], &picture.v.0[y * picture.v.1..][..w / 2]);
                    for ((to, u), v) in both.chunks_exact_mut(2).zip(u).zip(v) {
                        to[0] = *u;
                        to[1] = *v;
                    }
                }
                self.chip.context.Unmap(to, 0);
            }
            Ok(())
        }
    }

    impl Encode for Camera {
        fn encode(&mut self, picture: &Planes, time: i64, key: bool) -> Took {
            if self.encoder.is_broken() || self.encoder.is_stuck() {
                return Took::Broken;
            }
            if !self.encoder.ready() {
                return Took::Busy;
            }
            let from = self.way[self.next].clone();
            self.next = (self.next + 1) % WAY;
            let gone = self.fill(&from, picture).and_then(|_| {
                let chip = self.chip.clone();
                self.encoder.encode(time, key, |to| {
                    // SAFETY: two textures of one device, size and format.
                    unsafe { chip.context.CopyResource(to, &from) };
                    Ok(())
                })
            });
            if let Some((_, pictures)) = &mut self.start {
                *pictures += 1;
                if *pictures > 300 {
                    self.start = None;
                }
            }
            match gone {
                Ok(()) => Took::Yes,
                Err(e) => {
                    log::warn!("video: the graphics chip takes no more pictures ({e})");
                    Took::Broken
                }
            }
        }

        fn rate(&mut self, bitrate: u32) {
            self.encoder.set_bitrate(bitrate);
        }
    }
}

/// OpenH264 in place of a chip, for testing where there is none: HEARTH_TEST_CHIP=<Cisco's libopenh264.so, 2.6.0 like the one
/// in WebRTC; with another one the two get mixed up>.
#[cfg(feature = "test-camera")]
mod test {
    use super::*;
    use openh264::encoder::{BitRate, Encoder, EncoderConfig, FrameRate, FrameType};
    use openh264::formats::YUVSlices;
    use openh264::OpenH264API;

    pub fn wanted() -> bool {
        std::env::var_os("HEARTH_TEST_CHIP").is_some()
    }

    struct Fake {
        size: (u32, u32),
        encoder: Encoder,
        /// Not told to the encoder yet: it only listens once it has had a picture.
        bitrate: Option<u32>,
        out: Out,
    }

    pub fn open(size: (u32, u32), fps: u32, bitrate: u32, out: Out) -> Result<Box<dyn Encode>, String> {
        std::thread::sleep(Duration::from_millis(300));
        // SAFETY: the library is of the version the crate is made for.
        let api = unsafe { OpenH264API::from_blob_path_unchecked(std::env::var_os("HEARTH_TEST_CHIP").unwrap()) }.map_err(|e| e.to_string())?;
        let how = EncoderConfig::new().bitrate(BitRate::from_bps(bitrate)).max_frame_rate(FrameRate::from_hz(fps as f32));
        let encoder = Encoder::with_api_config(api, how).map_err(|e| e.to_string())?;
        log::info!("video: the test chip compresses {}x{}", size.0, size.1);
        Ok(Box::new(Fake { size, encoder, bitrate: None, out }))
    }

    impl Encode for Fake {
        fn encode(&mut self, p: &Planes, time: i64, key: bool) -> Took {
            if key {
                self.encoder.force_intra_frame();
            }
            let (w, h) = (self.size.0 as usize, self.size.1 as usize);
            let picture = YUVSlices::new((p.y.0, p.u.0, p.v.0), (w, h), (p.y.1, p.u.1, p.v.1));
            match self.encoder.encode(&picture) {
                Ok(made) => {
                    let key = matches!(made.frame_type(), FrameType::IDR | FrameType::I);
                    let data = made.to_vec();
                    if let Some(bitrate) = self.bitrate.take() {
                        // SBitrateInfo for all layers (4), ENCODER_OPTION_BITRATE is 5
                        let mut info = [4i32, bitrate as i32];
                        // SAFETY: the library takes a copy.
                        let said = unsafe { self.encoder.raw_api().set_option(5, info.as_mut_ptr() as *mut c_void) };
                        if said != 0 {
                            log::warn!("video: the test chip doesn't take {bitrate} bit/s ({said})");
                        }
                    }
                    if !data.is_empty() {
                        (self.out)(&data, time, key);
                    }
                    Took::Yes
                }
                Err(_) => Took::Broken,
            }
        }

        fn rate(&mut self, bitrate: u32) {
            self.bitrate = Some(bitrate);
        }
    }
}
