//! Voice notes, as on Android: record in the message box (saved as 16 kHz mono WAV, which every Hearth client plays),
//! and play them in the chat with a seek bar and a speed button. Only one plays at a time.
use crate::blob::Blob;
#[cfg(not(target_os = "linux"))]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::io::Cursor;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------- playback

#[derive(Clone, Default, PartialEq)]
pub struct PlayState {
    pub id: String,
    pub playing: bool,
    pub loading: bool,
    pub failed: bool,
    /// seconds
    pub pos: f32,
    pub dur: f32,
    pub speed: f32,
}

enum Cmd {
    /// the bytes, and whether it is a sound file rather than a voice note
    Load(String, Blob, bool),
    Toggle,
    Seek(f32),
    Speed(f32),
}

pub struct Player {
    tx: Mutex<mpsc::Sender<Cmd>>,
    state: Arc<Mutex<PlayState>>,
}

pub fn player() -> &'static Player {
    static P: OnceLock<Player> = OnceLock::new();
    P.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let state = Arc::new(Mutex::new(PlayState { speed: 1.0, ..Default::default() }));
        let st = state.clone();
        std::thread::Builder::new().name("voice-player".into()).spawn(move || run(rx, st)).ok();
        Player { tx: Mutex::new(tx), state }
    })
}

impl Player {
    pub fn state(&self) -> PlayState {
        self.state.lock().unwrap().clone()
    }
    /// Marks a voice note as loading (it is being downloaded); a pending toggle of another one stops that one.
    pub fn loading(&self, id: &str) {
        let speed = self.state().speed;
        self.toggle_off();
        *self.state.lock().unwrap() = PlayState { id: id.to_string(), loading: true, speed, ..Default::default() };
    }
    fn toggle_off(&self) {
        let s = self.state();
        if s.playing {
            self.send(Cmd::Toggle);
        }
    }
    pub fn failed(&self, id: &str) {
        let mut s = self.state.lock().unwrap();
        if s.id == id {
            s.loading = false;
            s.failed = true;
        }
    }
    pub fn load(&self, id: &str, bytes: Blob, file: bool) {
        self.send(Cmd::Load(id.to_string(), bytes, file));
    }
    pub fn toggle(&self) {
        self.send(Cmd::Toggle);
    }
    pub fn seek(&self, fraction: f32) {
        self.send(Cmd::Seek(fraction.clamp(0.0, 1.0)));
    }
    /// 1x, 1.5x, 2x, then back to 1x.
    pub fn next_speed(&self) {
        let s = self.state().speed;
        let n = if s < 1.25 { 1.5 } else if s < 1.75 { 2.0 } else { 1.0 };
        self.send(Cmd::Speed(n));
    }
    fn send(&self, c: Cmd) {
        let _ = self.tx.lock().unwrap().send(c);
    }
}

enum Track {
    /// A voice note, decoded whole.
    Clip { samples: Vec<i16>, channels: u16, rate: u32 },
    /// A sound file, decoded as it plays; it can be any format and an hour long.
    File(Blob),
}

impl Track {
    /// And how long it is in seconds.
    fn clip(bytes: &Blob) -> Option<(Track, f32)> {
        use rodio::Source;
        if bytes.len() > 100 << 20 {
            return None; // it would fill the memory
        }
        let d = rodio::Decoder::new(Cursor::new(bytes.to_vec())).ok()?;
        let (channels, rate) = (d.channels().max(1), d.sample_rate());
        let samples: Vec<i16> = d.collect();
        let dur = samples.len() as f32 / channels as f32 / rate.max(1) as f32;
        (!samples.is_empty() && rate > 0).then_some((Track::Clip { samples, channels, rate }, dur))
    }
    fn file(bytes: &Blob) -> Option<(Track, f32)> {
        let (_, dur) = crate::video::sound(bytes.clone(), 0.0).map_err(|e| log::warn!("sound file: {e}")).ok()?;
        Some((Track::File(bytes.clone()), dur as f32))
    }
    /// Plays it from `off` seconds.
    fn play(&self, off: f32, speed: f32) -> Option<crate::out::Playing> {
        match self {
            Track::Clip { samples, channels, rate } => {
                let ch = *channels as usize;
                let idx = ((off.max(0.0) * *rate as f32) as usize * ch).min(samples.len());
                crate::out::play(rodio::buffer::SamplesBuffer::new(*channels, *rate, samples[idx..].to_vec()), 1.0, speed)
            }
            Track::File(bytes) => crate::out::play(crate::video::sound(bytes.clone(), off as f64).ok()?.0, 1.0, speed),
        }
    }
}

