//! Voice notes, as on Android: record in the message box (saved as 16 kHz mono WAV, which every Hearth client plays),
//! and play them in the chat with a seek bar and a speed button. Only one plays at a time.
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
    Load(String, Vec<u8>),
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
    pub fn load(&self, id: &str, bytes: Vec<u8>) {
        self.send(Cmd::Load(id.to_string(), bytes));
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

struct Track {
    samples: Arc<Vec<i16>>,
    channels: u16,
    rate: u32,
}

/// The speakers, as rodio opens them.
struct Speakers(Option<(rodio::OutputStream, rodio::OutputStreamHandle)>);

impl Speakers {
    fn open() -> Speakers {
        Speakers(rodio::OutputStream::try_default().map_err(|e| log::warn!("no audio output: {e}")).ok())
    }
}

/// A voice note being played, and on Linux the sound server's stream it plays through.
struct Live {
    sink: rodio::Sink,
    #[cfg(target_os = "linux")]
    _server: Option<hearth_call::Playback>,
}

impl std::ops::Deref for Live {
    type Target = rodio::Sink;
    fn deref(&self) -> &rodio::Sink {
        &self.sink
    }
}

impl Live {
    #[cfg(not(target_os = "linux"))]
    fn new(out: &std::cell::OnceCell<Speakers>) -> Option<Live> {
        let (_, h) = out.get_or_init(Speakers::open).0.as_ref()?;
        Some(Live { sink: rodio::Sink::try_new(h).ok()? })
    }

    /// Straight to the sound server; rodio (ALSA) only where there is none.
    #[cfg(target_os = "linux")]
    fn new(out: &std::cell::OnceCell<Speakers>) -> Option<Live> {
        let (sink, queue) = rodio::Sink::new_idle();
        let mut samples = rodio::source::UniformSourceIterator::<_, f32>::new(queue, 1, hearth_call::RATE);
        if let Some(p) = hearth_call::Playback::start(move |out| out.iter_mut().for_each(|o| *o = samples.next().unwrap_or(0.0).clamp(-1.0, 1.0))) {
            return Some(Live { sink, _server: Some(p) });
        }
        let (_, h) = out.get_or_init(Speakers::open).0.as_ref()?;
        Some(Live { sink: rodio::Sink::try_new(h).ok()?, _server: None })
    }
}

fn run(rx: mpsc::Receiver<Cmd>, state: Arc<Mutex<PlayState>>) {
    let out = std::cell::OnceCell::new();
    if cfg!(not(target_os = "linux")) {
        out.get_or_init(Speakers::open);
    }
    let mut track: Option<Track> = None;
    let mut sink: Option<Live> = None;
    #[cfg(target_os = "linux")]
    let mut quiet_since: Option<Instant> = None;
    let mut base = 0f32;
    let start_at = |track: &Track, off: f32, speed: f32| -> Option<Live> {
        let s = Live::new(&out)?;
        let ch = track.channels.max(1) as usize;
        let idx = ((off.max(0.0) * track.rate as f32) as usize * ch).min(track.samples.len());
        let idx = idx - idx % ch;
        s.append(rodio::buffer::SamplesBuffer::new(track.channels, track.rate, track.samples[idx..].to_vec()));
        s.set_speed(speed);
        Some(s)
    };
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Cmd::Load(id, bytes)) => {
                if let Some(s) = sink.take() {
                    s.stop();
                }
                let decoded = rodio::Decoder::new(Cursor::new(bytes)).ok().map(|d| {
                    use rodio::Source;
                    let (channels, rate) = (d.channels(), d.sample_rate());
                    let samples: Vec<i16> = d.collect();
                    Track { samples: Arc::new(samples), channels, rate }
                });
                let mut st = state.lock().unwrap();
                if st.id != id {
                    continue; // another one was asked for meanwhile
                }
                st.loading = false;
                match decoded {
                    Some(t) if !t.samples.is_empty() && t.rate > 0 => {
                        st.dur = t.samples.len() as f32 / t.channels.max(1) as f32 / t.rate as f32;
                        st.pos = 0.0;
                        base = 0.0;
                        sink = start_at(&t, 0.0, st.speed);
                        st.playing = sink.is_some();
                        st.failed = sink.is_none();
                        track = Some(t);
                    }
                    _ => {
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
                            sink = start_at(t, base, st.speed);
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
                        sink = start_at(t, off, st.speed);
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
                    #[cfg(not(target_os = "linux"))]
                    {
                        sink = None;
                    }
                } else {
                    st.pos = (base + s.get_pos().as_secs_f32()).min(st.dur);
                }
            }
        }
        // Closed a moment after it falls quiet: the server still has the last tenth of a second to play, and an
        // open stream would keep the sound card awake.
        #[cfg(target_os = "linux")]
        if st.playing || sink.is_none() {
            quiet_since = None;
        } else if quiet_since.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(1) {
            sink = None;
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

    /// Opens the default microphone and starts recording.
    #[cfg(not(target_os = "linux"))]
    pub fn start(_: Option<String>) -> Result<Recorder, String> {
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
                    let dev = host.default_input_device().ok_or("no microphone")?;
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
