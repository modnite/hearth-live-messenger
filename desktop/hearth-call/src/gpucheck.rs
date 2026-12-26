//! Whether the graphics chip's encoder can be trusted. Drivers differ: some open and then give nothing, some give pictures
//! nobody can read. So before a call uses it, it compresses a few test pictures, which are read again and compared.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::core::{Error, Result};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

use crate::gpu::{Chip, Encoder, Scaler};
use crate::h264;

const SIZE: (u32, u32) = (1920, 1080);
const PICTURES: i64 = 10;
const BLOCK: usize = 64;

fn failed(why: impl AsRef<str>) -> Error {
    Error::new(E_FAIL, why.as_ref())
}

/// The name of the encoder, if it makes pictures that can be read again.
pub fn check(chip: &Chip) -> Result<String> {
    let made: Arc<parking_lot::Mutex<Vec<(Vec<u8>, i64, bool)>>> = Arc::default();
    let to = made.clone();
    let mut encoder = Encoder::open(chip, SIZE, 30, 6_000_000, move |data, time, key| to.lock().push((h264::tidy(data), time, key)))?;
    let from = chip.texture(SIZE, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE, false)?;
    let scaler = Scaler::new(chip, SIZE, SIZE, true)?;
    let wait = |until: &dyn Fn() -> bool| {
        let end = Instant::now() + Duration::from_secs(1);
        while !until() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(1));
        }
        until()
    };
    for n in 0..PICTURES {
        if !wait(&|| encoder.ready()) {
            return Err(failed("it takes no pictures"));
        }
        let picture = pattern(n as usize);
        // SAFETY: the texture has this size and `picture` holds all its lines.
        unsafe { chip.context.UpdateSubresource(&from, 0, None, picture.as_ptr() as *const _, SIZE.0 * 4, 0) };
        encoder.encode(n * 33_333, n == 0, |to| scaler.draw(chip, &from, to))?;
    }
    // one may stay inside until the next comes
    if !wait(&|| made.lock().len() as i64 >= PICTURES - 1) {
        return Err(failed(format!("{} of {PICTURES} pictures came out", made.lock().len())));
    }
    let made = made.lock().clone();
    if !made[0].2 || !h264::has_header(&made[0].0) {
        return Err(failed("it doesn't begin with a key picture"));
    }
    if made.windows(2).any(|p| p[1].1 <= p[0].1) {
        return Err(failed("the pictures come out in another order"));
    }
    let (mut seen, mut wrong) = (0, 0);
    // SAFETY: the decoder is created, used and dropped in there.
    match unsafe { read(&made, |time, data, stride, height| {
        seen += 1;
        wrong += !looks_right(data, stride, height, (time as f64 / 33_333.0).round() as usize) as usize;
    }) } {
        Ok(true) if seen + 2 < made.len() || wrong > 0 => Err(failed(format!("{seen} of {} pictures could be read, {wrong} of them wrong", made.len()))),
        Ok(true) => Ok(encoder.name.clone()),
        Ok(false) => {
            log::info!("screen share: Windows has nothing to read the test pictures with");
            Ok(encoder.name.clone())
        }
        Err(e) => Err(failed(format!("the pictures can't be read ({e})"))),
    }
}

fn grey(x: usize, y: usize, n: usize) -> u8 {
    ((x / BLOCK + y / BLOCK + n) % 8 * 30 + 20) as u8
}

/// Grey squares that move on with every picture; at the right red above blue.
fn pattern(n: usize) -> Vec<u8> {
    let (w, h) = (SIZE.0 as usize, SIZE.1 as usize);
    let mut all = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let g = grey(x, y, n);
            all.extend(if x < w - 4 * BLOCK { [g, g, g, 255] } else if y < h / 2 { [0, 0, 255, 255] } else { [255, 0, 0, 255] });
        }
    }
    all
}

/// `data`: brightness for each pixel, then the two colours in turn for each four.
fn looks_right(data: &[u8], stride: usize, height: usize, n: usize) -> bool {
    let (w, h) = (SIZE.0 as usize, SIZE.1 as usize);
    if stride < w || height < h || data.len() < stride * height + stride * (h / 2) {
        return false;
    }
    let (mut all, mut wrong) = (0, 0);
    for y in (BLOCK / 2..h).step_by(BLOCK) {
        for x in (BLOCK / 2..w).step_by(BLOCK) {
            let light = data[y * stride + x] as i32;
            let at = stride * height + y / 2 * stride + (x & !1);
            let (blue, red) = (data[at] as i32, data[at + 1] as i32);
            let right = if x < w - 4 * BLOCK {
                (light - (16 + grey(x, y, n) as i32 * 219 / 255)).abs() < 16 && (blue - 128).abs() < 16 && (red - 128).abs() < 16
            } else if y < h / 2 {
                red > 180 && blue < 128
            } else {
                blue > 180 && red < 128
            };
            all += 1;
            wrong += !right as usize;
        }
    }
    wrong * 50 < all
}

