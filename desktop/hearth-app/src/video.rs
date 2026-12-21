//! Plays a video inside the app, without a browser engine or any extra library: the MP4 is read with the `mp4` crate, its H.264
//! pictures are decoded by the FFmpeg decoder that LiveKit's WebRTC library already carries (its symbols are prefixed `LK_`), and
//! its AAC sound is decoded with Symphonia (already here for voice notes) and played through rodio. The sound is the clock.
//! Frames are scaled straight to the size the window shows them at, so a big video costs no more than a small window needs.
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::io::{Cursor, Read, Seek};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// A decoded picture in YUV 4:2:0, copied out of the decoder.
struct Yuv {
    w: usize,
    h: usize,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
    ys: usize,
    cs: usize,
}


// ------------------------------------------------------------------ Linux: the FFmpeg H.264 decoder inside libwebrtc

#[cfg(not(windows))]
mod ffmpeg {
use super::Yuv;
use std::os::raw::{c_int, c_void};

#[allow(non_snake_case)]
extern "C" {
    fn LK_avcodec_find_decoder(id: c_int) -> *const c_void;
    fn LK_avcodec_alloc_context3(codec: *const c_void) -> *mut c_void;
    fn LK_avcodec_open2(ctx: *mut c_void, codec: *const c_void, options: *mut c_void) -> c_int;
    fn LK_avcodec_free_context(ctx: *mut *mut c_void);
    fn LK_avcodec_send_packet(ctx: *mut c_void, pkt: *const c_void) -> c_int;
    fn LK_avcodec_receive_frame(ctx: *mut c_void, frame: *mut c_void) -> c_int;
    fn LK_avcodec_flush_buffers(ctx: *mut c_void);
    fn LK_av_frame_alloc() -> *mut c_void;
    fn LK_av_frame_free(frame: *mut *mut c_void);
    fn LK_av_packet_alloc() -> *mut c_void;
    fn LK_av_packet_free(pkt: *mut *mut c_void);
    fn LK_av_new_packet(pkt: *mut c_void, size: c_int) -> c_int;
    fn LK_av_packet_unref(pkt: *mut c_void);
}

const AV_CODEC_ID_H264: c_int = 27;

/// The start of FFmpeg's AVFrame, which has kept this shape since FFmpeg 4.
#[repr(C)]
struct AvFrameHead {
    data: [*mut u8; 8],
    linesize: [c_int; 8],
    extended_data: *mut *mut u8,
    width: c_int,
    height: c_int,
    nb_samples: c_int,
    format: c_int,
}

/// The start of FFmpeg's AVPacket (also unchanged since FFmpeg 4).
#[repr(C)]
struct AvPacketHead {
    buf: *mut c_void,
    pts: i64,
    dts: i64,
    data: *mut u8,
    size: c_int,
}

pub struct H264 {
    ctx: *mut c_void,
    frame: *mut c_void,
    pkt: *mut c_void,
}

impl H264 {
    pub fn new() -> Option<H264> {
        unsafe {
            let codec = LK_avcodec_find_decoder(AV_CODEC_ID_H264);
            if codec.is_null() {
                return None;
            }
            let mut ctx = LK_avcodec_alloc_context3(codec);
            if ctx.is_null() {
                return None;
            }
            if LK_avcodec_open2(ctx, codec, std::ptr::null_mut()) < 0 {
                LK_avcodec_free_context(&mut ctx);
                return None;
            }
            Some(H264 { ctx, frame: LK_av_frame_alloc(), pkt: LK_av_packet_alloc() })
        }
    }

    /// Feeds one access unit (Annex B); returns the pictures that came out.
    pub fn decode(&mut self, annexb: &[u8], pts: i64) -> Vec<Yuv> {
        let mut out = vec![];
        unsafe {
            if LK_av_new_packet(self.pkt, annexb.len() as c_int) < 0 {
                return out;
            }
            let p = &mut *(self.pkt as *mut AvPacketHead);
            std::ptr::copy_nonoverlapping(annexb.as_ptr(), p.data, annexb.len());
            p.pts = pts;
            p.dts = pts;
            let _ = LK_avcodec_send_packet(self.ctx, self.pkt);
            LK_av_packet_unref(self.pkt);
            while LK_avcodec_receive_frame(self.ctx, self.frame) >= 0 {
                if let Some(y) = self.copy_frame() {
                    out.push(y);
                }
            }
        }
        out
    }

