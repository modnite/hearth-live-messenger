//! The Linux sound server, spoken to directly through libpulse (PipeWire serves the same protocol).
//!
//! Why not ALSA here: ALSA only shows plugin names ("pulse", "sysdefault:CARD=PCH"), so nobody
//! could pick their headset, and without the pipewire-alsa or pulseaudio-alsa package its
//! "default" is silent, busy or missing. The sound server knows every real microphone and
//! speaker by its proper name, converts rates itself, follows the system's default device and
//! moves a stream along when a headset is unplugged.
//!
//! libpulse is loaded at run time, so Hearth still starts on a system without it (ALSA through
//! cpal is the fallback then). Everything is 48 kHz mono floats, Hearth's own working format.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr::{null, null_mut};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use crate::audio::RATE;

// ---------------------------------------------------------------------------- libpulse's C interface

#[repr(C)]
#[derive(Clone, Copy)]
struct SampleSpec {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
struct ChannelMap {
    channels: u8,
    map: [c_int; 32],
}

#[repr(C)]
struct CVolume {
    channels: u8,
    values: [u32; 32],
}

#[repr(C)]
struct BufferAttr {
    maxlength: u32,
    tlength: u32,
    prebuf: u32,
    minreq: u32,
    fragsize: u32,
}

#[repr(C)]
struct PortInfo {
    name: *const c_char,
    description: *const c_char,
    priority: u32,
    available: c_int,
}

/// `pa_sink_info` and `pa_source_info`: the two have the same layout. `peer` is the sink a
/// monitor source listens to (for a sink: its monitor source).
#[repr(C)]
struct DeviceInfo {
    name: *const c_char,
    index: u32,
    description: *const c_char,
    sample_spec: SampleSpec,
    channel_map: ChannelMap,
    owner_module: u32,
    volume: CVolume,
    mute: c_int,
    peer: u32,
    peer_name: *const c_char,
    latency: u64,
    driver: *const c_char,
    flags: c_int,
    proplist: *mut c_void,
    configured_latency: u64,
    base_volume: u32,
    state: c_int,
    n_volume_steps: u32,
    card: u32,
    n_ports: u32,
    ports: *const *const PortInfo,
    active_port: *const PortInfo,
}

const SAMPLE_FLOAT32: c_int = if cfg!(target_endian = "little") { 5 } else { 6 };
const INVALID_INDEX: u32 = u32::MAX;
const PORT_AVAILABLE_NO: c_int = 1;
const CONTEXT_READY: c_int = 4;
const STREAM_READY: c_int = 2;
const OPERATION_RUNNING: c_int = 0;
const STREAM_ADJUST_LATENCY: c_int = 0x2000;
const SUBSCRIBE_SINKS_AND_SOURCES: c_int = 0x0001 | 0x0002;
const EVENT_TYPE_MASK: c_int = 0x0030;
const EVENT_CHANGE: c_int = 0x0010;

type Ptr = *mut c_void;
type NotifyCb = extern "C" fn(Ptr, Ptr);
type RequestCb = extern "C" fn(Ptr, usize, Ptr);
type SubscribeCb = extern "C" fn(Ptr, c_int, u32, Ptr);
type DeviceCb = extern "C" fn(Ptr, *const DeviceInfo, c_int, Ptr);

macro_rules! library {
    ($($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Lib {
            $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
            _lib: libloading::Library,
        }
        impl Lib {
            fn load() -> Result<Lib, libloading::Error> {
                // SAFETY: the types are those of libpulse's stable C interface (libpulse.so.0).
                unsafe {
                    let lib = libloading::Library::new("libpulse.so.0")?;
                    Ok(Lib { $($name: *lib.get(concat!(stringify!($name), "\0").as_bytes())?,)* _lib: lib })
                }
            }
        }
    };
}

library! {
    pa_threaded_mainloop_new: fn() -> Ptr;
    pa_threaded_mainloop_free: fn(Ptr);
    pa_threaded_mainloop_start: fn(Ptr) -> c_int;
    pa_threaded_mainloop_stop: fn(Ptr);
    pa_threaded_mainloop_lock: fn(Ptr);
    pa_threaded_mainloop_unlock: fn(Ptr);
    pa_threaded_mainloop_get_api: fn(Ptr) -> Ptr;
    pa_proplist_new: fn() -> Ptr;
    pa_proplist_free: fn(Ptr);
    pa_proplist_sets: fn(Ptr, *const c_char, *const c_char) -> c_int;
    pa_proplist_gets: fn(Ptr, *const c_char) -> *const c_char;
    pa_context_new_with_proplist: fn(Ptr, *const c_char, Ptr) -> Ptr;
    pa_context_connect: fn(Ptr, *const c_char, c_int, *const c_void) -> c_int;
    pa_context_disconnect: fn(Ptr);
    pa_context_unref: fn(Ptr);
    pa_context_get_state: fn(Ptr) -> c_int;
    pa_context_errno: fn(Ptr) -> c_int;
    pa_context_set_state_callback: fn(Ptr, Option<NotifyCb>, Ptr);
    pa_context_set_subscribe_callback: fn(Ptr, Option<SubscribeCb>, Ptr);
    pa_context_subscribe: fn(Ptr, c_int, *const c_void, Ptr) -> Ptr;
    pa_context_get_sink_info_list: fn(Ptr, DeviceCb, Ptr) -> Ptr;
    pa_context_get_source_info_list: fn(Ptr, DeviceCb, Ptr) -> Ptr;
    pa_operation_get_state: fn(Ptr) -> c_int;
    pa_operation_cancel: fn(Ptr);
    pa_operation_unref: fn(Ptr);
    pa_strerror: fn(c_int) -> *const c_char;
    pa_stream_new_with_proplist: fn(Ptr, *const c_char, *const SampleSpec, *const c_void, Ptr) -> Ptr;
    pa_stream_connect_playback: fn(Ptr, *const c_char, *const BufferAttr, c_int, *const c_void, Ptr) -> c_int;
    pa_stream_connect_record: fn(Ptr, *const c_char, *const BufferAttr, c_int) -> c_int;
    pa_stream_disconnect: fn(Ptr) -> c_int;
    pa_stream_unref: fn(Ptr);
    pa_stream_get_state: fn(Ptr) -> c_int;
    pa_stream_get_device_name: fn(Ptr) -> *const c_char;
    pa_stream_set_state_callback: fn(Ptr, Option<NotifyCb>, Ptr);
    pa_stream_set_write_callback: fn(Ptr, Option<RequestCb>, Ptr);
    pa_stream_set_read_callback: fn(Ptr, Option<RequestCb>, Ptr);
    pa_stream_begin_write: fn(Ptr, *mut Ptr, *mut usize) -> c_int;
    pa_stream_write: fn(Ptr, *const c_void, usize, *const c_void, i64, c_int) -> c_int;
    pa_stream_peek: fn(Ptr, *mut *const c_void, *mut usize) -> c_int;
    pa_stream_drop: fn(Ptr) -> c_int;
    pa_stream_readable_size: fn(Ptr) -> usize;
}

fn lib() -> Option<&'static Lib> {
    static LIB: OnceLock<Option<Lib>> = OnceLock::new();
    LIB.get_or_init(|| Lib::load().map_err(|e| log::warn!("sound server: libpulse could not be loaded: {e}")).ok()).as_ref()
}

fn text(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: libpulse hands out NUL-terminated strings.
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

// ---------------------------------------------------------------------------- the connection

/// One real microphone or speaker. The id is the server's own name: it stays the same across restarts and re-plugging.
pub use crate::route::Device;

type Changed = Box<dyn Fn() + Send + Sync>;

/// A connection to the sound server, on libpulse's own thread.
pub struct Pulse {
    lib: &'static Lib,
    mainloop: Ptr,
    context: Ptr,
    /// Boxed twice so C gets a thin pointer; only freed after the thread has stopped.
    changed: *mut Changed,
}

// SAFETY: every use of the context and its streams happens under the main loop's lock.
unsafe impl Send for Pulse {}
unsafe impl Sync for Pulse {}

struct Locked<'a>(&'a Pulse);

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        unsafe { (self.0.lib.pa_threaded_mainloop_unlock)(self.0.mainloop) }
    }
}

