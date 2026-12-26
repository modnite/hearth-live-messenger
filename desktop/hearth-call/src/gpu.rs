//! The graphics chip's video encoder, for whatever the call sends: Quick Sync, NVENC or AMD's, all through Media
//! Foundation, with H.264, which every client reads. The pictures are textures and never come into normal memory.
//! The window itself is still drawn by the processor.

use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{Error, Interface, Result, GUID};
use windows::Win32::Foundation::{E_FAIL, HMODULE, LUID, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoIncrementMTAUsage, CoTaskMemFree};
use windows::Win32::System::Variant::VARIANT;

use crate::h264;

/// Pictures at the encoder's hands at once.
const RING: usize = 6;

/// The graphics chip.
pub struct Chip {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    video: ID3D11VideoDevice,
    video_context: ID3D11VideoContext,
    manager: IMFDXGIDeviceManager,
}

// SAFETY: the device is told to take calls from several threads (`new`); the others are free-threaded.
unsafe impl Send for Chip {}
unsafe impl Sync for Chip {}

impl Chip {
    pub fn new() -> Result<Chip> {
        // SAFETY: plain creation calls with valid out-pointers. The device is told to take calls from several threads.
        unsafe {
            // For as long as the app runs. When the last thread that uses COM leaves, Windows unloads the encoder's driver, whether or
            // not its own threads are done.
            static STARTED: OnceLock<Result<()>> = OnceLock::new();
            STARTED.get_or_init(|| CoIncrementMTAUsage().and_then(|_| MFStartup(MF_VERSION, MFSTARTUP_LITE))).clone()?;
            let (mut device, mut context) = (None, None);
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            let (device, context) = (device.ok_or(E_FAIL)?, context.ok_or(E_FAIL)?);
            let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.ok_or(E_FAIL)?;
            manager.ResetDevice(&device, token)?;
            Ok(Chip { video: device.cast()?, video_context: context.cast()?, device, context, manager })
        }
    }

    fn luid(&self) -> Result<LUID> {
        // SAFETY: a description of a live device.
        unsafe { Ok(self.device.cast::<IDXGIDevice>()?.GetAdapter()?.GetDesc()?.AdapterLuid) }
    }

    /// A picture for the encoder that the processor writes.
    pub fn upload(&self, (w, h): (u32, u32)) -> Result<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_NV12,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
            MiscFlags: 0,
        };
        let mut texture = None;
        // SAFETY: a complete description and a valid out-pointer.
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture))? };
        texture.ok_or_else(|| E_FAIL.into())
    }

    pub fn texture(&self, (w, h): (u32, u32), format: DXGI_FORMAT, bind: D3D11_BIND_FLAG, read: bool) -> Result<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: if read { D3D11_USAGE_STAGING } else { D3D11_USAGE_DEFAULT },
            BindFlags: if read { 0 } else { bind.0 as u32 },
            CPUAccessFlags: if read { D3D11_CPU_ACCESS_READ.0 as u32 } else { 0 },
            MiscFlags: 0,
        };
        let mut texture = None;
        // SAFETY: a complete description and a valid out-pointer.
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture))? };
        texture.ok_or_else(|| E_FAIL.into())
    }
}

/// Makes a picture another size (and the encoder's colours) on the chip.
pub struct Scaler {
    enumerator: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    pub from: (u32, u32),
    pub to: (u32, u32),
}

