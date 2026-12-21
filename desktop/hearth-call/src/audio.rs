//! Call sound, done by Hearth itself rather than WebRTC's built-in device module.
//!
//! Why: WebRTC's legacy Windows device module (what LiveKit's `PlatformAudio` uses) only offers
//! the sound card a few fixed 16-bit formats, never asks Windows to convert, and cannot switch
//! devices once a call is running. On real Windows machines that gave sped-up "chipmunk" voices,
//! silence on some headsets, and a device picker that did nothing mid-call.
//!
//! Here every device is opened in its own native format (rate, channels, sample type) through
//! cpal (WASAPI shared mode on Windows, ALSA/PulseAudio/PipeWire on Linux), and Hearth converts:
//! - Speakers: every remote voice arrives from WebRTC as 48 kHz mono ([`RATE`]), is queued per
//!   person (so a device clock that runs slightly fast or slow never changes pitch: the queue
//!   absorbs it), mixed, resampled to the device rate and copied to all its channels.
//! - Microphone: the device's audio is mixed down to mono, resampled to 48 kHz, cleaned by
//!   WebRTC's audio processing (echo cancelling against what the speakers just played, noise
//!   suppression, automatic gain, high-pass) and pushed into the published track in 10 ms frames.
//! - Picking another microphone or speaker reopens only that device, at once, also mid-call.
//!
//! The streams live on one thread of their own ("call-audio"), because cpal streams must stay
//! on the thread that made them on some platforms.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use futures::StreamExt;
use livekit::prelude::RemoteAudioTrack;
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::native::NativeAudioSource;
use livekit::webrtc::audio_source::AudioSourceOptions;
use livekit::webrtc::audio_stream::native::NativeAudioStream;
use livekit::webrtc::native::apm::AudioProcessingModule;
use parking_lot::Mutex;
use tokio::task::JoinHandle;

use crate::model::MediaDevice;

/// The rate Hearth works at internally (WebRTC/Opus native).
pub const RATE: u32 = 48_000;
/// 10 ms at [`RATE`], mono.
const FRAME: usize = (RATE / 100) as usize;
/// A voice starts playing once this much is queued (absorbs scheduling jitter).
const PRIME: usize = FRAME * 4;
/// More than this queued means the speaker clock is slower than the sender: trim back to PRIME.
const MAX_QUEUE: usize = FRAME * 20;

// ---------------------------------------------------------------------------- devices

fn host() -> cpal::Host {
    cpal::default_host()
}

/// Linux ALSA lists every plugin and raw card (hw:, plughw:, dmix…); people want the sound
/// server's devices. Windows (WASAPI) lists real endpoints only, so nothing is hidden there.
fn wanted(name: &str) -> bool {
    if cfg!(target_os = "linux") {
        // "default" is already the picker's "System default" row
        matches!(name, "pipewire" | "pulse") || name.starts_with("sysdefault:")
    } else {
        true
    }
}

fn list(devices: Result<impl Iterator<Item = cpal::Device>, cpal::DevicesError>) -> Vec<MediaDevice> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    if let Ok(devices) = devices {
        for d in devices {
            if let Ok(name) = d.name() {
                if wanted(&name) && seen.insert(name.clone()) {
                    let shown = match name.as_str() {
                        "pulse" => "PulseAudio".to_string(),
                        "pipewire" => "PipeWire".to_string(),
                        n => n.strip_prefix("sysdefault:CARD=").map(|c| format!("Sound card {c}")).unwrap_or_else(|| n.to_string()),
                    };
                    out.push(MediaDevice { id: name, name: shown });
                }
            }
        }
    }
    out
}

pub fn microphones() -> Vec<MediaDevice> {
    list(host().input_devices())
}

pub fn speakers() -> Vec<MediaDevice> {
    list(host().output_devices())
}