    /// The pictures still held back at the end of the stream.
    pub fn drain(&mut self) -> Vec<Yuv> {
        let mut out = vec![];
        unsafe {
            let _ = LK_avcodec_send_packet(self.ctx, std::ptr::null());
            while LK_avcodec_receive_frame(self.ctx, self.frame) >= 0 {
                if let Some(y) = self.copy_frame() {
                    out.push(y);
                }
            }
        }
        out
    }

    pub fn flush(&mut self) {
        unsafe { LK_avcodec_flush_buffers(self.ctx) }
    }

    unsafe fn copy_frame(&self) -> Option<Yuv> {
        let f = &*(self.frame as *const AvFrameHead);
        // 0 = YUV420P, 12 = YUVJ420P (full range); anything else is not something phones send
        if (f.format != 0 && f.format != 12) || f.width <= 0 || f.height <= 0 {
            return None;
        }
        let (w, h) = (f.width as usize, f.height as usize);
        let (ys, cs) = (f.linesize[0] as usize, f.linesize[1] as usize);
        let ch = h.div_ceil(2);
        Some(Yuv {
            w,
            h,
            y: std::slice::from_raw_parts(f.data[0], ys * h).to_vec(),
            u: std::slice::from_raw_parts(f.data[1], cs * ch).to_vec(),
            v: std::slice::from_raw_parts(f.data[2], cs * ch).to_vec(),
            ys,
            cs,
        })
    }
}

impl Drop for H264 {
    fn drop(&mut self) {
        unsafe {
            LK_av_packet_free(&mut self.pkt);
            LK_av_frame_free(&mut self.frame);
            LK_avcodec_free_context(&mut self.ctx);
        }
    }
}
}
#[cfg(not(windows))]
use ffmpeg::H264;

// ------------------------------------------------------------------ Windows: OpenH264 (libwebrtc.lib there carries no decoder we can call)

#[cfg(windows)]
mod oh {
    use super::Yuv;
    use openh264::formats::YUVSource;

    pub struct H264(openh264::decoder::Decoder);

    fn copy(y: &openh264::decoder::DecodedYUV<'_>) -> Yuv {
        let (w, h) = y.dimensions();
        let (ys, us, _) = y.strides();
        Yuv { w, h, y: y.y().to_vec(), u: y.u().to_vec(), v: y.v().to_vec(), ys, cs: us }
    }

    impl H264 {
        pub fn new() -> Option<H264> {
            openh264::decoder::Decoder::new().ok().map(H264)
        }
        pub fn decode(&mut self, annexb: &[u8], _pts: i64) -> Vec<Yuv> {
            match self.0.decode(annexb) {
                Ok(Some(y)) => vec![copy(&y)],
                _ => vec![],
            }
        }
        pub fn drain(&mut self) -> Vec<Yuv> {
            self.0.flush_remaining().map(|v| v.iter().map(copy).collect()).unwrap_or_default()
        }
        pub fn flush(&mut self) {
            let _ = self.0.flush_remaining();
        }
    }
}
#[cfg(windows)]
use oh::H264;

// ------------------------------------------------------------------ the player

pub enum Cmd {
    Toggle,
    Seek(f32),
    Size(u32, u32),
    /// Plays only the part between these seconds.
    Range(f64, f64),
    Mute(bool),
    Stop,
}

#[derive(Clone, Default)]
pub struct State {
    pub playing: bool,
    pub position: f32,
    pub length: f32,
    pub error: Option<String>,
}

pub struct Player {
    tx: Sender<Cmd>,
}

impl Player {
    /// Starts playing [bytes]. [show] gets every new picture (or None when only the state changed), on the player's thread.
    /// Not [playing], it waits on its first picture.
    pub fn start(bytes: Vec<u8>, size: (u32, u32), playing: bool, show: impl Fn(Option<SharedPixelBuffer<Rgba8Pixel>>, State) + Send + 'static) -> Player {
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("video".into())
            .spawn(move || {
                if let Err(e) = run(bytes, size, playing, rx, &show) {
                    log::warn!("video: {e}");
                    show(None, State { error: Some("This video can't be played here.".into()), ..Default::default() });
                }
            })
            .ok();
        Player { tx }
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Stop);
    }
}