impl Scaler {
    pub fn new(chip: &Chip, from: (u32, u32), to: (u32, u32), yuv: bool) -> Result<Scaler> {
        let rate = DXGI_RATIONAL { Numerator: 60, Denominator: 1 };
        let desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: from.0,
            InputHeight: from.1,
            OutputFrameRate: rate,
            OutputWidth: to.0,
            OutputHeight: to.1,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_QUALITY,
        };
        // SAFETY: live objects of one device.
        unsafe {
            let enumerator = chip.video.CreateVideoProcessorEnumerator(&desc)?;
            let processor = chip.video.CreateVideoProcessor(&enumerator, 0)?;
            let c = &chip.video_context;
            c.VideoProcessorSetStreamFrameFormat(&processor, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
            // the driver's own "improvements" would change the colours of the screen
            c.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            // bits: usage, RGB range, matrix (BT.601), xvYCC, nominal range. RGB is full range; the video is 16-235, as
            // the other clients make and read it.
            let rgb = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 0 };
            let video = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 1 << 4 };
            c.VideoProcessorSetStreamColorSpace(&processor, 0, &rgb);
            c.VideoProcessorSetOutputColorSpace(&processor, if yuv { &video } else { &rgb });
            Ok(Scaler { enumerator, processor, from, to })
        }
    }

    /// The picture keeps its shape: what doesn't fit `to` stays black at the sides.
    pub fn draw(&self, chip: &Chip, from: &ID3D11Texture2D, to: &ID3D11Texture2D) -> Result<()> {
        // SAFETY: views of live textures of the same device; the references in `stream` are given back below.
        unsafe {
            let (mut input, mut output) = (None, None);
            let desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { FourCC: 0, ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, ..Default::default() };
            chip.video.CreateVideoProcessorInputView(from, &self.enumerator, &desc, Some(&mut input))?;
            let desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D, ..Default::default() };
            chip.video.CreateVideoProcessorOutputView(to, &self.enumerator, &desc, Some(&mut output))?;
            let output = output.ok_or(E_FAIL)?;
            let place = place(self.from, self.to);
            chip.video_context.VideoProcessorSetStreamDestRect(&self.processor, 0, true, Some(&place));
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: ManuallyDrop::new(input), ..Default::default() };
            let drawn = chip.video_context.VideoProcessorBlt(&self.processor, &output, 0, std::slice::from_ref(&stream));
            ManuallyDrop::drop(&mut stream.pInputSurface);
            drawn
        }
    }
}

/// Where a picture goes in a space of another shape.
pub fn place(from: (u32, u32), to: (u32, u32)) -> RECT {
    let scale = (to.0 as f64 / from.0 as f64).min(to.1 as f64 / from.1 as f64);
    let mut size = ((from.0 as f64 * scale).round() as i32, (from.1 as f64 * scale).round() as i32);
    // a pixel lost to even sizes is not worth a black line
    if to.0 as i32 - size.0 <= 2 {
        size.0 = to.0 as i32;
    }
    if to.1 as i32 - size.1 <= 2 {
        size.1 = to.1 as i32;
    }
    let (x, y) = ((to.0 as i32 - size.0) / 2, (to.1 as i32 - size.1) / 2);
    RECT { left: x, top: y, right: x + size.0, bottom: y + size.1 }
}

/// The chip's H.264 encoder. It works by itself: finished pictures come out on a thread of its own.
pub struct Encoder {
    pub name: String,
    transform: IMFTransform,
    codec: ICodecAPI,
    /// One call at a time: not every driver takes a shutdown while a picture is being fetched.
    turn: Arc<parking_lot::Mutex<()>>,
    /// How many more pictures it asked for.
    asks: Arc<AtomicI32>,
    broken: Arc<AtomicBool>,
    /// Pictures that came out, and how many went in.
    came: Arc<AtomicU32>,
    gone: u32,
    /// `came`, and since when it is that; since when it takes no picture.
    seen: (u32, Instant),
    full: Option<Instant>,
    ring: Vec<ID3D11Texture2D>,
    next: usize,
    pub size: (u32, u32),
    fps: u32,
    bitrate: u32,
}

/// Moves COM objects that may be used from any thread to the encoder's own.
pub struct Moved<T>(pub T);
// SAFETY: hardware encoders and their events are free-threaded.
unsafe impl<T> Send for Moved<T> {}
impl<T> Moved<T> {
    pub fn get(self) -> T {
        self.0
    }
}

fn pair(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}