fn find_input(id: Option<&str>) -> Option<cpal::Device> {
    let h = host();
    if let Some(id) = id {
        if let Ok(mut devs) = h.input_devices() {
            if let Some(d) = devs.find(|d| d.name().ok().as_deref() == Some(id)) {
                return Some(d);
            }
        }
        log::warn!("microphone {id:?} is gone, using the default one");
    }
    h.default_input_device()
}

fn find_output(id: Option<&str>) -> Option<cpal::Device> {
    let h = host();
    if let Some(id) = id {
        if let Ok(mut devs) = h.output_devices() {
            if let Some(d) = devs.find(|d| d.name().ok().as_deref() == Some(id)) {
                return Some(d);
            }
        }
        log::warn!("speaker {id:?} is gone, using the default one");
    }
    h.default_output_device()
}

// ---------------------------------------------------------------------------- resampling

/// Streaming rate converter (4-point cubic). Pitch is preserved exactly: the output advances
/// through the input at `from / to` input samples per output sample.
pub struct Resampler {
    step: f64,
    pos: f64,
    hist: [f32; 4],
    input: VecDeque<f32>,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        Resampler { step: from as f64 / to as f64, pos: 0.0, hist: [0.0; 4], input: VecDeque::new() }
    }

    pub fn passthrough(&self) -> bool {
        self.step == 1.0
    }

    pub fn push(&mut self, samples: &[f32]) {
        self.input.extend(samples.iter().copied());
    }

    /// Input samples still needed before `n` more output samples can be made.
    pub fn needed_for(&self, n: usize) -> usize {
        let want = (self.pos + n as f64 * self.step).ceil() as usize + 1;
        want.saturating_sub(self.input.len())
    }

    /// Makes up to `out.len()` samples from what was pushed; returns how many it made.
    pub fn pull(&mut self, out: &mut [f32]) -> usize {
        if self.passthrough() {
            let n = out.len().min(self.input.len());
            for (o, s) in out.iter_mut().zip(self.input.drain(..n)) {
                *o = s;
            }
            return n;
        }
        let mut made = 0;
        for o in out.iter_mut() {
            while self.pos >= 1.0 {
                let Some(s) = self.input.pop_front() else { return made };
                self.hist = [self.hist[1], self.hist[2], self.hist[3], s];
                self.pos -= 1.0;
            }
            let t = self.pos as f32;
            let [p0, p1, p2, p3] = self.hist;
            // Catmull-Rom between p1 and p2
            *o = p1 + 0.5 * t * (p2 - p0 + t * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + t * (3.0 * (p1 - p2) + p3 - p0)));
            self.pos += self.step;
            made += 1;
        }
        made
    }
}

// ---------------------------------------------------------------------------- mixing

struct Voice {
    identity: String,
    queue: VecDeque<f32>,
    playing: bool,
    added: std::time::Instant,
    heard: bool,
}

#[derive(Default)]
struct Mixer {
    voices: HashMap<String, Voice>,
    muted: HashSet<String>,
    /// What the speakers were given, for the echo canceller (48 kHz mono).
    far: VecDeque<i16>,
}

impl Mixer {
    fn mix_into(&mut self, out: &mut [f32]) {
        out.iter_mut().for_each(|s| *s = 0.0);
        for v in self.voices.values_mut() {
            if !v.playing {
                if v.queue.len() >= PRIME {
                    v.playing = true;
                    if !v.heard {
                        v.heard = true;
                        log::info!("call: first sound from {} {} ms after subscribing", v.identity, v.added.elapsed().as_millis());
                    }
                } else {
                    continue;
                }
            }
            let silenced = self.muted.contains(&v.identity);
            for o in out.iter_mut() {
                match v.queue.pop_front() {
                    Some(s) => {
                        if !silenced {
                            *o += s;
                        }
                    }
                    None => {
                        v.playing = false;
                        break;
                    }
                }
            }
        }
        for o in out.iter_mut() {
            *o = o.clamp(-1.0, 1.0);
        }
        self.far.extend(out.iter().map(|s| (s * 32767.0) as i16));
        let cap = FRAME * 50;
        if self.far.len() > cap {
            let extra = self.far.len() - cap;
            self.far.drain(..extra);
        }
    }
}