struct Sample {
    time: f64, // seconds, display time
    sync: bool,
    data: Vec<u8>, // Annex B
}

/// What is needed to read the pictures of a video's H.264 track.
struct Track {
    id: u32,
    scale: f64,
    /// SPS and PPS, as Annex B
    head: Vec<u8>,
    turn: i32,
    count: u32,
    length: f64,
}

fn track<R: Read + Seek>(r: &mp4::Mp4Reader<R>) -> anyhow::Result<Track> {
    let (id, track) = r
        .tracks()
        .iter()
        .find(|(_, t)| matches!(t.media_type(), Ok(mp4::MediaType::H264)))
        .ok_or_else(|| anyhow::anyhow!("no H.264 track"))?;
    let mut head = vec![];
    for ps in [track.sequence_parameter_set().ok(), track.picture_parameter_set().ok()].into_iter().flatten() {
        head.extend_from_slice(&[0, 0, 0, 1]);
        head.extend_from_slice(ps);
    }
    // turned the way the phone was held (tkhd matrix: b = 65536 is 90°, a = -65536 is 180°, b = -65536 is 270°)
    let m = &track.trak.tkhd.matrix;
    let turn = if m.b == 0x10000 { 90 } else if m.a == -0x10000 { 180 } else if m.b == -0x10000 { 270 } else { 0 };
    Ok(Track { id: *id, scale: track.timescale() as f64, head, turn, count: track.sample_count(), length: track.duration().as_secs_f64() })
}

/// Picture number [i] (from 1) as Annex B, with SPS/PPS before a key frame.
fn read_sample<R: Read + Seek>(r: &mut mp4::Mp4Reader<R>, t: &Track, i: u32) -> anyhow::Result<Option<Sample>> {
    let Some(s) = r.read_sample(t.id, i)? else { return Ok(None) };
    let mut data = Vec::with_capacity(s.bytes.len() + t.head.len() + 16);
    if s.is_sync {
        data.extend_from_slice(&t.head);
    }
    // AVCC (4-byte lengths) to Annex B start codes
    let b = &s.bytes[..];
    let mut p = 0;
    while p + 4 <= b.len() {
        let n = u32::from_be_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]) as usize;
        p += 4;
        if p + n > b.len() {
            break;
        }
        data.extend_from_slice(&[0, 0, 0, 1]);
        data.extend_from_slice(&b[p..p + n]);
        p += n;
    }
    Ok(Some(Sample { time: (s.start_time as f64 + s.rendering_offset as f64) / t.scale, sync: s.is_sync, data }))
}

/// The video track's pictures in decode order.
fn read_video(bytes: &[u8]) -> anyhow::Result<(Vec<Sample>, f64, i32)> {
    let mut r = mp4::Mp4Reader::read_header(Cursor::new(bytes), bytes.len() as u64)?;
    let t = track(&r)?;
    let mut samples = vec![];
    for i in 1..=t.count {
        samples.extend(read_sample(&mut r, &t, i)?);
    }
    Ok((samples, t.length, t.turn))
}

/// The first picture of a video, no bigger than [side], and how long the video runs. Reads only the parts it needs.
pub fn still<R: Read + Seek>(from: R, len: u64, side: u32) -> anyhow::Result<(SharedPixelBuffer<Rgba8Pixel>, f64)> {
    let mut r = mp4::Mp4Reader::read_header(from, len)?;
    let t = track(&r)?;
    let mut dec = H264::new().ok_or_else(|| anyhow::anyhow!("no H.264 decoder"))?;
    let mut got = None;
    for i in 1..=t.count.min(6) {
        let Some(s) = read_sample(&mut r, &t, i)? else { continue };
        got = dec.decode(&s.data, i as i64).into_iter().next();
        if got.is_some() {
            break;
        }
    }
    let y = got.or_else(|| dec.drain().into_iter().next()).ok_or_else(|| anyhow::anyhow!("no picture"))?;
    Ok((to_rgba(&y, (side, side), t.turn), t.length))
}