impl Encoder {
    /// `out` gets each finished picture: its bytes, its time in microseconds and whether it is a key frame.
    pub fn open(chip: &Chip, size: (u32, u32), fps: u32, bitrate: u32, out: impl FnMut(&[u8], i64, bool) + Send + 'static) -> Result<Encoder> {
        // SAFETY: Media Foundation calls on objects created here, with valid out-pointers.
        unsafe {
            let luid = chip.luid()?;
            let mut only = None;
            MFCreateAttributes(&mut only, 1)?;
            let only = only.ok_or(E_FAIL)?;
            only.SetBlob(&MFT_ENUM_ADAPTER_LUID, std::slice::from_raw_parts(&luid as *const LUID as *const u8, size_of::<LUID>()))?;
            let input = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_NV12 };
            let output = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_H264 };
            let (mut list, mut n) = (std::ptr::null_mut(), 0);
            MFTEnum2(MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER, Some(&input), Some(&output), &only, &mut list, &mut n)?;
            let found: Vec<IMFActivate> = (0..n as usize).filter_map(|i| std::ptr::read(list.add(i))).collect();
            CoTaskMemFree(Some(list as *const _));
            let mut out = Some(out);
            let mut why = Error::new(E_FAIL, "none found");
            for activate in found {
                match Self::configure(chip, &activate, size, fps, bitrate) {
                    Ok((name, transform, codec)) => return Self::begin(chip, name, transform, codec, size, fps, bitrate, out.take().unwrap()),
                    Err(e) => why = e,
                }
            }
            Err(why)
        }
    }

    unsafe fn configure(chip: &Chip, activate: &IMFActivate, size: (u32, u32), fps: u32, bitrate: u32) -> Result<(String, IMFTransform, ICodecAPI)> {
        let mut text = [0u16; 128];
        let mut len = 0;
        let _ = activate.GetString(&MFT_FRIENDLY_NAME_Attribute, &mut text, Some(&mut len));
        let name = String::from_utf16_lossy(&text[..(len as usize).min(text.len())]);
        let transform: IMFTransform = activate.ActivateObject()?;
        let attributes = transform.GetAttributes()?;
        attributes.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
        let _ = attributes.SetUINT32(&MF_LOW_LATENCY, 1);
        transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, chip.manager.as_raw() as usize)?;
        let codec: ICodecAPI = transform.cast()?;
        // what a driver doesn't know it goes without; only the types have to be right
        let set = |what: &GUID, value: VARIANT| {
            if let Err(e) = codec.SetValue(what, &value) {
                log::debug!("graphics chip: {name} leaves out {what:?} ({e})");
            }
        };
        set(&CODECAPI_AVEncCommonRateControlMode, VARIANT::from(eAVEncCommonRateControlMode_CBR.0 as u32));
        set(&CODECAPI_AVEncCommonMeanBitRate, VARIANT::from(bitrate));
        // no picture much larger than the others, or it is late
        set(&CODECAPI_AVEncCommonBufferSize, VARIANT::from(bitrate / 6));
        set(&CODECAPI_AVLowLatencyMode, VARIANT::from(true));
        set(&CODECAPI_AVEncMPVDefaultBPictureCount, VARIANT::from(0u32));
        // key frames only when someone needs one
        set(&CODECAPI_AVEncMPVGOPSize, VARIANT::from(fps * 600));

        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
        kind.SetUINT32(&MF_MT_AVG_BITRATE, bitrate)?;
        kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(size.0, size.1))?;
        kind.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1))?;
        kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        // what every phone and browser reads
        kind.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_ConstrainedBase.0 as u32)?;
        if transform.SetOutputType(0, &kind, 0).is_err() {
            kind.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Base.0 as u32)?;
            transform.SetOutputType(0, &kind, 0)?;
        }
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(size.0, size.1))?;
        kind.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1))?;
        kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        transform.SetInputType(0, &kind, 0)?;
        Ok((name, transform, codec))
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn begin(chip: &Chip, name: String, transform: IMFTransform, codec: ICodecAPI, size: (u32, u32), fps: u32, bitrate: u32, out: impl FnMut(&[u8], i64, bool) + Send + 'static) -> Result<Encoder> {
        let ring = (0..RING).map(|_| chip.texture(size, DXGI_FORMAT_NV12, D3D11_BIND_RENDER_TARGET | D3D11_BIND_VIDEO_ENCODER, false)).collect::<Result<Vec<_>>>()?;
        let events: IMFMediaEventGenerator = transform.cast()?;
        transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
        transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
        let (asks, broken) = (Arc::new(AtomicI32::new(0)), Arc::new(AtomicBool::new(false)));
        let turn = Arc::new(parking_lot::Mutex::new(()));
        let came = Arc::new(AtomicU32::new(0));
        let mut out = out;
        let counted = came.clone();
        let out = move |data: &[u8], time: i64, key: bool| {
            counted.fetch_add(1, Ordering::SeqCst);
            out(data, time, key)
        };
        let theirs = Moved((transform.clone(), events, turn.clone(), asks.clone(), broken.clone(), out));
        std::thread::Builder::new()
            .name("chip-encoder".into())
            .spawn(move || {
                let (transform, events, turn, asks, broken, out) = theirs.get();
                // SAFETY: only this thread takes events and output.
                if let Err(e) = unsafe { Self::finish(&transform, &events, &turn, &asks, out) } {
                    if e.code() != MF_E_SHUTDOWN {
                        log::warn!("graphics chip: the encoder stopped: {e}");
                    }
                }
                drop((transform, events));
                broken.store(true, Ordering::SeqCst);
            })
            .map_err(|_| Error::from(E_FAIL))?;
        Ok(Encoder { name, transform, codec, turn, asks, broken, came, gone: 0, seen: (0, Instant::now()), full: None, ring, next: 0, size, fps, bitrate })
    }

    /// Takes finished pictures until the encoder is shut down.
    unsafe fn finish(transform: &IMFTransform, events: &IMFMediaEventGenerator, turn: &parking_lot::Mutex<()>, asks: &AtomicI32, mut out: impl FnMut(&[u8], i64, bool)) -> Result<()> {
        // the sizes of the picture and such, which must come with every key frame
        let mut header: Vec<u8> = vec![];
        loop {
            let event = events.GetEvent(MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS(0))?;
            event.GetStatus()?.ok()?;
            let kind = event.GetType()?;
            if kind == METransformDrainComplete.0 as u32 {
                return Ok(());
            }
            if kind == METransformNeedInput.0 as u32 {
                asks.fetch_add(1, Ordering::SeqCst);
            } else if kind == METransformHaveOutput.0 as u32 {
                let mine = turn.lock();
                let info = transform.GetOutputStreamInfo(0)?;
                let mut buffer = [MFT_OUTPUT_DATA_BUFFER::default()];
                if info.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32 == 0 {
                    let sample = MFCreateSample()?;
                    sample.AddBuffer(&MFCreateMemoryBuffer(info.cbSize)?)?;
                    buffer[0].pSample = ManuallyDrop::new(Some(sample));
                }
                let mut status = 0;
                let result = transform.ProcessOutput(0, &mut buffer, &mut status);
                let sample = ManuallyDrop::take(&mut buffer[0].pSample);
                ManuallyDrop::drop(&mut buffer[0].pEvents);
                match result {
                    Ok(()) => {}
                    Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                        let kind = transform.GetOutputAvailableType(0, 0)?;
                        transform.SetOutputType(0, &kind, 0)?;
                        continue;
                    }
                    Err(e) => return Err(e),
                }
                let Some(sample) = sample else { continue };
                let key = sample.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
                let time = sample.GetSampleTime().unwrap_or(0) / 10;
                let data = sample.ConvertToContiguousBuffer()?;
                let (mut at, mut len) = (std::ptr::null_mut(), 0);
                data.Lock(&mut at, None, Some(&mut len))?;
                let bytes = std::slice::from_raw_parts(at, len as usize);
                let mut whole = vec![];
                if key && !h264::has_header(bytes) {
                    if header.is_empty() {
                        let kind = transform.GetOutputCurrentType(0)?;
                        let mut blob = vec![0u8; kind.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER).unwrap_or(0) as usize];
                        if !blob.is_empty() && kind.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut blob, None).is_ok() {
                            header = blob;
                        }
                    }
                    whole.extend_from_slice(&header);
                }
                whole.extend_from_slice(bytes);
                data.Unlock()?;
                drop((data, sample));
                drop(mine);
                out(&whole, time, key);
            }
        }
    }

    pub fn is_broken(&self) -> bool {
        self.broken.load(Ordering::SeqCst)
    }

    /// Whether it stopped working without saying so: pictures go in and none come out, or it takes no more. Ask before each picture.
    pub fn is_stuck(&mut self) -> bool {
        const LONG: Duration = Duration::from_secs(2);
        let (now, came) = (Instant::now(), self.came.load(Ordering::SeqCst));
        // it may keep one until the next comes
        if came != self.seen.0 || self.gone.wrapping_sub(came) < 2 {
            self.seen = (came, now);
        }
        self.full = if self.ready() { None } else { self.full.or(Some(now)) };
        now - self.seen.1 > LONG || self.full.is_some_and(|since| now - since > LONG)
    }

    /// Whether it takes a picture now.
    pub fn ready(&self) -> bool {
        self.asks.load(Ordering::SeqCst) > 0
    }

    /// Waits until it does. A new one asks for its first picture within a moment.
    pub fn settle(&self) {
        let until = Instant::now() + Duration::from_millis(200);
        while !self.ready() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    pub fn encode(&mut self, time: i64, key: bool, draw: impl FnOnce(&ID3D11Texture2D) -> Result<()>) -> Result<()> {
        if self.broken.load(Ordering::SeqCst) {
            return Err(E_FAIL.into());
        }
        let texture = &self.ring[self.next];
        self.next = (self.next + 1) % self.ring.len();
        draw(texture)?;
        // SAFETY: the texture lives as long as the encoder; the sample holds its own reference.
        unsafe {
            let _mine = self.turn.lock();
            let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, texture, 0, false)?;
            buffer.SetCurrentLength(buffer.GetMaxLength()?)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(time * 10)?;
            sample.SetSampleDuration(10_000_000 / self.fps as i64)?;
            if key {
                self.codec.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32))?;
            }
            self.asks.fetch_sub(1, Ordering::SeqCst);
            self.gone += 1;
            self.transform.ProcessInput(0, &sample, 0)
        }
    }

    pub fn set_bitrate(&mut self, bitrate: u32) {
        if bitrate.abs_diff(self.bitrate) * 20 < self.bitrate {
            return;
        }
        self.bitrate = bitrate;
        let _mine = self.turn.lock();
        // SAFETY: a setting of a live encoder.
        if let Err(e) = unsafe { self.codec.SetValue(&CODECAPI_AVEncCommonMeanBitRate, &VARIANT::from(bitrate)) } {
            log::debug!("graphics chip: bitrate not taken ({e})");
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        let gone = |most: u64| {
            let until = Instant::now() + Duration::from_millis(most);
            while !self.is_broken() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(1));
            }
            self.is_broken()
        };
        // It runs dry first, and its thread leaves with the last picture: a shutdown while that thread is still inside brought
        // the app down now and then.
        // SAFETY: the last calls of a live encoder.
        unsafe {
            {
                let _mine = self.turn.lock();
                let _ = self.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
                let _ = self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0);
            }
            if !gone(500) {
                log::info!("graphics chip: the encoder doesn't run dry");
            }
            {
                let _mine = self.turn.lock();
                if let Ok(s) = self.transform.cast::<IMFShutdown>() {
                    let _ = s.Shutdown();
                }
            }
            gone(500);
        }
    }
}