// ---------------------------------------------------------------------------- the call's sound

enum Cmd {
    Mic(Option<String>),
    Speaker(Option<String>),
    MicOn(bool),
    Stop,
}

pub type ErrorSink = Arc<dyn Fn(String) + Send + Sync>;

/// One call's microphone and speakers. Dropping it (or [`CallAudio::stop`]) closes both.
pub struct CallAudio {
    cmd: mpsc::Sender<Cmd>,
    mixer: Arc<Mutex<Mixer>>,
    source: NativeAudioSource,
    readers: Mutex<HashMap<String, JoinHandle<()>>>,
    rt: tokio::runtime::Handle,
}

impl CallAudio {
    pub fn start(rt: tokio::runtime::Handle, mic: Option<String>, speaker: Option<String>, mic_on: bool, on_error: ErrorSink) -> CallAudio {
        // Processing (echo cancelling etc.) is done here, before the frames reach WebRTC.
        let source = NativeAudioSource::new(AudioSourceOptions::default(), RATE, 1, 100);
        let mixer = Arc::new(Mutex::new(Mixer::default()));
        let (cmd, rx) = mpsc::channel();
        let (cap_tx, cap_rx) = mpsc::sync_channel::<Vec<f32>>(64);
        {
            let mixer = mixer.clone();
            let on_error = on_error.clone();
            std::thread::Builder::new()
                .name("call-audio".into())
                .spawn(move || device_thread(rx, mic, speaker, mic_on, mixer, cap_tx, on_error))
                .expect("call-audio thread");
        }
        {
            let mixer = mixer.clone();
            let source = source.clone();
            let rt = rt.clone();
            std::thread::Builder::new()
                .name("call-mic".into())
                .spawn(move || mic_thread(cap_rx, mixer, source, rt))
                .expect("call-mic thread");
        }
        CallAudio { cmd, mixer, source, readers: Mutex::new(HashMap::new()), rt }
    }

    /// The microphone track's source.
    pub fn source(&self) -> NativeAudioSource {
        self.source.clone()
    }

    pub fn set_microphone(&self, id: Option<String>) {
        let _ = self.cmd.send(Cmd::Mic(id));
    }

    pub fn set_speaker(&self, id: Option<String>) {
        let _ = self.cmd.send(Cmd::Speaker(id));
    }

    /// Off closes the microphone, so the system's "microphone in use" light goes out too.
    pub fn set_mic_on(&self, on: bool) {
        let _ = self.cmd.send(Cmd::MicOn(on));
    }

    /// Silences (or brings back) one person on this device only.
    pub fn set_muted(&self, identity: &str, muted: bool) {
        let mut m = self.mixer.lock();
        if muted {
            m.muted.insert(identity.to_string());
        } else {
            m.muted.remove(identity);
        }
    }

    /// Starts playing one remote voice (keyed by its track sid).
    pub fn add_voice(&self, sid: String, identity: String, track: RemoteAudioTrack) {
        let mixer = self.mixer.clone();
        let key = sid.clone();
        mixer.lock().voices.insert(key.clone(), Voice { identity, queue: VecDeque::new(), playing: false, added: std::time::Instant::now(), heard: false });
        let handle = self.rt.spawn(async move {
            let mut stream = NativeAudioStream::new(track.rtc_track(), RATE as i32, 1);
            while let Some(frame) = stream.next().await {
                let mut m = mixer.lock();
                let Some(v) = m.voices.get_mut(&key) else { break };
                if frame.num_channels == 1 {
                    v.queue.extend(frame.data.iter().map(|s| *s as f32 / 32768.0));
                } else {
                    let ch = frame.num_channels as usize;
                    v.queue.extend(frame.data.chunks(ch).map(|c| c.iter().map(|s| *s as f32).sum::<f32>() / (ch as f32 * 32768.0)));
                }
                if v.queue.len() > MAX_QUEUE {
                    let extra = v.queue.len() - PRIME;
                    v.queue.drain(..extra);
                }
            }
        });
        if let Some(old) = self.readers.lock().insert(sid, handle) {
            old.abort();
        }
    }

