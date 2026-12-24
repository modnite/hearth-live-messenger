//! Virtual cameras on Windows that only exist in DirectShow (OBS and most others), which Media
//! Foundation doesn't show.
#![allow(non_snake_case)] // DirectShow's own names

use std::cell::Cell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::core::{implement, interface, IUnknown, IUnknown_Vtbl, Interface, Result, BOOL, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::{E_FAIL, S_OK};
use windows::Win32::Media::DirectShow::*;
use windows::Win32::Media::IReferenceClock;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::IPropertyBag;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, IMoniker, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Variant::VARIANT;

use crate::camera::{message, rank, Latest, Raw, MAX_RATE};
use crate::model::MediaDevice;
use crate::pixels::{cost, Layout};

/// Starts the id of a camera found here; its name follows.
pub const ID: &str = "ds:";

/// 100 ns steps in a second.
const SECOND: i64 = 10_000_000;

// Windows still has the sample grabber (qedit.dll), but its headers no longer do.
const SAMPLE_GRABBER: GUID = GUID::from_u128(0xc1f400a0_3f08_11d3_9f0b_006008039e37);
const NULL_RENDERER: GUID = GUID::from_u128(0xc1f400a4_3f08_11d3_9f0b_006008039e37);
const RGB24: GUID = GUID::from_u128(0xe436eb7d_524f_11ce_9f53_0020af0ba770);
const RGB32: GUID = GUID::from_u128(0xe436eb7e_524f_11ce_9f53_0020af0ba770);

#[interface("6B652FFF-11FE-4FCE-92AD-0266B5D7C78F")]
unsafe trait ISampleGrabber: IUnknown {
    fn SetOneShot(&self, once: BOOL) -> HRESULT;
    fn SetMediaType(&self, kind: *const AM_MEDIA_TYPE) -> HRESULT;
    fn GetConnectedMediaType(&self, kind: *mut AM_MEDIA_TYPE) -> HRESULT;
    fn SetBufferSamples(&self, keep: BOOL) -> HRESULT;
    fn GetCurrentBuffer(&self, size: *mut i32, data: *mut i32) -> HRESULT;
    fn GetCurrentSample(&self, sample: *mut *mut c_void) -> HRESULT;
    fn SetCallback(&self, callback: *mut c_void, which: i32) -> HRESULT;
}

#[interface("0579154A-2B53-4994-B0D0-E773148EFF85")]
unsafe trait ISampleGrabberCB: IUnknown {
    fn SampleCB(&self, time: f64, sample: *mut c_void) -> HRESULT;
    fn BufferCB(&self, time: f64, data: *const u8, size: i32) -> HRESULT;
}

/// Hears every picture, on a thread of the camera's.
#[implement(ISampleGrabberCB)]
struct Pictures {
    layout: Layout,
    rate: u32,
    out: Arc<Latest<Raw>>,
    seen: Arc<AtomicU32>,
}

impl ISampleGrabberCB_Impl for Pictures_Impl {
    unsafe fn SampleCB(&self, _: f64, _: *mut c_void) -> HRESULT {
        S_OK
    }

    unsafe fn BufferCB(&self, _: f64, data: *const u8, size: i32) -> HRESULT {
        if !data.is_null() && size > 0 {
            // SAFETY: DirectShow lends these bytes for the length of the call.
            self.out.put(Raw::new(self.layout, unsafe { std::slice::from_raw_parts(data, size as usize) }, self.rate));
            self.seen.fetch_add(1, Ordering::Relaxed);
        }
        S_OK
    }
}

fn text(bag: &IPropertyBag, key: PCWSTR) -> Option<String> {
    let mut value = VARIANT::default();
    // SAFETY: a valid out pointer; the value frees itself.
    unsafe { bag.Read(key, &mut value, None).ok()? };
    windows::core::BSTR::try_from(&value).ok().map(|s| s.to_string())
}

/// Cameras without a device behind them, by name. Physical ones have a path like \\?\usb#... and come through `mf`.
fn virtual_cameras() -> Result<Vec<(String, IMoniker)>> {
    crate::mf::keep_running();
    let mut found = Vec::new();
    // SAFETY: valid out pointers. Only names are read here: no camera's own code is loaded.
    unsafe {
        let devices: ICreateDevEnum = CoCreateInstance(&CLSID_SystemDeviceEnum, None, CLSCTX_INPROC_SERVER)?;
        let mut all = None;
        devices.CreateClassEnumerator(&CLSID_VideoInputDeviceCategory, &mut all, 0)?;
        // none at all
        let Some(all) = all else { return Ok(found) };
        let mut one = [None];
        while all.Next(&mut one, None) == S_OK {
            let Some(moniker) = one[0].take() else { break };
            let Ok(bag) = moniker.BindToStorage::<_, _, IPropertyBag>(None, None) else { continue };
            if text(&bag, windows::core::w!("DevicePath")).is_some_and(|p| p.starts_with(r"\\?\")) {
                continue;
            }
            if let Some(name) = text(&bag, windows::core::w!("FriendlyName")) {
                found.push((name, moniker));
            }
        }
    }
    Ok(found)
}

/// The virtual cameras that are not among `known`.
pub fn list(known: &[MediaDevice]) -> Vec<MediaDevice> {
    let found = virtual_cameras().unwrap_or_else(|e| {
        log::warn!("camera: could not list virtual cameras: {e}");
        Vec::new()
    });
    let mut names: Vec<String> = found.into_iter().map(|(n, _)| n).filter(|n| !known.iter().any(|k| k.name == *n)).collect();
    names.dedup();
    names.into_iter().map(|name| MediaDevice { id: format!("{ID}{name}"), name }).collect()
}

/// A media type DirectShow handed over, freed when dropped.
struct Kind(*mut AM_MEDIA_TYPE);

impl Kind {
    /// The picture description, where it is the usual one.
    fn video(&self) -> Option<&mut VIDEOINFOHEADER> {
        // SAFETY: the block is at least as large as its kind says.
        unsafe {
            let k = self.0.as_ref()?;
            let fits = k.formattype == FORMAT_VideoInfo && k.cbFormat as usize >= size_of::<VIDEOINFOHEADER>();
            if fits { (k.pbFormat as *mut VIDEOINFOHEADER).as_mut() } else { None }
        }
    }

    fn layout(&self) -> Option<Layout> {
        // SAFETY: video() checked the pointer.
        let (v, subtype) = (self.video()?, unsafe { (*self.0).subtype });
        let four = match subtype {
            RGB24 => *b"BGR3",
            RGB32 => *b"BGR4",
            s => crate::mf::four(&s)?,
        };
        let (width, height) = (v.bmiHeader.biWidth.unsigned_abs(), v.bmiHeader.biHeight.unsigned_abs());
        let bottom_up = four.starts_with(b"BGR") && v.bmiHeader.biHeight > 0;
        Some(Layout { four, width, height, stride: crate::mf::row_bytes(&four, width), bottom_up })
    }

    fn rate(&self) -> u32 {
        self.video().map_or(0, |v| rate(v.AvgTimePerFrame))
    }
}

impl Drop for Kind {
    fn drop(&mut self) {
        // SAFETY: both blocks came from CoTaskMemAlloc and are ours.
        unsafe {
            if let Some(k) = self.0.as_ref() {
                free_inside(k);
                CoTaskMemFree(Some(self.0 as *const _));
            }
        }
    }
}

unsafe fn free_inside(k: &AM_MEDIA_TYPE) {
    unsafe {
        if !k.pbFormat.is_null() {
            CoTaskMemFree(Some(k.pbFormat as *const _));
        }
        drop(std::mem::ManuallyDrop::into_inner(std::ptr::read(&k.pUnk)));
    }
}

fn rate(each: i64) -> u32 {
    if each <= 0 { 0 } else { (SECOND as f64 / each as f64).round() as u32 }
}

/// Asks the camera for its best mode; one that can't be asked sends what it likes.
fn choose(pin: &IPin) {
    let Ok(config) = pin.cast::<IAMStreamConfig>() else { return };
    let mut modes = Vec::new();
    // SAFETY: valid out pointers, and a buffer as large as the camera asks for.
    unsafe {
        let (mut n, mut size) = (0, 0);
        if config.GetNumberOfCapabilities(&mut n, &mut size).is_err() {
            return;
        }
        // u64s, so that the block is aligned for what is read from it
        let mut caps = vec![0u64; (size.max(0) as usize).max(size_of::<VIDEO_STREAM_CONFIG_CAPS>()).div_ceil(8)];
        for i in 0..n {
            let mut kind = std::ptr::null_mut();
            if config.GetStreamCaps(i, &mut kind, caps.as_mut_ptr() as *mut u8).is_err() {
                continue;
            }
            let kind = Kind(kind);
            let fastest = (*(caps.as_ptr() as *const VIDEO_STREAM_CONFIG_CAPS)).MinFrameInterval;
            let (Some(layout), Some(v)) = (kind.layout(), kind.video()) else { continue };
            // the top of its range, where it has one
            if fastest > 0 && v.AvgTimePerFrame > SECOND / MAX_RATE as i64 {
                v.AvgTimePerFrame = v.AvgTimePerFrame.min(fastest.max(SECOND / MAX_RATE as i64));
            }
            modes.push((layout, kind));
        }
        modes.sort_by_key(|(l, k)| rank(k.rate(), l.width, l.height, cost(&l.four)));
        for (l, k) in modes.iter().take(6) {
            match config.SetFormat(k.0) {
                Ok(()) => return,
                Err(e) => log::warn!("camera: {}x{} at {} fps was refused: {e}", l.width, l.height, k.rate()),
            }
        }
    }
}

/// Whether the camera knows what it would send. OBS's doesn't until it is started in OBS, and its
/// code crashes, and Hearth with it, when it is connected anyway.
fn has_format(pin: &IPin) -> bool {
    // no way to ask: an ordinary filter then says no by itself when it is connected
    let Ok(config) = pin.cast::<IAMStreamConfig>() else { return true };
    // SAFETY: the type is ours to free, which Kind does.
    unsafe {
        let Ok(kind) = config.GetFormat().map(Kind) else { return false };
        kind.0.as_ref().is_some_and(|k| k.cbFormat > 0 && !k.pbFormat.is_null())
    }
}

struct Graph {
    control: IMediaControl,
    grabber: ISampleGrabber,
    layout: Layout,
    rate: u32,
}

impl Drop for Graph {
    fn drop(&mut self) {
        // SAFETY: plain calls; after Stop no more pictures come.
        unsafe {
            let _ = self.control.Stop();
            let _ = self.grabber.SetCallback(std::ptr::null_mut(), 1);
        }
    }
}

fn build(name: &str) -> Result<Graph> {
    let moniker = virtual_cameras()?.into_iter().find(|(n, _)| n == name).map(|(_, m)| m).ok_or(windows::core::Error::from(MF_E_NOT_FOUND))?;
    // SAFETY: ordinary DirectShow calls on objects that live until the end of the function.
    unsafe {
        let camera: IBaseFilter = moniker.BindToObject(None, None)?;
        let graph: IGraphBuilder = CoCreateInstance(&CLSID_FilterGraph, None, CLSCTX_INPROC_SERVER)?;
        let builder: ICaptureGraphBuilder2 = CoCreateInstance(&CLSID_CaptureGraphBuilder2, None, CLSCTX_INPROC_SERVER)?;
        builder.SetFiltergraph(&graph)?;
        let sink: IBaseFilter = CoCreateInstance(&SAMPLE_GRABBER, None, CLSCTX_INPROC_SERVER)?;
        let end: IBaseFilter = CoCreateInstance(&NULL_RENDERER, None, CLSCTX_INPROC_SERVER)?;
        for (f, n) in [(&camera, windows::core::w!("camera")), (&sink, windows::core::w!("pictures")), (&end, windows::core::w!("end"))] {
            graph.AddFilter(f, n)?;
        }
        let from = builder
            .FindPin(&camera, PINDIR_OUTPUT, Some(&PIN_CATEGORY_CAPTURE), None, true, 0)
            .or_else(|_| builder.FindPin(&camera, PINDIR_OUTPUT, None, None, true, 0))?;
        choose(&from);
        if !has_format(&from) {
            return Err(MF_E_NOT_AVAILABLE.into());
        }

        let grabber: ISampleGrabber = sink.cast()?;
        let into = builder.FindPin(&sink, PINDIR_INPUT, None, None, true, 0)?;
        // As the camera sends it if Hearth can read that, otherwise as Windows can turn it into RGB.
        let mut got = None;
        for subtype in [GUID::zeroed(), RGB32] {
            let want = AM_MEDIA_TYPE { majortype: MEDIATYPE_Video, subtype, ..Default::default() };
            grabber.SetMediaType(&want).ok()?;
            if let Err(e) = graph.Connect(&from, &into) {
                log::warn!("camera: {name}: {e}");
                continue;
            }
            let kind = empty_kind()?;
            grabber.GetConnectedMediaType(kind.0).ok()?;
            if let Some(layout) = kind.layout() {
                got = Some((layout, kind.rate()));
                break;
            }
            let _ = graph.Disconnect(&from);
            let _ = graph.Disconnect(&into);
        }
        let (layout, rate) = got.ok_or(windows::core::Error::from(MF_E_INVALIDMEDIATYPE))?;
        let out = builder.FindPin(&sink, PINDIR_OUTPUT, None, None, true, 0)?;
        graph.Connect(&out, &builder.FindPin(&end, PINDIR_INPUT, None, None, true, 0)?)?;
        // Without a clock nothing holds a picture back until "its time".
        graph.cast::<IMediaFilter>()?.SetSyncSource(None::<&IReferenceClock>)?;
        grabber.SetOneShot(false.into()).ok()?;
        grabber.SetBufferSamples(false.into()).ok()?;
        Ok(Graph { control: graph.cast()?, grabber, layout, rate: if rate == 0 { 30 } else { rate } })
    }
}

/// An empty media type for a call to fill in.
fn empty_kind() -> Result<Kind> {
    // SAFETY: zeroes are an empty media type.
    unsafe {
        let p = windows::Win32::System::Com::CoTaskMemAlloc(size_of::<AM_MEDIA_TYPE>()) as *mut AM_MEDIA_TYPE;
        if p.is_null() {
            return Err(E_FAIL.into());
        }
        p.write_bytes(0, 1);
        Ok(Kind(p))
    }
}

/// Captures until `stop`. `ready` hears once whether the camera started.
pub fn run(name: &str, stop: &AtomicBool, ready: impl FnOnce(std::result::Result<(), String>), out: &Arc<Latest<Raw>>) {
    let started = Instant::now();
    let ready = Cell::new(Some(ready));
    let say = |r| if let Some(f) = ready.take() { f(r) };
    let count = Arc::new(AtomicU32::new(0));
    let begin = || -> Result<Graph> {
        let graph = build(name)?;
        let hears: ISampleGrabberCB = Pictures { layout: graph.layout, rate: graph.rate, out: out.clone(), seen: count.clone() }.into();
        // SAFETY: the grabber keeps its own reference to the callback.
        unsafe {
            graph.grabber.SetCallback(hears.as_raw(), 1).ok()?;
            graph.control.Run()?;
        }
        Ok(graph)
    };
    let graph = match begin() {
        Ok(g) => g,
        Err(e) => {
            log::warn!("camera: {name}: {e}");
            return say(Err(match e.code() {
                MF_E_NOT_FOUND => message("not found"),
                MF_E_NOT_AVAILABLE => format!("{name} isn't sending a picture. Start it in its own app first."),
                _ => message(&e.to_string()),
            }));
        }
    };
    while !stop.load(Ordering::Relaxed) {
        if count.load(Ordering::Relaxed) > 0 {
            if let Some(f) = ready.take() {
                let l = graph.layout;
                log::info!(
                    "camera: {name} at {}x{} {} {} fps (started in {} ms)",
                    l.width,
                    l.height,
                    String::from_utf8_lossy(&l.four),
                    graph.rate,
                    started.elapsed().as_millis()
                );
                f(Ok(()));
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