extern "C" fn context_state(ctx: Ptr, data: Ptr) {
    // Failed (5) or terminated (6): the server went away.
    let Some(lib) = lib() else { return };
    if unsafe { (lib.pa_context_get_state)(ctx) } > CONTEXT_READY {
        unsafe { (*(data as *const Changed))() }
    }
}

extern "C" fn context_event(_: Ptr, event: c_int, _: u32, data: Ptr) {
    // Devices coming and going; plain changes (every volume step) are of no interest.
    if event & EVENT_TYPE_MASK != EVENT_CHANGE {
        unsafe { (*(data as *const Changed))() }
    }
}

extern "C" fn device_found(_: Ptr, info: *const DeviceInfo, eol: c_int, data: Ptr) {
    if eol != 0 || info.is_null() {
        return;
    }
    let (out, sources) = unsafe { &mut *(data as *mut (Vec<Device>, bool)) };
    let info = unsafe { &*info };
    // A "monitor" records what a speaker plays; "auto_null" stands in when there is no sound card.
    let id = text(info.name);
    if (*sources && info.peer != INVALID_INDEX) || id == "auto_null" {
        return;
    }
    let ports = if info.ports.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(info.ports, info.n_ports as usize) } };
    let plugged = ports.is_empty() || ports.iter().any(|p| unsafe { (**p).available } != PORT_AVAILABLE_NO);
    let name = Some(text(info.description)).filter(|d| !d.is_empty()).unwrap_or_else(|| id.clone());
    let prop = |key: &CStr| match lib() {
        Some(lib) if !info.proplist.is_null() => text(unsafe { (lib.pa_proplist_gets)(info.proplist, key.as_ptr()) }),
        _ => String::new(),
    };
    // A headset's microphone and speakers have the same address here (Bluetooth) or serial or path (USB); its names change with its mode.
    let family = [c"device.string", c"api.bluez5.address", c"device.serial", c"device.bus_path"].iter().map(|k| prop(k));
    let bluetooth = prop(c"device.bus") == "bluetooth" || prop(c"device.api").starts_with("bluez");
    let family = match bluetooth {
        true => family.take(2).find(|v| !v.is_empty()),
        false => family.skip(2).find(|v| !v.is_empty()),
    };
    let headset = bluetooth || matches!(prop(c"device.form_factor").as_str(), "headset" | "headphone" | "hands-free");
    out.push(Device { family: family.unwrap_or_else(|| id.clone()), id, name, plugged, headset, hands_free: false });
}