    pub fn remove_voice(&self, sid: &str) {
        if let Some(h) = self.readers.lock().remove(sid) {
            h.abort();
        }
        self.mixer.lock().voices.remove(sid);
    }

    pub fn remove_all_voices(&self) {
        for (_, h) in self.readers.lock().drain() {
            h.abort();
        }
        self.mixer.lock().voices.clear();
    }

    pub fn stop(&self) {
        self.remove_all_voices();
        let _ = self.cmd.send(Cmd::Stop);
    }
}

impl Drop for CallAudio {
    fn drop(&mut self) {
        self.stop();
    }
}

fn device_thread(
    rx: mpsc::Receiver<Cmd>,
    mut mic: Option<String>,
    mut speaker: Option<String>,
    mut mic_on: bool,
    mixer: Arc<Mutex<Mixer>>,
    cap_tx: mpsc::SyncSender<Vec<f32>>,
    on_error: ErrorSink,
) {
    let mut out = open_output(speaker.as_deref(), &mixer, &on_error);
    let mut input = if mic_on { open_input(mic.as_deref(), &cap_tx, &on_error) } else { None };
    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::Speaker(id) => {
                if id != speaker || out.is_none() {
                    speaker = id;
                    drop(out.take());
                    out = open_output(speaker.as_deref(), &mixer, &on_error);
                }
            }
            Cmd::Mic(id) => {
                if id != mic || (mic_on && input.is_none()) {
                    mic = id;
                    drop(input.take());
                    if mic_on {
                        input = open_input(mic.as_deref(), &cap_tx, &on_error);
                    }
                }
            }
            Cmd::MicOn(on) => {
                mic_on = on;
                if on && input.is_none() {
                    input = open_input(mic.as_deref(), &cap_tx, &on_error);
                } else if !on {
                    drop(input.take());
                }
            }
            Cmd::Stop => break,
        }
    }
    drop(input);
    drop(out);
}

fn open_output(id: Option<&str>, mixer: &Arc<Mutex<Mixer>>, on_error: &ErrorSink) -> Option<cpal::Stream> {
    let result = (|| -> Result<cpal::Stream, String> {
        let dev = find_output(id).ok_or("No speakers were found.")?;
        let cfg = dev.default_output_config().map_err(|e| format!("The speakers could not be opened ({e})."))?;
        let rate = cfg.sample_rate().0;
        let channels = cfg.channels() as usize;
        log::info!("call speakers: {:?} at {} Hz, {} ch, {:?}", dev.name().unwrap_or_default(), rate, channels, cfg.sample_format());
        let sc: cpal::StreamConfig = cfg.clone().into();
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => build_output::<f32>(&dev, &sc, rate, channels, mixer.clone(), on_error.clone()),
            cpal::SampleFormat::I16 => build_output::<i16>(&dev, &sc, rate, channels, mixer.clone(), on_error.clone()),
            cpal::SampleFormat::U16 => build_output::<u16>(&dev, &sc, rate, channels, mixer.clone(), on_error.clone()),
            cpal::SampleFormat::I32 => build_output::<i32>(&dev, &sc, rate, channels, mixer.clone(), on_error.clone()),
            f => return Err(format!("The speakers use a sound format Hearth can't play ({f:?}).")),
        }
        .map_err(|e| format!("The speakers could not be opened ({e})."))?;
        stream.play().map_err(|e| format!("The speakers could not be started ({e})."))?;
        Ok(stream)
    })();
    match result {
        Ok(s) => Some(s),
        Err(e) => {
            log::warn!("{e}");
            on_error(e);
            None
        }
    }
}