/// Small pictures spread evenly over a video, for its film strip, one after another to [each].
pub fn film(bytes: &[u8], count: usize, side: u32, each: impl Fn(SharedPixelBuffer<Rgba8Pixel>)) -> anyhow::Result<()> {
    let mut r = mp4::Mp4Reader::read_header(Cursor::new(bytes), bytes.len() as u64)?;
    let t = track(&r)?;
    let mut dec = H264::new().ok_or_else(|| anyhow::anyhow!("no H.264 decoder"))?;
    let entries = &r.tracks()[&t.id].trak.mdia.minf.stbl;
    let keys: Vec<u32> = entries.stss.as_ref().map(|k| k.entries.clone()).unwrap_or_else(|| (1..=t.count).collect());
    let mut fed = 0u32; // the last sample fed
    let mut warm = false; // the decoder can go on from there
    let mut last: Option<Yuv> = None;
    for i in 0..count {
        // pictures come evenly enough in time for a strip this small
        let want = ((i as f64 + 0.5) / count as f64 * t.count as f64) as u32 + 1;
        let key = keys.iter().copied().filter(|k| *k <= want).max().unwrap_or(1);
        // near enough to a key frame, that one will do; else everything up to the place has to be decoded
        let to = if want - key <= (t.count / count as u32 / 2).max(8) { key } else { want };
        if fed < key || (to != key && !warm) {
            dec.flush();
            fed = key - 1;
            warm = true;
        }
        while fed < to {
            fed += 1;
            if let Some(s) = read_sample(&mut r, &t, fed)? {
                last = dec.decode(&s.data, fed as i64).pop().or(last);
            }
        }
        // the decoder holds pictures back until it has seen a few more
        if to == key {
            if let Some(y) = dec.drain().pop() {
                last = Some(y);
            }
            dec.flush();
            warm = false;
        }
        if let Some(y) = &last {
            each(to_rgba(y, (side * 4, side), t.turn));
        }
    }
    Ok(())
}

/// The sound as interleaved 16-bit samples, if there is an AAC track.
fn read_audio(bytes: Vec<u8>) -> Option<(Vec<i16>, u16, u32)> {
    use symphonia::core::{audio::SampleBuffer, codecs::DecoderOptions, formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint};
    let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp4");
    let probed = symphonia::default::get_probe().format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default()).ok()?;
    let mut format = probed.format;
    let track = format.tracks().iter().find(|t| t.codec_params.codec == symphonia::core::codecs::CODEC_TYPE_AAC)?.clone();
    let mut dec = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).ok()?;
    let mut pcm = vec![];
    let (mut channels, mut rate) = (2u16, 44100u32);
    while let Ok(packet) = format.next_packet() {
        if packet.track_id() != track.id {
            continue;
        }
        let Ok(buf) = dec.decode(&packet) else { continue };
        let spec = *buf.spec();
        channels = spec.channels.count() as u16;
        rate = spec.rate;
        let mut sb = SampleBuffer::<i16>::new(buf.capacity() as u64, spec);
        sb.copy_interleaved_ref(buf);
        pcm.extend_from_slice(sb.samples());
    }
    if pcm.is_empty() { None } else { Some((pcm, channels, rate)) }
}

/// The clock: the sound's position while there is sound, else the wall clock.
struct Clock {
    sink: Option<rodio::Sink>,
    started: Option<Instant>,
    base: f64,
}

impl Clock {
    fn now(&self) -> f64 {
        match (&self.sink, self.started) {
            (Some(s), _) => s.get_pos().as_secs_f64(),
            (None, Some(t)) => self.base + t.elapsed().as_secs_f64(),
            (None, None) => self.base,
        }
    }
    fn play(&mut self) {
        if let Some(s) = &self.sink {
            s.play();
        } else if self.started.is_none() {
            self.started = Some(Instant::now());
        }
    }
    fn pause(&mut self) {
        if let Some(s) = &self.sink {
            s.pause();
        } else if let Some(t) = self.started.take() {
            self.base += t.elapsed().as_secs_f64();
        }
    }
    fn seek(&mut self, to: f64) {
        if let Some(s) = &self.sink {
            let _ = s.try_seek(Duration::from_secs_f64(to.max(0.0)));
        } else {
            self.base = to;
            if self.started.is_some() {
                self.started = Some(Instant::now());
            }
        }
    }
}