impl Pulse {
    /// Connects to the sound server; None when there is none (or no libpulse). `changed` runs, on
    /// the connection's thread, whenever a device came or went and when the server went away.
    pub fn connect(changed: impl Fn() + Send + Sync + 'static) -> Option<Arc<Pulse>> {
        let lib = lib()?;
        unsafe {
            let mainloop = (lib.pa_threaded_mainloop_new)();
            if mainloop.is_null() {
                return None;
            }
            let props = (lib.pa_proplist_new)();
            for (k, v) in [(c"application.id", c"hearth-live-messenger"), (c"application.icon_name", c"hearth-live-messenger")] {
                (lib.pa_proplist_sets)(props, k.as_ptr(), v.as_ptr());
            }
            let api = (lib.pa_threaded_mainloop_get_api)(mainloop);
            let context = (lib.pa_context_new_with_proplist)(api, c"Hearth Live Messenger".as_ptr(), props);
            (lib.pa_proplist_free)(props);
            if context.is_null() {
                (lib.pa_threaded_mainloop_free)(mainloop);
                return None;
            }
            // From here on Drop cleans up.
            let me = Pulse { lib, mainloop, context, changed: Box::into_raw(Box::new(Box::new(changed) as Changed)) };
            if (lib.pa_context_connect)(context, null(), 0, null()) < 0 || (lib.pa_threaded_mainloop_start)(mainloop) < 0 {
                return None;
            }
            let state = me.wait(Duration::from_secs(3), || match (lib.pa_context_get_state)(context) {
                s if s >= CONTEXT_READY => Some(s),
                _ => None,
            });
            if state != Some(CONTEXT_READY) {
                log::info!("sound server: none answered");
                return None;
            }
            {
                let _l = me.lock();
                (lib.pa_context_set_state_callback)(context, Some(context_state), me.changed as Ptr);
                (lib.pa_context_set_subscribe_callback)(context, Some(context_event), me.changed as Ptr);
                let op = (lib.pa_context_subscribe)(context, SUBSCRIBE_SINKS_AND_SOURCES, null(), null_mut());
                if !op.is_null() {
                    (lib.pa_operation_unref)(op);
                }
            }
            Some(Arc::new(me))
        }
    }

