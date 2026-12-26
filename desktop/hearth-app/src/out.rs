//! Plays one finite sound on the speakers.
//!
//! On Linux it goes straight to the sound server with the PulseAudio client library (PipeWire answers it too), on a
//! stream that is opened for the sound and closed after it. The ALSA road (cpal) keeps one stream open for as long as
//! Hearth runs, and without the distro's ALSA-to-PipeWire plugin it lands on the raw card, where a late buffer makes
//! the card repeat whatever it still holds. ALSA stays as the fallback when there is no sound server.
use rodio::Source;

/// Plays `src`; the returned sink pauses, stops and tells when it ended. None when there are no speakers.
/// Must be called on a thread that stays around for as long as the sound (the fallback stream lives there).
pub fn play<S>(src: S, volume: f32, speed: f32) -> Option<Playing>
where
    S: Source<Item = i16> + Send + 'static,
{
    play_beside(src, volume, speed, None)
}

/// The same, on the speakers `other` already has open: opening them takes long enough to hear.
pub fn play_beside<S>(src: S, volume: f32, speed: f32, other: Option<&Playing>) -> Option<Playing>
where
    S: Source<Item = i16> + Send + 'static,
{
    #[cfg(target_os = "linux")]
    if let Some(pcm) = pulse::Pcm::open() {
        let (sink, queue) = rodio::Sink::new_idle();
        sink.set_volume(volume);
        sink.set_speed(speed);
        sink.append(src);
        let sink = std::sync::Arc::new(sink);
        let weak = std::sync::Arc::downgrade(&sink);
        let _ = std::thread::Builder::new().name("hearth-sound".into()).spawn(move || pulse::pump(pcm, queue, weak));
        return Some(Playing { sink, _stream: None });
    }
    let stream = match other.and_then(|o| o._stream.clone()) {
        Some(s) => s,
        None => std::rc::Rc::new(rodio::OutputStream::try_default().ok()?),
    };
    let sink = rodio::Sink::try_new(&stream.1).ok()?;
    sink.set_volume(volume);
    sink.set_speed(speed);
    sink.append(src);
    Some(Playing { sink: std::sync::Arc::new(sink), _stream: Some(stream) })
}

pub struct Playing {
    sink: std::sync::Arc<rodio::Sink>,
    _stream: Option<std::rc::Rc<(rodio::OutputStream, rodio::OutputStreamHandle)>>,
}

impl std::ops::Deref for Playing {
    type Target = rodio::Sink;
    fn deref(&self) -> &rodio::Sink {
        &self.sink
    }
}

#[cfg(target_os = "linux")]
mod pulse {
    use std::ffi::{c_char, c_int, c_void, CStr};
    use std::sync::{OnceLock, Weak};

    #[repr(C)]
    struct Spec {
        format: c_int,
        rate: u32,
        channels: u8,
    }
    #[repr(C)]
    struct Attr {
        maxlength: u32,
        tlength: u32,
        prebuf: u32,
        minreq: u32,
        fragsize: u32,
    }
    type New = unsafe extern "C" fn(*const c_char, *const c_char, c_int, *const c_char, *const c_char, *const Spec, *const c_void, *const Attr, *mut c_int) -> *mut c_void;
    type Write = unsafe extern "C" fn(*mut c_void, *const c_void, usize, *mut c_int) -> c_int;
    type Act = unsafe extern "C" fn(*mut c_void, *mut c_int) -> c_int;
    type Free = unsafe extern "C" fn(*mut c_void);

    struct Lib {
        new: New,
        write: Write,
        drain: Act,
        flush: Act,
        free: Free,
        _lib: libloading::Library,
    }

    const RATE: u32 = 48_000;
    const PLAYBACK: c_int = 1;
    const S16LE: c_int = 3;
    /// 10 ms of stereo.
    const CHUNK: usize = RATE as usize / 100 * 2;

    fn lib() -> Option<&'static Lib> {
        static LIB: OnceLock<Option<Lib>> = OnceLock::new();
        // SAFETY: the names and signatures are libpulse-simple's public C API (pulse/simple.h), stable since 0.9.
        LIB.get_or_init(|| unsafe {
            let l = libloading::Library::new("libpulse-simple.so.0").map_err(|e| log::warn!("sounds: {e}")).ok()?;
            Some(Lib {
                new: *l.get::<New>(b"pa_simple_new\0").ok()?,
                write: *l.get::<Write>(b"pa_simple_write\0").ok()?,
                drain: *l.get::<Act>(b"pa_simple_drain\0").ok()?,
                flush: *l.get::<Act>(b"pa_simple_flush\0").ok()?,
                free: *l.get::<Free>(b"pa_simple_free\0").ok()?,
                _lib: l,
            })
        })
        .as_ref()
    }

    /// One playback stream on the sound server; closed when dropped.
    pub struct Pcm {
        s: *mut c_void,
        lib: &'static Lib,
    }
    // SAFETY: a pa_simple may be used from any thread, one at a time; Pcm is never shared.
    unsafe impl Send for Pcm {}

    impl Pcm {
        pub fn open() -> Option<Pcm> {
            let lib = lib()?;
            const APP: &CStr = c"Hearth Live Messenger";
            const WHAT: &CStr = c"Sounds";
            let spec = Spec { format: S16LE, rate: RATE, channels: 2 };
            // about 80 ms ahead: enough for a busy laptop, short enough that pause and stop feel immediate
            let attr = Attr { maxlength: u32::MAX, tlength: RATE * 4 * 80 / 1000, prebuf: u32::MAX, minreq: u32::MAX, fragsize: u32::MAX };
            let mut err = 0;
            // SAFETY: every pointer outlives the call; null means "default" for the server, device and channel map.
            let s = unsafe { (lib.new)(std::ptr::null(), APP.as_ptr(), PLAYBACK, std::ptr::null(), WHAT.as_ptr(), &spec, std::ptr::null(), &attr, &mut err) };
            if s.is_null() {
                log::warn!("sounds: no sound server (error {err})");
                return None;
            }
            Some(Pcm { s, lib })
        }

        fn write(&self, b: &[i16]) -> bool {
            let mut err = 0;
            // SAFETY: `b` is valid for its length in bytes; `s` is a live stream.
            unsafe { (self.lib.write)(self.s, b.as_ptr().cast(), std::mem::size_of_val(b), &mut err) >= 0 }
        }
    }

    impl Drop for Pcm {
        fn drop(&mut self) {
            // SAFETY: `s` came from pa_simple_new and is freed once.
            unsafe { (self.lib.free)(self.s) }
        }
    }

    /// Writes what the sink plays until it is over (or its owner let it go), then closes the stream.
    pub fn pump<Q: rodio::Source<Item = f32> + Send>(pcm: Pcm, queue: Q, sink: Weak<rodio::Sink>) {
        let mut samples = rodio::source::UniformSourceIterator::<Q, i16>::new(queue, 2, RATE);
        let mut buf = Vec::with_capacity(CHUNK);
        let mut err = 0;
        loop {
            match sink.upgrade() {
                Some(s) if s.empty() => {
                    // SAFETY: `s` is a live stream.
                    unsafe { (pcm.lib.drain)(pcm.s, &mut err) };
                    return;
                }
                Some(_) => {}
                None => {
                    // SAFETY: as above.
                    unsafe { (pcm.lib.flush)(pcm.s, &mut err) };
                    return;
                }
            }
            buf.clear();
            buf.extend(samples.by_ref().take(CHUNK));
            if buf.is_empty() || !pcm.write(&buf) {
                return;
            }
        }
    }
}