fn build_output<T>(dev: &cpal::Device, sc: &cpal::StreamConfig, rate: u32, channels: usize, mixer: Arc<Mutex<Mixer>>, on_error: ErrorSink) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let mut rs = Resampler::new(RATE, rate);
    let mut mixed: Vec<f32> = Vec::new();
    let mut mono: Vec<f32> = Vec::new();
    dev.build_output_stream(
        sc,
        move |data: &mut [T], _| {
            let frames = data.len() / channels;
            let need = rs.needed_for(frames);
            if need > 0 {
                mixed.resize(need, 0.0);
                mixer.lock().mix_into(&mut mixed);
                rs.push(&mixed);
            }
            mono.resize(frames, 0.0);
            let made = rs.pull(&mut mono);
            mono[made..].iter_mut().for_each(|s| *s = 0.0);
            for (frame, s) in data.chunks_mut(channels).zip(mono.iter()) {
                let v = T::from_sample(*s);
                frame.iter_mut().for_each(|o| *o = v);
            }
        },
        move |e| {
            log::warn!("speaker stream: {e}");
            if matches!(e, cpal::StreamError::DeviceNotAvailable) {
                on_error("The speakers were disconnected.".into());
            }
        },
        None,
    )
}

fn open_input(id: Option<&str>, cap_tx: &mpsc::SyncSender<Vec<f32>>, on_error: &ErrorSink) -> Option<cpal::Stream> {
    let result = (|| -> Result<cpal::Stream, String> {
        let dev = find_input(id).ok_or("No microphone was found.")?;
        let cfg = dev.default_input_config().map_err(|e| format!("The microphone could not be opened ({e})."))?;
        let rate = cfg.sample_rate().0;
        let channels = cfg.channels() as usize;
        log::info!("call microphone: {:?} at {} Hz, {} ch, {:?}", dev.name().unwrap_or_default(), rate, channels, cfg.sample_format());
        let sc: cpal::StreamConfig = cfg.clone().into();
        let tx = cap_tx.clone();
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => build_input::<f32>(&dev, &sc, rate, channels, tx),
            cpal::SampleFormat::I16 => build_input::<i16>(&dev, &sc, rate, channels, tx),
            cpal::SampleFormat::U16 => build_input::<u16>(&dev, &sc, rate, channels, tx),
            cpal::SampleFormat::I32 => build_input::<i32>(&dev, &sc, rate, channels, tx),
            f => return Err(format!("The microphone uses a sound format Hearth can't read ({f:?}).")),
        }
        .map_err(|e| format!("The microphone could not be opened ({e})."))?;
        stream.play().map_err(|e| format!("The microphone could not be started ({e})."))?;
        Ok(stream)
    })();
    match result {
        Ok(s) => Some(s),
        Err(e) => {
            log::warn!("{e}");
            on_error(e);
            None
        }
    }
}

fn build_input<T>(dev: &cpal::Device, sc: &cpal::StreamConfig, rate: u32, channels: usize, tx: mpsc::SyncSender<Vec<f32>>) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: cpal::SizedSample,
    f32: cpal::FromSample<T>,
{
    use cpal::Sample;
    let mut rs = Resampler::new(rate, RATE);
    let mut mono: Vec<f32> = Vec::new();
    dev.build_input_stream(
        sc,
        move |data: &[T], _| {
            mono.clear();
            mono.extend(data.chunks(channels).map(|c| c.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / channels as f32));
            let block = if rs.passthrough() {
                mono.clone()
            } else {
                rs.push(&mono);
                let mut out = vec![0.0; (mono.len() as f64 / rs.step).ceil() as usize + 2];
                let n = rs.pull(&mut out);
                out.truncate(n);
                out
            };
            let _ = tx.try_send(block);
        },
        |e| log::warn!("microphone stream: {e}"),
        None,
    )
}