/// Reads the pictures with Windows' own decoder. False: this Windows has none.
unsafe fn read(made: &[(Vec<u8>, i64, bool)], mut see: impl FnMut(i64, &[u8], usize, usize)) -> Result<bool> {
    let Ok(decoder) = CoCreateInstance::<_, IMFTransform>(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER) else { return Ok(false) };
    if let Ok(a) = decoder.GetAttributes() {
        let _ = a.SetUINT32(&MF_LOW_LATENCY, 1);
    }
    let kind = MFCreateMediaType()?;
    kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
    decoder.SetInputType(0, &kind, 0)?;
    let pick = || -> Result<()> {
        for i in 0.. {
            let kind = decoder.GetOutputAvailableType(0, i)?;
            if kind.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_NV12 {
                return decoder.SetOutputType(0, &kind, 0);
            }
        }
        Ok(())
    };
    pick()?;
    decoder.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
    decoder.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
    let mut take = || -> Result<()> {
        loop {
            let sample = MFCreateSample()?;
            sample.AddBuffer(&MFCreateMemoryBuffer(decoder.GetOutputStreamInfo(0)?.cbSize)?)?;
            let mut buffer = [MFT_OUTPUT_DATA_BUFFER::default()];
            buffer[0].pSample = std::mem::ManuallyDrop::new(Some(sample));
            let mut status = 0;
            let result = decoder.ProcessOutput(0, &mut buffer, &mut status);
            let sample = std::mem::ManuallyDrop::take(&mut buffer[0].pSample);
            std::mem::ManuallyDrop::drop(&mut buffer[0].pEvents);
            match result {
                Ok(()) => {}
                Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                    pick()?;
                    continue;
                }
                Err(e) => return Err(e),
            }
            let Some(sample) = sample else { continue };
            let kind = decoder.GetOutputCurrentType(0)?;
            let size = kind.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let stride = kind.GetUINT32(&MF_MT_DEFAULT_STRIDE).unwrap_or((size >> 32) as u32);
            let data = sample.ConvertToContiguousBuffer()?;
            let (mut at, mut len) = (std::ptr::null_mut(), 0);
            data.Lock(&mut at, None, Some(&mut len))?;
            see(sample.GetSampleTime()? / 10, std::slice::from_raw_parts(at, len as usize), stride as usize, size as u32 as usize);
            data.Unlock()?;
        }
    };
    for (data, time, _) in made {
        let buffer = MFCreateMemoryBuffer(data.len() as u32)?;
        let mut at = std::ptr::null_mut();
        buffer.Lock(&mut at, None, None)?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), at, data.len());
        buffer.Unlock()?;
        buffer.SetCurrentLength(data.len() as u32)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        sample.SetSampleTime(time * 10)?;
        sample.SetSampleDuration(333_333)?;
        decoder.ProcessInput(0, &sample, 0)?;
        take()?;
    }
    decoder.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0)?;
    decoder.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)?;
    take()?;
    Ok(true)
}

/// While the chip works, a file says so. A driver that takes the whole app down leaves it behind, and after two such ends
/// this version of the app leaves the chip alone.
pub struct AtWork(&'static str);

/// The work of this run that hasn't ended yet, so quitting in the middle of it isn't taken for a crash.
static OPEN: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());

/// The app is quitting on purpose: its own marks go, also where the picture is still being made on another thread.
pub fn quitting() {
    for what in std::mem::take(&mut *OPEN.lock().unwrap_or_else(|e| e.into_inner())) {
        let _ = std::fs::remove_file(note(what));
    }
}

pub const CHECK: &str = "check";
pub const SHARE: &str = "share";
pub const CAMERA: &str = "camera";

fn note(what: &str) -> PathBuf {
    std::env::temp_dir().join(format!("hearth-chip-{what}-{}", env!("CARGO_PKG_VERSION")))
}

impl AtWork {
    pub fn crashed_before() -> bool {
        [CHECK, SHARE, CAMERA].iter().any(|what| std::fs::read(note(what)).is_ok_and(|n| n.len() >= 2))
    }

    pub fn begin(what: &'static str) -> AtWork {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(note(what)) {
            let _ = f.write_all(b"1");
        }
        OPEN.lock().unwrap_or_else(|e| e.into_inner()).push(what);
        AtWork(what)
    }
}

impl Drop for AtWork {
    fn drop(&mut self) {
        let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(at) = open.iter().position(|what| *what == self.0) {
            open.swap_remove(at);
        }
        let _ = std::fs::remove_file(note(self.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quitting_while_the_chip_works_leaves_no_mark() {
        let work = AtWork::begin("test-quit");
        assert!(note("test-quit").exists());
        quitting();
        assert!(!note("test-quit").exists());
        drop(work);
    }

    #[test]
    fn a_picture_is_known_again_and_garbage_is_not() {
        let (w, h) = (1920usize, 1088usize);
        let picture = |n: usize| {
            let from = pattern(n);
            let mut all = vec![0u8; w * h * 3 / 2];
            for y in 0..1080 {
                for x in 0..w {
                    let at = (y * w + x) * 4;
                    let [b, g, r] = [from[at], from[at + 1], from[at + 2]].map(|v| v as f32);
                    all[y * w + x] = (16.0 + 0.257 * r + 0.504 * g + 0.098 * b) as u8;
                    all[w * h + y / 2 * w + (x & !1)] = (128.0 - 0.148 * r - 0.291 * g + 0.439 * b) as u8;
                    all[w * h + y / 2 * w + (x & !1) + 1] = (128.0 + 0.439 * r - 0.368 * g - 0.071 * b) as u8;
                }
            }
            all
        };
        assert!(looks_right(&picture(3), w, h, 3));
        assert!(!looks_right(&picture(3), w, h, 4));
        assert!(!looks_right(&vec![0; w * h * 3 / 2], w, h, 3));
        // its lines are a little longer than said
        assert!(!looks_right(&picture(3), w + 16, h - 9, 3));
    }
}
