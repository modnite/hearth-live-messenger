//! Webcams on Windows, straight through Media Foundation.
//!
//! Rates count as the fractions they are (many webcams say 30.00003), and the camera's own
//! format is taken as it is, so Windows converts nothing.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::core::{Interface, GUID, PWSTR};
use windows::Win32::Media::DirectShow::IAMCameraControl;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoIncrementMTAUsage, CoTaskMemFree};

use crate::camera::{message, rank, Latest, Raw, MAX_RATE};
use crate::model::MediaDevice;
use crate::pixels::{cost, Layout};

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const EVERY_STREAM: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
/// KSPROPERTY_CAMERACONTROL_AUTO_EXPOSURE_PRIORITY, "low light compensation" in camera settings:
/// in a dim room the camera takes fewer, longer exposed pictures.
const FEWER_WHEN_DARK: i32 = 19;

/// Starts COM and Media Foundation once and keeps both until the app ends.
pub fn keep_running() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // SAFETY: plain calls; both references are kept until exit.
        let (com, mf) = unsafe { (CoIncrementMTAUsage(), MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)) };
        if let Err(e) = com.map(drop).and(mf) {
            log::warn!("camera: Media Foundation did not start: {e}");
        }
    });
}

fn devices() -> windows::core::Result<Vec<IMFActivate>> {
    keep_running();
    // SAFETY: the array and the references in it are ours once the call succeeded.
    unsafe {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1)?;
        let attributes = attributes.ok_or(windows::core::Error::from(MF_E_NOT_INITIALIZED))?;
        attributes.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
        let (mut list, mut n) = (std::ptr::null_mut(), 0);
        MFEnumDeviceSources(&attributes, &mut list, &mut n)?;
        let found = (0..n as usize).filter_map(|i| list.add(i).read()).collect();
        CoTaskMemFree(Some(list as *const _));
        Ok(found)
    }
}

fn name(device: &IMFActivate) -> String {
    // SAFETY: the string is ours to free.
    unsafe {
        let (mut text, mut n) = (PWSTR::null(), 0);
        if device.GetAllocatedString(&MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, &mut text, &mut n).is_err() {
            return "Camera".into();
        }
        let s = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0 as *const _));
        s
    }
}

pub fn list() -> Vec<MediaDevice> {
    match devices() {
        Ok(all) => all.iter().enumerate().map(|(i, d)| MediaDevice { id: i.to_string(), name: name(d) }).collect(),
        Err(e) => {
            log::warn!("camera: could not list cameras: {e}");
            Vec::new()
        }
    }
}

/// The format a subtype stands for, by its V4L2 name.
pub fn four(subtype: &GUID) -> Option<[u8; 4]> {
    // these carry their four letters in the first field
    if (subtype.data2, subtype.data3, subtype.data4) == (MFVideoFormat_NV12.data2, MFVideoFormat_NV12.data3, MFVideoFormat_NV12.data4) {
        return match &subtype.data1.to_le_bytes() {
            b"YUY2" => Some(*b"YUYV"),
            b"I420" | b"IYUV" => Some(*b"YU12"),
            _ if *subtype == MFVideoFormat_RGB24 => Some(*b"BGR3"),
            _ if *subtype == MFVideoFormat_RGB32 || *subtype == MFVideoFormat_ARGB32 => Some(*b"BGR4"),
            same if cost(same) > 0 => Some(*same),
            _ => None,
        };
    }
    None
}

pub fn row_bytes(four: &[u8; 4], width: u32) -> u32 {
    match four {
        b"YUYV" | b"UYVY" => width * 2,
        b"BGR3" => (width * 3 + 3) & !3,
        b"BGR4" => width * 4,
        _ => width,
    }
}

fn fps(ratio: u64) -> u32 {
    let (n, d) = ((ratio >> 32) as f64, ratio as u32 as f64);
    if d == 0.0 { 0 } else { (n / d).round() as u32 }
}

struct Mode {
    kind: IMFMediaType,
    layout: Layout,
    rate: u32,
}

fn mode(kind: IMFMediaType) -> Option<Mode> {
    // SAFETY: reads attributes of a live media type.
    unsafe {
        let four = four(&kind.GetGUID(&MF_MT_SUBTYPE).ok()?)?;
        let size = kind.GetUINT64(&MF_MT_FRAME_SIZE).ok()?;
        let (width, height) = ((size >> 32) as u32, size as u32);
        // Windows bitmaps start at the bottom unless the stride says otherwise.
        let bottom_up = four.starts_with(b"BGR") && kind.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(true, |s| (s as i32) < 0);
        let layout = Layout { four, width, height, stride: row_bytes(&four, width), bottom_up };
        Some(Mode { rate: fps(kind.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0)), kind, layout })
    }
}