fn run(bytes: Vec<u8>, size: (u32, u32), start: bool, rx: Receiver<Cmd>, show: &dyn Fn(Option<SharedPixelBuffer<Rgba8Pixel>>, State)) -> anyhow::Result<()> {
    let (samples, length, turn) = read_video(&bytes)?;
    if samples.is_empty() {
        anyhow::bail!("no pictures");
    }
    let mut dec = H264::new().ok_or_else(|| anyhow::anyhow!("no H.264 decoder"))?;
    let audio = read_audio(bytes);
    // the output stream has to stay alive as long as the sound plays
    let out = audio.as_ref().and_then(|_| rodio::OutputStream::try_default().ok());
    let sink = match (&out, audio) {
        (Some((_, handle)), Some((pcm, ch, rate))) => rodio::Sink::try_new(handle).ok().map(|s| {
            s.pause();
            s.append(rodio::buffer::SamplesBuffer::new(ch, rate, pcm));
            s
        }),
        _ => None,
    };
    let mut clock = Clock { sink, started: None, base: 0.0 };
    let mut size = size;
    let mut playing = start;
    let mut range = (0.0, f64::MAX); // the part that plays
    let mut next = 0usize; // the next sample to feed
    let mut queue: Vec<(f64, Yuv)> = vec![]; // decoded, waiting for their time
    let mut pending: Vec<f64> = vec![]; // display times fed but not yet out, smallest first
    let mut last: Option<Yuv> = None;
    let mut ended = false;
    let mut skip_before = if start { 0.0 } else { 0.0001f64 }; // after a seek, pictures before this are decoded but not shown
    if playing {
        clock.play();
    }
    let state = |playing: bool, pos: f64| State { playing, position: pos as f32, length: length as f32, error: None };

    loop {
        // commands, waiting a little when there is nothing to do yet
        let wait = if !playing || ended {
            Duration::from_millis(250)
        } else if let Some((t, _)) = queue.first() {
            Duration::from_secs_f64((t - clock.now()).clamp(0.0, 0.05))
        } else {
            Duration::ZERO
        };
        let cmd = if wait.is_zero() {
            rx.try_recv().map_err(|e| match e {
                std::sync::mpsc::TryRecvError::Empty => RecvTimeoutError::Timeout,
                std::sync::mpsc::TryRecvError::Disconnected => RecvTimeoutError::Disconnected,
            })
        } else {
            rx.recv_timeout(wait)
        };
        match cmd {
            Ok(Cmd::Stop) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Ok(Cmd::Toggle) => {
                if playing {
                    playing = false;
                    clock.pause();
                } else {
                    if ended || clock.now() < range.0 - 0.05 || clock.now() >= range.1 {
                        clock.seek(range.0);
                        restart(&samples, &mut dec, &mut next, &mut queue, &mut pending, range.0, &mut skip_before);
                        ended = false;
                    }
                    playing = true;
                    clock.play();
                }
                show(None, state(playing, clock.now()));
                continue;
            }
            Ok(Cmd::Seek(f)) => {
                let to = (f as f64 * length).clamp(0.0, length);
                clock.seek(to);
                restart(&samples, &mut dec, &mut next, &mut queue, &mut pending, to, &mut skip_before);
                ended = false;
                continue;
            }
            Ok(Cmd::Size(w, h)) => {
                size = (w.max(1), h.max(1));
                if let Some(y) = &last {
                    show(Some(to_rgba(y, size, turn)), state(playing, clock.now()));
                }
                continue;
            }
            Ok(Cmd::Range(a, b)) => {
                range = (a, b);
                continue;
            }
            Ok(Cmd::Mute(off)) => {
                if let Some(s) = &clock.sink {
                    s.set_volume(if off { 0.0 } else { 1.0 });
                }
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if ended || (!playing && skip_before <= 0.0) {
            continue;
        }
        // keep a few decoded pictures ready
        while queue.len() < 3 && next < samples.len() {
            let s = &samples[next];
            next += 1;
            let at = pending.partition_point(|t| *t < s.time);
            pending.insert(at, s.time);
            for y in dec.decode(&s.data, (s.time * 1000.0) as i64) {
                let t = if pending.is_empty() { s.time } else { pending.remove(0) };
                queue.push((t, y));
            }
            if next == samples.len() {
                for y in dec.drain() {
                    let t = if pending.is_empty() { length } else { pending.remove(0) };
                    queue.push((t, y));
                }
            }
        }
        // after a seek: show the first picture at or after the place at once, even while paused
        if skip_before > 0.0 {
            queue.retain(|(t, _)| *t + 0.001 >= skip_before);
            if let Some((_, y)) = queue.first() {
                show(Some(to_rgba(y, size, turn)), state(playing, skip_before));
                skip_before = 0.0;
                let (_, y) = queue.remove(0);
                last = Some(y);
            }
            continue;
        }
        let now = clock.now();
        if now >= range.1 {
            ended = true;
            playing = false;
            clock.pause();
            show(None, state(false, range.1));
            continue;
        }
        if let Some((t, _)) = queue.first() {
            if *t <= now {
                // late pictures are dropped rather than shown in a rush
                while queue.len() > 1 && queue[1].0 <= now {
                    queue.remove(0);
                }
                let (t, y) = queue.remove(0);
                show(Some(to_rgba(&y, size, turn)), state(true, t));
                last = Some(y);
            }
        } else if next >= samples.len() {
            ended = true;
            playing = false;
            clock.pause();
            show(None, State { playing: false, position: length as f32, length: length as f32, error: None });
        }
    }
}

/// Starts decoding again from the key frame at or before [to].
fn restart(samples: &[Sample], dec: &mut H264, next: &mut usize, queue: &mut Vec<(f64, Yuv)>, pending: &mut Vec<f64>, to: f64, skip_before: &mut f64) {
    dec.flush();
    queue.clear();
    pending.clear();
    let mut k = 0;
    for (i, s) in samples.iter().enumerate() {
        if s.sync && s.time <= to + 0.001 {
            k = i;
        }
    }
    *next = k;
    *skip_before = to.max(0.0001);
}

/// The picture as RGBA, scaled to fit [size] (never above its own size) and turned upright.
fn to_rgba(y: &Yuv, size: (u32, u32), turn: i32) -> SharedPixelBuffer<Rgba8Pixel> {
    let (sw, sh) = if turn == 90 || turn == 270 { (y.h, y.w) } else { (y.w, y.h) };
    let k = (size.0 as f64 / sw as f64).min(size.1 as f64 / sh as f64).min(1.0);
    let ow = ((sw as f64 * k).round() as usize).max(1);
    let oh = ((sh as f64 * k).round() as usize).max(1);
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(ow as u32, oh as u32);
    let px = buf.make_mut_slice();
    for oy in 0..oh {
        let vy = oy * sh / oh;
        for ox in 0..ow {
            let vx = ox * sw / ow;
            // from the upright picture's (vx, vy) back to the stored picture's (x, yy)
            let (x, yy) = match turn {
                90 => (vy, y.h - 1 - vx),
                180 => (y.w - 1 - vx, y.h - 1 - vy),
                270 => (y.w - 1 - vy, vx),
                _ => (vx, vy),
            };
            let l = y.y[yy * y.ys + x] as f32;
            let u = y.u[(yy / 2) * y.cs + x / 2] as f32 - 128.0;
            let v = y.v[(yy / 2) * y.cs + x / 2] as f32 - 128.0;
            let c = 1.164 * (l - 16.0);
            let r = c + 1.596 * v;
            let g = c - 0.392 * u - 0.813 * v;
            let b = c + 2.017 * u;
            px[oy * ow + ox] = Rgba8Pixel { r: r.clamp(0.0, 255.0) as u8, g: g.clamp(0.0, 255.0) as u8, b: b.clamp(0.0, 255.0) as u8, a: 255 };
        }
    }
    buf
}