fn run(rx: mpsc::Receiver<Cmd>, state: Arc<Mutex<PlayState>>) {
    let mut track: Option<Track> = None;
    let mut sink: Option<crate::out::Playing> = None;
    let mut base = 0f32;
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Cmd::Load(id, bytes, file)) => {
                if let Some(s) = sink.take() {
                    s.stop();
                }
                let decoded = if file { Track::file(&bytes).or_else(|| Track::clip(&bytes)) } else { Track::clip(&bytes).or_else(|| Track::file(&bytes)) };
                let mut st = state.lock().unwrap();
                if st.id != id {
                    continue; // another one was asked for meanwhile
                }
                st.loading = false;
                match decoded {
                    Some((t, dur)) => {
                        st.dur = dur;
                        st.pos = 0.0;
                        base = 0.0;
                        sink = t.play(0.0, st.speed);
                        st.playing = sink.is_some();
                        st.failed = sink.is_none();
                        track = Some(t);
                    }
                    None => {
                        st.failed = true;
                        track = None;
                    }
                }
            }
            Ok(Cmd::Toggle) => {
                let mut st = state.lock().unwrap();
                if st.playing {
                    if let Some(s) = &sink {
                        s.pause();
                    }
                    st.playing = false;
                } else if let Some(t) = &track {
                    match &sink {
                        Some(s) if !s.empty() => s.play(),
                        _ => {
                            base = if st.pos >= st.dur - 0.05 { 0.0 } else { st.pos };
                            sink = t.play(base, st.speed);
                        }
                    }
                    st.playing = sink.is_some();
                }
            }
            Ok(Cmd::Seek(f)) => {
                let mut st = state.lock().unwrap();
                if let Some(t) = &track {
                    let off = f * st.dur;
                    if let Some(s) = sink.take() {
                        s.stop();
                    }
                    base = off;
                    st.pos = off;
                    if st.playing {
                        sink = t.play(off, st.speed);
                    }
                }
            }
            Ok(Cmd::Speed(v)) => {
                let mut st = state.lock().unwrap();
                st.speed = v;
                if let Some(s) = &sink {
                    s.set_speed(v);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        let mut st = state.lock().unwrap();
        if st.playing {
            if let Some(s) = &sink {
                if s.empty() {
                    st.playing = false;
                    st.pos = 0.0;
                    sink = None;
                } else {
                    st.pos = base + s.get_pos().as_secs_f32();
                    if matches!(track, Some(Track::File(_))) {
                        st.dur = st.dur.max(st.pos); // some files don't know how long they are
                    } else {
                        st.pos = st.pos.min(st.dur);
                    }
                }
            }
        }
    }
}