/// The same mode at the top of its range of rates, where the camera offers a range.
fn faster(m: &Mode) -> Option<Mode> {
    // SAFETY: copies a live media type.
    unsafe {
        let top = m.kind.GetUINT64(&MF_MT_FRAME_RATE_RANGE_MAX).ok()?;
        let top = if fps(top) > MAX_RATE { ((MAX_RATE as u64) << 32) | 1 } else { top };
        if fps(top) <= m.rate {
            return None;
        }
        let kind = MFCreateMediaType().ok()?;
        m.kind.CopyAllItems(&kind).ok()?;
        kind.SetUINT64(&MF_MT_FRAME_RATE, top).ok()?;
        Some(Mode { kind, layout: m.layout, rate: fps(top) })
    }
}

/// An open camera; closes it for other apps when dropped.
struct Open {
    device: IMFActivate,
    source: IMFMediaSource,
    reader: Option<IMFSourceReader>,
    layout: Layout,
    rate: u32,
    /// "Low light compensation" was on, with these flags.
    dark: Option<i32>,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.reader = None;
        // SAFETY: nothing uses the source any more.
        unsafe {
            if let (Some(flags), Ok(c)) = (self.dark, self.source.cast::<IAMCameraControl>()) {
                let _ = c.Set(FEWER_WHEN_DARK, 1, flags);
            }
            let _ = self.source.Shutdown();
            let _ = self.device.ShutdownObject();
        }
    }
}

enum Read {
    Picture(IMFSample),
    /// Nothing this time.
    Gap,
    /// The camera went on in another format.
    Changed,
}

impl Open {
    fn reader(&self) -> windows::core::Result<&IMFSourceReader> {
        self.reader.as_ref().ok_or_else(|| MF_E_NOT_INITIALIZED.into())
    }

    fn read(&self) -> windows::core::Result<Read> {
        let (mut flags, mut sample) = (0u32, None);
        // SAFETY: valid out pointers.
        unsafe { self.reader()?.ReadSample(VIDEO, 0, None, Some(&mut flags), None, Some(&mut sample))? };
        let has = |f: MF_SOURCE_READER_FLAG| flags & f.0 as u32 != 0;
        if has(MF_SOURCE_READERF_ERROR) || has(MF_SOURCE_READERF_ENDOFSTREAM) {
            return Err(MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED.into());
        }
        if has(MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED) {
            return Ok(Read::Changed);
        }
        Ok(sample.map_or(Read::Gap, Read::Picture))
    }

    /// Reads until a picture came.
    fn first(&self, stop: &AtomicBool) -> windows::core::Result<()> {
        while !stop.load(Ordering::Relaxed) {
            if let Read::Picture(_) = self.read()? {
                break;
            }
        }
        Ok(())
    }

    /// Takes over what the reader really delivers.
    fn learn(&mut self) -> windows::core::Result<()> {
        // SAFETY: a live reader.
        let now = unsafe { self.reader()?.GetCurrentMediaType(VIDEO)? };
        let now = mode(now).ok_or(windows::core::Error::from(MF_E_INVALIDMEDIATYPE))?;
        self.layout = now.layout;
        if now.rate > 0 {
            self.rate = now.rate;
        }
        Ok(())
    }
}

fn open(n: usize, stop: &AtomicBool) -> windows::core::Result<Open> {
    let started = Instant::now();
    let device = devices()?.into_iter().nth(n).ok_or(windows::core::Error::from(MF_E_NOT_FOUND))?;
    // SAFETY: ordinary Media Foundation calls on objects that live until the end of the function.
    unsafe {
        let source: IMFMediaSource = device.ActivateObject()?;
        let mut o = Open { device, source, reader: None, layout: Layout { four: *b"NV12", width: 0, height: 0, stride: 0, bottom_up: false }, rate: 30, dark: None };
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1)?;
        if let Some(a) = &attributes {
            a.SetUINT32(&MF_READWRITE_DISABLE_CONVERTERS, 1)?;
        }
        let reader = MFCreateSourceReaderFromMediaSource(&o.source, attributes.as_ref())?;
        o.reader = Some(reader.clone());
        let _ = reader.SetStreamSelection(EVERY_STREAM, false);
        reader.SetStreamSelection(VIDEO, true)?;

        let mut modes: Vec<Mode> = (0..).map_while(|i| reader.GetNativeMediaType(VIDEO, i).ok()).filter_map(mode).collect();
        let more: Vec<Mode> = modes.iter().filter_map(faster).collect();
        modes.extend(more);
        modes.retain(|m| m.rate > 0);
        modes.sort_by_key(|m| rank(m.rate, m.layout.width, m.layout.height, cost(&m.layout.four)));

        // Some cameras list modes they then won't start: the next best one is tried.
        let mut last = windows::core::Error::from(MF_E_INVALIDMEDIATYPE);
        for m in modes.iter().take(6) {
            o.rate = m.rate;
            let begun = reader.SetCurrentMediaType(VIDEO, None, &m.kind).and_then(|_| o.learn()).and_then(|_| o.first(stop));
            match begun {
                Ok(()) => {
                    o.steady_rate();
                    log::info!(
                        "camera: {} at {}x{} {} {} fps (started in {} ms{})",
                        name(&o.device),
                        o.layout.width,
                        o.layout.height,
                        String::from_utf8_lossy(&o.layout.four),
                        o.rate,
                        started.elapsed().as_millis(),
                        if o.dark.is_some() { ", rate kept in dim light" } else { "" }
                    );
                    return Ok(o);
                }
                Err(e) => {
                    log::warn!("camera: {}x{} at {} fps would not start: {e}", m.layout.width, m.layout.height, m.rate);
                    // Busy, forbidden or gone is the same in every mode.
                    if used_elsewhere(&e) || e.code() == MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED {
                        return Err(e);
                    }
                    last = e;
                }
            }
        }
        Err(last)
    }
}