    fn lock(&self) -> Locked<'_> {
        unsafe { (self.lib.pa_threaded_mainloop_lock)(self.mainloop) }
        Locked(self)
    }

    /// Asks `ready` (under the lock) until it answers or the time is up, so a hung sound server
    /// can never hang Hearth.
    fn wait<T>(&self, limit: Duration, mut ready: impl FnMut() -> Option<T>) -> Option<T> {
        let started = Instant::now();
        loop {
            {
                let _l = self.lock();
                if let Some(v) = ready() {
                    return Some(v);
                }
            }
            if started.elapsed() > limit {
                return None;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    pub fn alive(&self) -> bool {
        let _l = self.lock();
        unsafe { (self.lib.pa_context_get_state)(self.context) == CONTEXT_READY }
    }

    fn error(&self) -> String {
        unsafe { text((self.lib.pa_strerror)((self.lib.pa_context_errno)(self.context))) }
    }

    fn devices(&self, sources: bool) -> Vec<Device> {
        let mut found: Box<(Vec<Device>, bool)> = Box::new((Vec::new(), sources));
        let data = &mut *found as *mut _ as Ptr;
        let op = {
            let _l = self.lock();
            unsafe {
                if sources {
                    (self.lib.pa_context_get_source_info_list)(self.context, device_found, data)
                } else {
                    (self.lib.pa_context_get_sink_info_list)(self.context, device_found, data)
                }
            }
        };
        if op.is_null() {
            return Vec::new();
        }
        let done = self.wait(Duration::from_secs(2), || (unsafe { (self.lib.pa_operation_get_state)(op) } != OPERATION_RUNNING).then_some(()));
        {
            let _l = self.lock();
            unsafe {
                if done.is_none() {
                    (self.lib.pa_operation_cancel)(op);
                }
                (self.lib.pa_operation_unref)(op);
            }
        }
        std::mem::take(&mut found.0)
    }

    /// Every real microphone (no "monitors" of speakers).
    pub fn microphones(&self) -> Vec<Device> {
        self.devices(true)
    }

    /// Every real speaker or headset.
    pub fn speakers(&self) -> Vec<Device> {
        self.devices(false)
    }

    /// Plays what `fill` writes (48 kHz mono; it must fill the whole slice) on `device`, or on
    /// the system's default, which it then follows. `latency_ms` is how much is kept queued.
    pub fn play(self: &Arc<Self>, device: Option<&str>, title: &str, role: &str, latency_ms: u32, fill: impl FnMut(&mut [f32]) + Send + 'static) -> Result<Stream, String> {
        self.open(device, title, role, Io::Play(Box::new(fill)), latency_ms)
    }

    /// Records `device` (or the system's default) and hands over 48 kHz mono in small pieces, each with how many
    /// samples were waiting, itself included: the first of them is that old.
    pub fn record(self: &Arc<Self>, device: Option<&str>, title: &str, role: &str, got: impl FnMut(&[f32], usize) + Send + 'static) -> Result<Stream, String> {
        self.open(device, title, role, Io::Record(Box::new(got)), 10)
    }

    fn open(self: &Arc<Self>, device: Option<&str>, title: &str, role: &str, io: Io, latency_ms: u32) -> Result<Stream, String> {
        let lib = self.lib;
        let c = |s: &str| CString::new(s).unwrap_or_default();
        let (title, role, device) = (c(title), c(role), device.map(c));
        let device = device.as_ref().map_or(null(), |d| d.as_ptr());
        let spec = SampleSpec { format: SAMPLE_FLOAT32, rate: RATE, channels: 1 };
        let ms = RATE / 1000 * std::mem::size_of::<f32>() as u32;
        let attr = BufferAttr { maxlength: u32::MAX, tlength: ms * latency_ms, prebuf: u32::MAX, minreq: ms * 10, fragsize: ms * latency_ms };
        let play = matches!(io, Io::Play(_));
        let stream = unsafe {
            let _l = self.lock();
            let props = (lib.pa_proplist_new)();
            (lib.pa_proplist_sets)(props, c"media.role".as_ptr(), role.as_ptr());
            let raw = (lib.pa_stream_new_with_proplist)(self.context, title.as_ptr(), &spec, null(), props);
            (lib.pa_proplist_free)(props);
            if raw.is_null() {
                return Err(self.error());
            }
            let stream = Stream { pulse: self.clone(), raw, io: Box::into_raw(Box::new(io)) };
            (lib.pa_stream_set_state_callback)(raw, Some(stream_state), self.changed as Ptr);
            let r = if play {
                (lib.pa_stream_set_write_callback)(raw, Some(stream_write), stream.io as Ptr);
                (lib.pa_stream_connect_playback)(raw, device, &attr, STREAM_ADJUST_LATENCY, null(), null_mut())
            } else {
                (lib.pa_stream_set_read_callback)(raw, Some(stream_read), stream.io as Ptr);
                (lib.pa_stream_connect_record)(raw, device, &attr, STREAM_ADJUST_LATENCY)
            };
            if r < 0 {
                let e = self.error();
                drop(_l);
                return Err(e); // dropping the stream takes the lock again
            }
            stream
        };
        let state = self.wait(Duration::from_secs(5), || match unsafe { (lib.pa_stream_get_state)(stream.raw) } {
            s if s >= STREAM_READY => Some(s),
            _ => None,
        });
        match state {
            Some(STREAM_READY) => Ok(stream),
            Some(_) => {
                let _l = self.lock();
                let e = self.error();
                drop(_l);
                Err(e)
            }
            None => Err("the sound server did not answer".into()),
        }
    }
}

impl Drop for Pulse {
    fn drop(&mut self) {
        unsafe {
            (self.lib.pa_threaded_mainloop_lock)(self.mainloop);
            (self.lib.pa_context_set_state_callback)(self.context, None, null_mut());
            (self.lib.pa_context_set_subscribe_callback)(self.context, None, null_mut());
            (self.lib.pa_context_disconnect)(self.context);
            (self.lib.pa_context_unref)(self.context);
            (self.lib.pa_threaded_mainloop_unlock)(self.mainloop);
            (self.lib.pa_threaded_mainloop_stop)(self.mainloop);
            (self.lib.pa_threaded_mainloop_free)(self.mainloop);
            drop(Box::from_raw(self.changed));
        }
    }
}

// ---------------------------------------------------------------------------- streams

enum Io {
    Play(Box<dyn FnMut(&mut [f32]) + Send>),
    Record(Box<dyn FnMut(&[f32], usize) + Send>),
}

/// An open microphone or speaker; dropping it closes it.
pub struct Stream {
    pulse: Arc<Pulse>,
    raw: Ptr,
    io: *mut Io,
}

// SAFETY: as for Pulse; the callbacks inside are Send.
unsafe impl Send for Stream {}

extern "C" fn stream_state(raw: Ptr, data: Ptr) {
    let Some(lib) = lib() else { return };
    if unsafe { (lib.pa_stream_get_state)(raw) } > STREAM_READY {
        unsafe { (*(data as *const Changed))() }
    }
}

extern "C" fn stream_write(raw: Ptr, mut wanted: usize, data: Ptr) {
    let Some(lib) = lib() else { return };
    let Io::Play(fill) = (unsafe { &mut *(data as *mut Io) }) else { return };
    let size = std::mem::size_of::<f32>();
    while wanted >= size {
        let (mut buf, mut n) = (null_mut(), wanted);
        unsafe {
            if (lib.pa_stream_begin_write)(raw, &mut buf, &mut n) < 0 || buf.is_null() || n < size {
                return;
            }
            let n = n.min(wanted) / size * size;
            fill(std::slice::from_raw_parts_mut(buf as *mut f32, n / size));
            if (lib.pa_stream_write)(raw, buf, n, null(), 0, 0) < 0 {
                return;
            }
            wanted -= n;
        }
    }
}

extern "C" fn stream_read(raw: Ptr, _: usize, data: Ptr) {
    let Some(lib) = lib() else { return };
    let Io::Record(got) = (unsafe { &mut *(data as *mut Io) }) else { return };
    loop {
        let (mut buf, mut n) = (null(), 0usize);
        unsafe {
            let waiting = (lib.pa_stream_readable_size)(raw);
            if (lib.pa_stream_peek)(raw, &mut buf, &mut n) < 0 || n == 0 {
                return;
            }
            // no buffer but a length: a gap in the recording
            if !buf.is_null() {
                let size = std::mem::size_of::<f32>();
                let waited = if waiting == usize::MAX { n } else { waiting.max(n) };
                got(std::slice::from_raw_parts(buf as *const f32, n / size), waited / size);
            }
            (lib.pa_stream_drop)(raw);
        }
    }
}

impl Stream {
    /// Still running (false once its device vanished with nothing to move to, or the server died).
    pub fn alive(&self) -> bool {
        let _l = self.pulse.lock();
        unsafe { (self.pulse.lib.pa_stream_get_state)(self.raw) == STREAM_READY }
    }

    /// The device it runs on now (the server may have moved it).
    pub fn device(&self) -> String {
        let _l = self.pulse.lock();
        text(unsafe { (self.pulse.lib.pa_stream_get_device_name)(self.raw) })
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let lib = self.pulse.lib;
        let _l = self.pulse.lock();
        unsafe {
            (lib.pa_stream_set_state_callback)(self.raw, None, null_mut());
            (lib.pa_stream_set_write_callback)(self.raw, None, null_mut());
            (lib.pa_stream_set_read_callback)(self.raw, None, null_mut());
            (lib.pa_stream_disconnect)(self.raw);
            (lib.pa_stream_unref)(self.raw);
            drop(Box::from_raw(self.io));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The C layout `pa_sink_info` has on 64-bit Linux (checked against introspect.h).
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn device_info_layout() {
        assert_eq!(std::mem::offset_of!(DeviceInfo, description), 16);
        assert_eq!(std::mem::offset_of!(DeviceInfo, volume), 172);
        assert_eq!(std::mem::offset_of!(DeviceInfo, peer), 308);
        assert_eq!(std::mem::offset_of!(DeviceInfo, n_ports), 376);
        assert_eq!(std::mem::offset_of!(DeviceInfo, active_port), 392);
    }
}