/// m:ss
pub fn clock(secs: f32) -> String {
    let s = secs.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The length before it has been played, from the size: Android records AAC at 64 kbit/s, this app WAV at 16 kHz.
pub fn guess_secs(size: i64, mime: &str) -> f32 {
    if size <= 0 {
        0.0
    } else if mime.contains("aac") || mime.contains("mp4") || mime.contains("m4a") {
        size as f32 * 8.0 / 64_000.0
    } else if mime.contains("wav") {
        (size - 44).max(0) as f32 / 32_000.0
    } else {
        0.0
    }
}

// ---------------------------------------------------------------- recording

pub struct Recorder {
    #[cfg(not(target_os = "linux"))]
    stop: mpsc::Sender<()>,
    #[cfg(target_os = "linux")]
    mic: hearth_call::MicRecording,
    data: Arc<Mutex<Vec<f32>>>,
    rate: u32,
    peak: Arc<AtomicU32>,
    pub started: Instant,
}

const OUT_RATE: u32 = 16_000;

impl Recorder {
    /// Opens the microphone chosen for calls, the way calls open it, and starts recording.
    #[cfg(target_os = "linux")]
    pub fn start(mic: Option<String>) -> Result<Recorder, String> {
        let data = Arc::new(Mutex::new(Vec::<f32>::new()));
        let peak = Arc::new(AtomicU32::new(0));
        let (d, p) = (data.clone(), peak.clone());
        let mic = hearth_call::MicRecording::start(mic, move |s| store(s.iter().copied(), &d, &p))?;
        Ok(Recorder { mic, data, rate: hearth_call::RATE, peak, started: Instant::now() })
    }

    /// Opens the microphone chosen for calls while it is plugged in, otherwise the default one, and starts recording.
    #[cfg(not(target_os = "linux"))]
    pub fn start(mic: Option<String>) -> Result<Recorder, String> {
        let data = Arc::new(Mutex::new(Vec::<f32>::new()));
        let peak = Arc::new(AtomicU32::new(0));
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let (d, p) = (data.clone(), peak.clone());
        std::thread::Builder::new()
            .name("voice-recorder".into())
            .spawn(move || {
                let made = (|| -> Result<(cpal::Stream, u32), String> {
                    let host = cpal::default_host();
                    let dev = mic
                        .and_then(|id| host.input_devices().ok()?.find(|d| d.name().ok().as_deref() == Some(id.as_str())))
                        .or_else(|| host.default_input_device())
                        .ok_or("no microphone")?;
                    let cfg = dev.default_input_config().map_err(|e| e.to_string())?;
                    let ch = cfg.channels() as usize;
                    let rate = cfg.sample_rate().0;
                    let sc: cpal::StreamConfig = cfg.clone().into();
                    let stream = match cfg.sample_format() {
                        cpal::SampleFormat::F32 => build::<f32>(&dev, &sc, ch, d, p),
                        cpal::SampleFormat::I16 => build::<i16>(&dev, &sc, ch, d, p),
                        cpal::SampleFormat::U16 => build::<u16>(&dev, &sc, ch, d, p),
                        cpal::SampleFormat::I32 => build::<i32>(&dev, &sc, ch, d, p),
                        f => return Err(format!("unsupported microphone format {f:?}")),
                    }
                    .map_err(|e| e.to_string())?;
                    stream.play().map_err(|e| e.to_string())?;
                    Ok((stream, rate))
                })();
                match made {
                    Ok((stream, rate)) => {
                        let _ = ready_tx.send(Ok(rate));
                        let _ = stop_rx.recv();
                        drop(stream);
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let rate = ready_rx.recv_timeout(Duration::from_secs(5)).map_err(|_| "the microphone did not answer".to_string())??;
        Ok(Recorder { stop: stop_tx, data, rate, peak, started: Instant::now() })
    }

    /// The loudest level since the last call, 0..1.
    pub fn take_level(&self) -> f32 {
        f32::from_bits(self.peak.swap(0, Ordering::Relaxed)).clamp(0.0, 1.0)
    }

    pub fn cancel(self) {
        #[cfg(not(target_os = "linux"))]
        let _ = self.stop.send(());
    }

    /// Stops and returns the recording as WAV bytes (None when it is too short to send).
    pub fn finish(self) -> Option<Vec<u8>> {
        #[cfg(not(target_os = "linux"))]
        let _ = self.stop.send(());
        #[cfg(target_os = "linux")]
        drop(self.mic);
        std::thread::sleep(Duration::from_millis(60));
        let src = std::mem::take(&mut *self.data.lock().unwrap());
        if src.len() < (self.rate as usize) / 2 {
            return None;
        }
        let ratio = self.rate as f64 / OUT_RATE as f64;
        let n = (src.len() as f64 / ratio) as usize;
        let spec = hound::WavSpec { channels: 1, sample_rate: OUT_RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut buf = Cursor::new(Vec::new());
        {
            let mut w = hound::WavWriter::new(&mut buf, spec).ok()?;
            for i in 0..n {
                // average the source samples this output sample covers (a simple low-pass for the downsampling)
                let a = (i as f64 * ratio) as usize;
                let b = (((i + 1) as f64 * ratio) as usize).clamp(a + 1, src.len());
                let v = src[a..b].iter().sum::<f32>() / (b - a) as f32;
                w.write_sample((v.clamp(-1.0, 1.0) * 32767.0) as i16).ok()?;
            }
            w.finalize().ok()?;
        }
        Some(buf.into_inner())
    }
}

/// Adds mono samples to the recording and keeps the loudest for the level bars.
fn store(samples: impl Iterator<Item = f32>, data: &Mutex<Vec<f32>>, peak: &AtomicU32) {
    let mut out = data.lock().unwrap();
    let mut top = f32::from_bits(peak.load(Ordering::Relaxed));
    for v in samples {
        top = top.max(v.abs() * 3.0);
        out.push(v);
    }
    peak.store(top.to_bits(), Ordering::Relaxed);
}

#[cfg(not(target_os = "linux"))]
fn build<T>(dev: &cpal::Device, sc: &cpal::StreamConfig, ch: usize, data: Arc<Mutex<Vec<f32>>>, peak: Arc<AtomicU32>) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: cpal::SizedSample,
    f32: cpal::FromSample<T>,
{
    use cpal::Sample;
    dev.build_input_stream(
        sc,
        move |d: &[T], _| {
            store(d.chunks(ch.max(1)).map(|f| f.iter().map(|s| s.to_sample::<f32>()).sum::<f32>() / f.len() as f32), &data, &peak);
        },
        |e| log::warn!("microphone: {e}"),
        None,
    )
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    fn decode(bytes: Vec<u8>) -> (u16, u32, usize) {
        use rodio::Source;
        let d = rodio::Decoder::new(Cursor::new(bytes)).expect("decodes");
        let (c, r) = (d.channels(), d.sample_rate());
        (c, r, d.count())
    }

    /// Sound files of every kind people send: set HEARTH_SOUNDS to a folder of them, each about 3 seconds long.
    #[test]
    fn every_sound() {
        let Ok(dir) = std::env::var("HEARTH_SOUNDS") else { return };
        let mut seen = 0;
        for f in std::fs::read_dir(dir).unwrap().flatten() {
            let name = f.file_name().to_string_lossy().to_string();
            let bytes = crate::blob::Blob::read(&f.path()).unwrap();
            let (s, length) = crate::video::sound(bytes.clone(), 0.0).unwrap_or_else(|e| panic!("{name}: {e}"));
            let all: Vec<i16> = s.collect();
            let secs = all.len() as f64 / 96_000.0;
            assert!((secs - 3.0).abs() < 0.2 && (length - 3.0).abs() < 0.4, "{name}: {secs} s, says {length}");
            assert!(all.iter().any(|s| s.unsigned_abs() > 1000), "{name} is silent");
            let rest = crate::video::sound(bytes, 2.0).unwrap().0.count() as f64 / 96_000.0;
            assert!((rest - 1.0).abs() < 0.3, "{name}: {rest} s left from 2 s on");
            seen += 1;
        }
        assert!(seen > 0);
    }

    #[test]
    fn plays_our_wav() {
        let spec = hound::WavSpec { channels: 1, sample_rate: super::OUT_RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut buf = Cursor::new(Vec::new());
        let mut w = hound::WavWriter::new(&mut buf, spec).unwrap();
        for i in 0..16_000 {
            w.write_sample(((i as f32 * 0.05).sin() * 8000.0) as i16).unwrap();
        }
        w.finalize().unwrap();
        assert_eq!(decode(buf.into_inner()), (1, 16_000, 16_000));
    }

    /// An Android voice note (AAC in ADTS frames): set HLM_TEST_AAC to such a file.
    #[test]
    fn plays_android_aac() {
        let Ok(p) = std::env::var("HLM_TEST_AAC") else { return };
        let (c, r, n) = decode(std::fs::read(p).unwrap());
        assert!(c >= 1 && r > 0 && n > r as usize / 2, "{c} {r} {n}");
    }
}