impl Open {
    fn steady_rate(&mut self) {
        // SAFETY: valid out pointers; the source says so when it doesn't know the property.
        unsafe {
            let Ok(c) = self.source.cast::<IAMCameraControl>() else { return };
            let (mut value, mut flags) = (0, 0);
            if c.Get(FEWER_WHEN_DARK, &mut value, &mut flags).is_ok() && value != 0 && c.Set(FEWER_WHEN_DARK, 0, flags).is_ok() {
                self.dark = Some(flags);
            }
        }
    }
}

fn used_elsewhere(e: &windows::core::Error) -> bool {
    [MF_E_HW_MFT_FAILED_START_STREAMING, MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED, windows::Win32::Foundation::E_ACCESSDENIED].contains(&e.code())
}

/// Windows' own wording comes in the user's language, so the known cases go by their code.
fn explain(e: &windows::core::Error) -> String {
    match e.code() {
        MF_E_NOT_FOUND | MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED => message("not found"),
        _ if used_elsewhere(e) => message("in use"),
        _ => message(&e.to_string()),
    }
}

/// Captures until `stop`. `ready` hears once whether the camera started.
pub fn run(n: usize, stop: &AtomicBool, ready: impl FnOnce(Result<(), String>), out: &Latest<Raw>) {
    let mut camera = match open(n, stop) {
        Ok(c) => Some(c),
        Err(e) => {
            log::warn!("camera: {n}: {e}");
            return ready(Err(explain(&e)));
        }
    };
    ready(Ok(()));
    while !stop.load(Ordering::Relaxed) {
        let Some(c) = &mut camera else {
            // Unplugged or taken: carry on as soon as it is back.
            std::thread::sleep(Duration::from_millis(500));
            camera = open(n, stop).ok();
            continue;
        };
        let went_on = match c.read() {
            Ok(Read::Picture(sample)) => {
                if let Some(raw) = copy(&sample, c.layout, c.rate) {
                    out.put(raw);
                }
                Ok(())
            }
            Ok(Read::Gap) => Ok(()),
            Ok(Read::Changed) => c.learn(),
            Err(e) => Err(e),
        };
        if let Err(e) = went_on {
            log::warn!("camera: stopped: {e}");
            camera = None;
        }
    }
}

fn copy(sample: &IMFSample, layout: Layout, rate: u32) -> Option<Raw> {
    // SAFETY: the bytes are read between Lock and Unlock only.
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer().ok()?;
        let (mut at, mut n) = (std::ptr::null_mut(), 0);
        buffer.Lock(&mut at, None, Some(&mut n)).ok()?;
        let raw = (!at.is_null() && n > 0).then(|| Raw::new(layout, std::slice::from_raw_parts(at, n as usize), rate));
        let _ = buffer.Unlock();
        raw
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_are_fractions() {
        assert_eq!(fps((30 << 32) | 1), 30);
        assert_eq!(fps((30_000_030 << 32) | 1_000_000), 30);
        assert_eq!(fps((10_000_000 << 32) | 166_666), 60);
        assert_eq!(fps(0), 0);
    }

    #[test]
    fn formats() {
        assert_eq!(four(&MFVideoFormat_YUY2), Some(*b"YUYV"));
        assert_eq!(four(&MFVideoFormat_MJPG), Some(*b"MJPG"));
        assert_eq!(four(&MFVideoFormat_RGB32), Some(*b"BGR4"));
        assert_eq!(four(&MFVideoFormat_H264), None);
    }
}