/// Cleans the microphone (echo, noise, level) and feeds the published track in 10 ms frames.
fn mic_thread(rx: mpsc::Receiver<Vec<f32>>, mixer: Arc<Mutex<Mixer>>, source: NativeAudioSource, rt: tokio::runtime::Handle) {
    // HEARTH_APM=<aec><agc><highpass><noise> as 1/0 flags, for diagnosing a bad microphone.
    let f = std::env::var("HEARTH_APM").ok().filter(|v| v.len() == 4).unwrap_or("1111".into()).into_bytes();
    let mut apm = AudioProcessingModule::new(f[0] == b'1', f[1] == b'1', f[2] == b'1', f[3] == b'1');
    let _ = apm.set_stream_delay_ms(40);
    let mut pending: VecDeque<f32> = VecDeque::new();
    let mut far = vec![0i16; FRAME];
    let mut near = vec![0i16; FRAME];
    loop {
        let block = match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(b) => b,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Microphone closed (muted): forget the stale echo reference.
                pending.clear();
                mixer.lock().far.clear();
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        pending.extend(block);
        while pending.len() >= FRAME {
            // What the speakers played since the last frame: the echo canceller's reference.
            let played: Vec<i16> = {
                let mut m = mixer.lock();
                let n = m.far.len() / FRAME * FRAME;
                m.far.drain(..n).collect()
            };
            for chunk in played.chunks(FRAME) {
                far.copy_from_slice(chunk);
                let _ = apm.process_reverse_stream(&mut far, RATE as i32, 1);
            }
            for (o, s) in near.iter_mut().zip(pending.drain(..FRAME)) {
                *o = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
            }
            let _ = apm.process_stream(&mut near, RATE as i32, 1);
            let frame = AudioFrame { data: near.clone().into(), sample_rate: RATE, num_channels: 1, samples_per_channel: FRAME as u32 };
            let _ = rt.block_on(source.capture_frame(&frame));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frequency of a sine from its zero crossings.
    fn freq(samples: &[f32], rate: u32) -> f64 {
        let crossings = samples.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        crossings as f64 * rate as f64 / samples.len() as f64
    }

    fn sine(f: f64, rate: u32, n: usize) -> Vec<f32> {
        (0..n).map(|i| (2.0 * std::f64::consts::PI * f * i as f64 / rate as f64).sin() as f32 * 0.5).collect()
    }

    #[test]
    fn resampling_keeps_pitch() {
        for &to in &[44_100u32, 48_000, 96_000, 16_000, 32_000] {
            let input = sine(440.0, RATE, RATE as usize);
            let mut rs = Resampler::new(RATE, to);
            let mut out = Vec::new();
            for chunk in input.chunks(441) {
                rs.push(chunk);
                let mut buf = vec![0.0; 2048];
                let n = rs.pull(&mut buf);
                out.extend_from_slice(&buf[..n]);
            }
            let f = freq(&out, to);
            assert!((f - 440.0).abs() < 3.0, "48k -> {to}: {f} Hz");
            let secs = out.len() as f64 / to as f64;
            assert!((secs - 1.0).abs() < 0.01, "48k -> {to}: {secs} s");
        }
    }

    #[test]
    fn output_path_pulls_exactly_what_it_needs() {
        // The speaker callback asks the mixer for just enough 48 kHz audio for each buffer.
        let to = 44_100;
        let mut rs = Resampler::new(RATE, to);
        let src = sine(440.0, RATE, RATE as usize * 3);
        let mut fed = 0;
        let mut out = Vec::new();
        for _ in 0..200 {
            let frames = 441;
            let need = rs.needed_for(frames);
            rs.push(&src[fed..fed + need]);
            fed += need;
            let mut buf = vec![0.0; frames];
            assert_eq!(rs.pull(&mut buf), frames);
            out.extend(buf);
        }
        let f = freq(&out, to);
        assert!((f - 440.0).abs() < 3.0, "{f} Hz");
        // 2 s of output used ~2 s of input: no speed-up
        assert!((fed as f64 / RATE as f64 - 2.0).abs() < 0.01, "fed {fed}");
    }
}
