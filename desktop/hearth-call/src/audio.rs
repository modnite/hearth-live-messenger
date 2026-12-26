//! Call sound, done by Hearth itself rather than WebRTC's built-in device module.
//!
//! Why: WebRTC's legacy Windows device module (what LiveKit's `PlatformAudio` uses) only offers
//! the sound card a few fixed 16-bit formats, never asks Windows to convert, and cannot switch
//! devices once a call is running. On real Windows machines that gave sped-up "chipmunk" voices,
//! silence on some headsets, and a device picker that did nothing mid-call.
//!
//! Here every device is opened in its own native format (rate, channels, sample type) through
//! cpal (WASAPI shared mode on Windows, ALSA on a Linux without a sound server), and Hearth
//! converts. With a sound server (PulseAudio or PipeWire, so nearly every Linux) `pulse` talks
//! to it directly in Hearth's own format and the server converts:
//! - Speakers: every remote voice arrives from WebRTC as 48 kHz mono ([`RATE`]), is queued per
//!   person (so a device clock that runs slightly fast or slow never changes pitch: the queue
//!   absorbs it), mixed, resampled to the device rate and copied to all its channels.
//! - Microphone: the device's audio is mixed down to mono, resampled to 48 kHz, cleaned by
//!   WebRTC's audio processing (echo cancelling against what the speakers just played, noise
//!   suppression, automatic gain, high-pass) and pushed into the published track in 10 ms frames.
//!   Both sides carry the moment they are played or recorded (`echo`), so late threads don't let echo through.
//! - Picking another microphone or speaker reopens only that device, at once, also mid-call.
//! - A device that runs at another rate than it says is noticed and converted right (`truerate`).
//! - A device that is unplugged mid-call is replaced by the system's default, and used again once it is back.
//! - Earbuds or a headset connected mid-call take over (`route` decides).
//!
//! The streams live on one thread of their own ("call-audio"), because cpal streams must stay
//! on the thread that made them on some platforms.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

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

use crate::echo::{self, Guard, Place, Played, Queue, PERIOD};
use crate::model::{Devices, MediaDevice};
#[cfg(target_os = "linux")]
use crate::pulse::{self, Pulse};
use crate::route::{Device, Router};
use crate::truerate::TrueRate;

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

/// Linux without a sound server: ALSA lists every plugin and raw card (hw:, plughw:, dmix…);
/// people want one row per card. Windows (WASAPI) lists real endpoints only, so nothing is
/// hidden there.
fn wanted(name: &str) -> bool {
    if cfg!(target_os = "linux") {
        // "default" is already the picker's "System default" row
        matches!(name, "pipewire" | "pulse") || name.starts_with("sysdefault:")
    } else {
        true
    }
}

/// The card's readable name ("HDA Intel PCH") for ALSA's short id ("PCH").
fn card_name(id: &str) -> String {
    let cards = std::fs::read_to_string("/proc/asound/cards").unwrap_or_default();
    card_name_in(&cards, id).unwrap_or_else(|| format!("Sound card {id}"))
}

/// Lines look like ` 0 [PCH            ]: HDA-Intel - HDA Intel PCH`.
fn card_name_in(cards: &str, id: &str) -> Option<String> {
    cards.lines().find_map(|l| {
        let (short, rest) = l.split_once('[')?.1.split_once(']')?;
        let name = rest.split_once(" - ")?.1.trim();
        (short.trim() == id && !name.is_empty()).then(|| name.to_string())
    })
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
                        n => n.strip_prefix("sysdefault:CARD=").map(|c| card_name(c.split(',').next().unwrap_or(c))).unwrap_or_else(|| n.to_string()),
                    };
                    out.push(MediaDevice { id: name, name: shown });
                }
            }
        }
    }
    out
}

/// What the pickers show.
fn shown(devices: &[Device]) -> Vec<MediaDevice> {
    devices.iter().filter(|d| d.plugged).map(|d| MediaDevice { id: d.id.clone(), name: d.name.clone() }).collect()
}

/// Tells the call window when the devices, or those in use, are no longer the ones it knows.
struct Teller {
    last: Option<Devices>,
    tell: DeviceSink,
}

impl Teller {
    fn tell(&mut self, router: &Router, mics: &[Device], speakers: &[Device]) {
        let id = |d: Option<&Device>| d.map(|d| d.id.clone());
        let now = Devices { mics: shown(mics), speakers: shown(speakers), mic: id(router.mic(mics)), speaker: id(router.speaker(speakers)) };
        if self.last.as_ref() != Some(&now) {
            self.last = Some(now.clone());
            (self.tell)(now);
        }
    }
}

pub fn microphones() -> Vec<MediaDevice> {
    #[cfg(target_os = "linux")]
    if let Some(p) = Pulse::connect(|| {}) {
        return shown(&p.microphones());
    }
    list(host().input_devices())
}

pub fn speakers() -> Vec<MediaDevice> {
    #[cfg(target_os = "linux")]
    if let Some(p) = Pulse::connect(|| {}) {
        return shown(&p.speakers());
    }
    list(host().output_devices())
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

    /// The rates turned out to be others; what is waiting stays.
    fn change(&mut self, from: u32, to: u32) {
        self.step = from as f64 / to as f64;
    }

    pub fn passthrough(&self) -> bool {
        self.step == 1.0
    }

    pub fn push(&mut self, samples: &[f32]) {
        self.input.extend(samples.iter().copied());
    }

    /// Everything that can be made once `samples` are added.
    fn convert(&mut self, samples: &[f32]) -> Vec<f32> {
        self.push(samples);
        let mut out = vec![0.0; (self.input.len() as f64 / self.step).ceil() as usize + 2];
        let made = self.pull(&mut out);
        out.truncate(made);
        out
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
    far: Played,
}

impl Mixer {
    /// `at`: when the first sample will be played ([`echo::now`]).
    fn mix_into(&mut self, out: &mut [f32], at: i64) {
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
        self.far.put(at, out.iter().map(|s| (s * 32767.0) as i16));
    }
}

/// Sound from the microphone (48 kHz mono) and when its first sample was recorded ([`echo::now`]).
struct Recorded {
    at: i64,
    sound: Vec<f32>,
    came: Instant,
}

impl Recorded {
    fn new(at: i64, sound: Vec<f32>) -> Recorded {
        Recorded { at, sound, came: Instant::now() }
    }
}

/// Sound that waited this long is too late for a call.
const STALE: Duration = Duration::from_millis(150);

/// The sound to send next. What piled up while the computer was busy is left out: it goes out no faster than it comes in,
/// so the call would stay that much late for good.
fn next_fresh(rx: &mpsc::Receiver<Recorded>, wait: Duration) -> Result<Recorded, mpsc::RecvTimeoutError> {
    let mut block = rx.recv_timeout(wait)?;
    if block.came.elapsed() > STALE {
        let first = block.at;
        while let Ok(newer) = rx.try_recv() {
            block = newer;
        }
        log::info!("call microphone: {} ms left out to catch up (the computer was busy)", (block.at - first) * 1000 / RATE as i64);
    }
    Ok(block)
}

// ---------------------------------------------------------------------------- the call's sound

enum Cmd {
    Mic(Option<String>),
    Speaker(Option<String>),
    MicOn(bool),
    /// The sound server says a device came or went, or that it is going away itself.
    #[cfg(target_os = "linux")]
    Devices,
    Stop,
}

pub type ErrorSink = Arc<dyn Fn(String) + Send + Sync>;
pub type DeviceSink = Arc<dyn Fn(Devices) + Send + Sync>;

/// One call's microphone and speakers. Dropping it (or [`CallAudio::stop`]) closes both.
pub struct CallAudio {
    cmd: mpsc::Sender<Cmd>,
    mixer: Arc<Mutex<Mixer>>,
    source: NativeAudioSource,
    readers: Mutex<HashMap<String, JoinHandle<()>>>,
    rt: tokio::runtime::Handle,
    less_noise: Arc<AtomicBool>,
}

impl CallAudio {
    pub fn start(rt: tokio::runtime::Handle, mic: Option<String>, speaker: Option<String>, mic_on: bool, less_noise: bool, on_error: ErrorSink, on_devices: DeviceSink) -> CallAudio {
        let less_noise = Arc::new(AtomicBool::new(less_noise));
        // Processing (echo cancelling etc.) is done here, before the frames reach WebRTC.
        let source = NativeAudioSource::new(AudioSourceOptions::default(), RATE, 1, 100);
        let mixer = Arc::new(Mutex::new(Mixer::default()));
        let (cmd, rx) = mpsc::channel();
        let (cap_tx, cap_rx) = mpsc::sync_channel::<Recorded>(64);
        {
            let mixer = mixer.clone();
            let on_error = on_error.clone();
            #[cfg(target_os = "linux")]
            let again = cmd.clone();
            std::thread::Builder::new()
                .name("call-audio".into())
                .spawn(move || {
                    // A sound server is asked first; ALSA through cpal is for systems without one.
                    #[cfg(target_os = "linux")]
                    if let Some(server) = Pulse::connect(changed(&again)) {
                        return server_thread(rx, again, server, Router::new(mic, speaker), mic_on, mixer, cap_tx, on_error, on_devices);
                    }
                    device_thread(rx, mic, speaker, mic_on, mixer, cap_tx, on_error, on_devices)
                })
                .expect("call-audio thread");
        }
        {
            let mixer = mixer.clone();
            let source = source.clone();
            let rt = rt.clone();
            let less_noise = less_noise.clone();
            std::thread::Builder::new()
                .name("call-mic".into())
                .spawn(move || mic_thread(cap_rx, mixer, source, rt, less_noise))
                .expect("call-mic thread");
        }
        CallAudio { cmd, mixer, source, readers: Mutex::new(HashMap::new()), rt, less_noise }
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

    /// Whether background noise is taken out of the microphone.
    pub fn set_less_noise(&self, on: bool) {
        self.less_noise.store(on, Ordering::Relaxed);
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

/// How often the open devices are looked at.
const CHECK: Duration = Duration::from_secs(1);
/// A device that plays or records asks for sound many times a second. This long without any means it is gone.
const PATIENCE: Duration = Duration::from_secs(5);
const MAX_PATIENCE: Duration = Duration::from_secs(60);

/// What an open stream tells the device thread: that it is still running, or that its device went away.
#[derive(Clone, Default)]
struct Beat {
    count: Arc<AtomicU64>,
    lost: Arc<AtomicBool>,
}

impl Beat {
    fn tick(&self) {
        self.count.fetch_add(1, Ordering::Relaxed);
    }

    fn failed(&self, what: &str, e: &cpal::StreamError) {
        // ALSA reports every small hiccup here as well; those streams keep running, and one that does not
        // stops ticking, so only a device that is truly gone counts at once.
        let gone = matches!(e, cpal::StreamError::DeviceNotAvailable) || cfg!(not(target_os = "linux"));
        if gone && !self.lost.swap(true, Ordering::Relaxed) {
            log::warn!("{what} stream stopped: {e}");
        }
    }
}

/// Decides when a stream has stopped by itself. A device that never made a sound is given longer each time, so
/// one that just stays quiet is not opened again and again.
struct Watch {
    patience: Duration,
    count: u64,
    since: Instant,
}

impl Watch {
    fn new(now: Instant) -> Watch {
        Watch { patience: PATIENCE, count: 0, since: now }
    }

    /// A stream was just opened: its count starts at nothing again.
    fn opened(&mut self, now: Instant) {
        self.count = 0;
        self.since = now;
    }

    fn stopped(&mut self, count: u64, now: Instant) -> bool {
        if count != self.count {
            self.count = count;
            self.since = now;
            self.patience = PATIENCE;
            return false;
        }
        if now.duration_since(self.since) < self.patience {
            return false;
        }
        if count == 0 {
            self.patience = (self.patience * 2).min(MAX_PATIENCE);
        }
        true
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Speaker,
    Mic,
}

impl Side {
    fn name(self) -> &'static str {
        if self == Side::Speaker { "speakers" } else { "microphone" }
    }

    fn default_device(self) -> Option<cpal::Device> {
        if self == Side::Speaker { host().default_output_device() } else { host().default_input_device() }
    }

    fn find(self, id: &str) -> Option<cpal::Device> {
        let named = |d: &cpal::Device| d.name().ok().as_deref() == Some(id);
        if self == Side::Speaker {
            host().output_devices().ok()?.find(named)
        } else {
            host().input_devices().ok()?.find(named)
        }
    }

    /// The device that should be in use now: the picked one while it is plugged in, otherwise the system's default.
    fn target(self, wanted: Option<&str>) -> Option<cpal::Device> {
        wanted.and_then(|id| self.find(id)).or_else(|| self.default_device())
    }
}

/// The speakers or the microphone of a call: keeps one of them open for as long as it is wanted. A device that is
/// unplugged is replaced by the system's default, and used again once it is back.
struct Line {
    side: Side,
    wanted: Option<String>,
    on: bool,
    stream: Option<cpal::Stream>,
    /// The device `target` named when the stream was opened.
    target: Option<String>,
    beat: Beat,
    watch: Watch,
    checks: u32,
    /// The person was told that nothing could be opened; said once, not on every try.
    told: bool,
    /// The default plays or records because the wanted device would not open. A Bluetooth headset often needs a
    /// moment after it connects, so it is tried again a few times.
    stand_in: bool,
    tries: u32,
    open: Box<dyn Fn(&cpal::Device, Beat) -> Result<cpal::Stream, String>>,
    on_error: ErrorSink,
}

impl Line {
    fn pick(&mut self, id: Option<String>) {
        if id != self.wanted || self.stream.is_none() {
            self.told = false;
            self.tries = 0;
            self.wanted = id;
            self.reopen();
        }
    }

    /// Like `pick`, when the device to use changed by itself.
    #[cfg(windows)]
    fn aim(&mut self, id: Option<String>, default: &Option<String>) {
        // "the default" and its own name are the same device: no need to interrupt the sound
        let same = self.target.is_some() && self.target == *id.as_ref().map_or(default, |_| &id);
        if id != self.wanted {
            self.wanted = id;
            self.tries = 0;
            if self.on && !same {
                self.reopen();
            }
        }
    }

    fn set_on(&mut self, on: bool) {
        self.on = on;
        self.told = false;
        if !on {
            self.stream = None;
        } else if self.stream.is_none() {
            self.reopen();
        }
    }

    fn reopen(&mut self) {
        self.stream = None;
        self.stand_in = false;
        if !self.on {
            return;
        }
        let first = self.side.target(self.wanted.as_deref());
        self.target = first.as_ref().and_then(|d| d.name().ok());
        if self.wanted.is_some() && self.target != self.wanted {
            log::warn!("{}: {:?} is gone, using the default", self.side.name(), self.wanted);
        }
        let mut result = match &first {
            Some(d) => self.try_open(d),
            None if self.side == Side::Speaker => Err("No speakers were found.".into()),
            None => Err("No microphone was found.".into()),
        };
        if let (Err(e), true) = (&result, self.wanted.is_some()) {
            // the picked device is there but will not open: better the default one than nothing
            log::warn!("{e}");
            if let Some(d) = self.side.default_device().filter(|d| d.name().ok() != self.target) {
                result = self.try_open(&d);
                self.stand_in = result.is_ok();
            }
        }
        match result {
            Ok(s) => {
                self.stream = Some(s);
                self.told = false;
                self.watch.opened(Instant::now());
            }
            Err(e) => {
                if !self.told {
                    self.told = true;
                    log::warn!("{e}");
                    (self.on_error)(e);
                }
            }
        }
    }

    fn try_open(&mut self, d: &cpal::Device) -> Result<cpal::Stream, String> {
        self.beat = Beat::default();
        (self.open)(d, self.beat.clone())
    }

    /// Once a second: opens the device again when it stopped, and moves to another when that is the one to use now.
    fn check(&mut self) {
        if !self.on {
            return;
        }
        self.checks = self.checks.wrapping_add(1);
        if self.stream.is_none() {
            if self.checks % 2 == 0 {
                self.reopen();
            }
            return;
        }
        if self.beat.lost.load(Ordering::Relaxed) || self.watch.stopped(self.beat.count.load(Ordering::Relaxed), Instant::now()) {
            log::warn!("call {}: stopped, opening again", self.side.name());
            self.reopen();
            return;
        }
        if self.stand_in && self.tries < 3 && self.checks % 3 == 0 {
            self.tries += 1;
            self.reopen();
            return;
        }
        // The system's default may have changed, or the picked device may be back. On Linux the sound server moves
        // the default itself, and listing the devices is slow, so only a picked device that is missing is looked for.
        let due = if cfg!(target_os = "linux") {
            self.wanted.is_some() && self.target != self.wanted && self.checks % 10 == 0
        } else {
            // `Follow` brings a picked device back; what is left is a default that changed
            self.wanted.is_none() && self.checks % 2 == 0
        };
        if due {
            let now = self.side.target(self.wanted.as_deref()).and_then(|d| d.name().ok());
            if now.is_some() && now != self.target {
                log::info!("call {}: moving to {now:?}", self.side.name());
                self.reopen();
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn device_thread(
    rx: mpsc::Receiver<Cmd>,
    mic: Option<String>,
    speaker: Option<String>,
    mic_on: bool,
    mixer: Arc<Mutex<Mixer>>,
    cap_tx: mpsc::SyncSender<Recorded>,
    on_error: ErrorSink,
    on_devices: DeviceSink,
) {
    #[cfg(windows)]
    let mut follow = Follow { router: Router::new(mic.clone(), speaker.clone()), teller: Teller { last: None, tell: on_devices } };
    // Without a sound server Linux can't list devices while they are in use, so nothing is followed there.
    #[cfg(not(windows))]
    drop(on_devices);
    let line = |side, wanted, on, open| Line {
        side,
        wanted,
        on,
        stream: None,
        target: None,
        beat: Beat::default(),
        watch: Watch::new(Instant::now()),
        checks: 0,
        told: false,
        stand_in: false,
        tries: 0,
        open,
        on_error: on_error.clone(),
    };
    let mut out = line(Side::Speaker, speaker, true, Box::new(move |d: &cpal::Device, b| open_output(d, &mixer, b)));
    let mut input = line(Side::Mic, mic, mic_on, Box::new(move |d: &cpal::Device, b| open_input(d, &cap_tx, b)));
    out.reopen();
    input.reopen();
    #[cfg(windows)]
    follow.look(&mut out, &mut input);
    loop {
        match rx.recv_timeout(CHECK) {
            Ok(Cmd::Speaker(id)) => {
                #[cfg(windows)]
                follow.router.pick_speaker(id.clone());
                out.pick(id);
            }
            Ok(Cmd::Mic(id)) => {
                #[cfg(windows)]
                follow.router.pick_mic(id.clone());
                input.pick(id);
            }
            Ok(Cmd::MicOn(on)) => input.set_on(on),
            // only a sound server sends this, and then `server_thread` runs instead
            #[cfg(target_os = "linux")]
            Ok(Cmd::Devices) => {}
            Ok(Cmd::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                out.check();
                input.check();
            }
        }
        #[cfg(windows)]
        follow.look(&mut out, &mut input);
    }
}

/// Keeps a call on Windows on the devices `route` names.
#[cfg(windows)]
struct Follow {
    router: Router,
    teller: Teller,
}

#[cfg(windows)]
impl Follow {
    fn look(&mut self, out: &mut Line, input: &mut Line) {
        let Some(now) = crate::win_audio::now() else { return };
        if self.router.look(&now.mics, &now.speakers, Instant::now()) {
            log::info!("call: a headset was connected");
        }
        let mic = self.router.mic(&now.mics);
        input.aim(mic.map(|d| d.id.clone()), &now.mic);
        let named = |list: &[Device], id: &Option<String>| list.iter().find(|d| Some(&d.id) == id.as_ref()).cloned();
        let open_mic = if input.on { mic.cloned().or_else(|| named(&now.mics, &now.mic)) } else { None };
        let picked = self.router.speaker(&now.speakers);
        let playing = picked.cloned().or_else(|| named(&now.speakers, &now.speaker));
        let beside = playing.as_ref().map(|s| crate::route::beside_mic(s, &now.speakers, open_mic.as_ref()));
        // still "the default", unless another one has to stand in for it
        let id = match (beside, &playing) {
            (Some(b), Some(p)) if b.id != p.id => Some(b.id.clone()),
            _ => picked.map(|d| d.id.clone()),
        };
        out.aim(id, &now.speaker);
        self.teller.tell(&self.router, &now.mics, &now.speakers);
    }
}

#[cfg(target_os = "linux")]
fn changed(cmd: &mpsc::Sender<Cmd>) -> impl Fn() + Send + Sync + 'static {
    let cmd = cmd.clone();
    move || {
        let _ = cmd.send(Cmd::Devices);
    }
}

/// [`device_thread`] for a Linux sound server. The server itself moves a stream along when its
/// device is unplugged or the system's default changes; this brings a stream back to the chosen
/// device once that returns, and survives the server restarting.
#[cfg(target_os = "linux")]
#[allow(clippy::too_many_arguments)]
fn server_thread(
    rx: mpsc::Receiver<Cmd>,
    tx: mpsc::Sender<Cmd>,
    mut server: Arc<Pulse>,
    mut router: Router,
    mut mic_on: bool,
    mixer: Arc<Mutex<Mixer>>,
    cap_tx: mpsc::SyncSender<Recorded>,
    on_error: ErrorSink,
    on_devices: DeviceSink,
) {
    let play = |server: &Arc<Pulse>, id: &Option<String>, err: Option<&ErrorSink>| {
        let mixer = mixer.clone();
        report(server_play(server, id.as_deref(), "Call", "phone", 40, {
            let (mut queue, mut place) = (Queue::default(), Place::new(3, 1));
            move |out| {
                let at = place.of_played(queue.left(out.len(), RATE), out.len());
                mixer.lock().mix_into(out, at)
            }
        }), err)
    };
    let record = |server: &Arc<Pulse>, id: &Option<String>, err: Option<&ErrorSink>| {
        let tx = cap_tx.clone();
        report(server_record(server, id.as_deref(), "Call", {
            // After a held-up moment the server's pieces come one by one, each looking late: only a second of that is a gap.
            let mut place = Place::new(100, 1);
            move |d, waited| {
                let at = place.of(echo::now() - waited as i64, d.len());
                drop(tx.try_send(Recorded::new(at, d.to_vec())))
            }
        }), err)
    };
    let mut teller = Teller { last: None, tell: on_devices };
    let (mut out, mut input) = (None, None);
    // What the two were last opened on (None = the system's default, which the server follows).
    let (mut speaker, mut mic) = (None, None);
    let mut lost = false;
    let mut first = true;
    loop {
        // Something that should be open is not: try again now and then, as the server may not say when it can.
        let cmd = if first {
            Cmd::Devices
        } else if lost || out.is_none() || (mic_on && input.is_none()) {
            match rx.recv_timeout(Duration::from_secs(2)) {
                Ok(c) => c,
                Err(mpsc::RecvTimeoutError::Timeout) => Cmd::Devices,
                Err(_) => break,
            }
        } else {
            match rx.recv() {
                Ok(c) => c,
                Err(_) => break,
            }
        };
        // Asked for by the person, who is told when it can't be opened.
        let (mut asked_out, mut asked_in) = (first, first);
        match cmd {
            Cmd::Speaker(id) => {
                router.pick_speaker(id);
                asked_out = true;
            }
            Cmd::Mic(id) => {
                router.pick_mic(id);
                asked_in = true;
            }
            Cmd::MicOn(on) => {
                mic_on = on;
                asked_in = on;
            }
            Cmd::Devices => {
                if !server.alive() {
                    if !lost {
                        log::warn!("call: the sound server went away");
                    }
                    lost = true;
                    drop(out.take());
                    drop(input.take());
                    match Pulse::connect(changed(&tx)) {
                        Some(s) => server = s,
                        None => continue,
                    }
                    log::info!("call: the sound server is back");
                    lost = false;
                }
                // Give the server a moment to move the streams itself first.
                if !first {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            Cmd::Stop => break,
        }
        first = false;
        if !mic_on {
            drop(input.take());
        }
        if lost {
            continue;
        }
        let (mics, speakers) = (server.microphones(), server.speakers());
        let arrived = router.look(&mics, &speakers, Instant::now());
        if arrived {
            log::info!("call: a headset was connected");
        }

        // The new stream is opened before the old one is closed: with no call open for a moment, the server
        // would switch a Bluetooth headset back to music and its microphone would be gone.
        let id = router.speaker(&speakers).map(|d| d.id.clone());
        if id != speaker || (asked_out && out.is_none()) || misplaced(&out, &id, &speakers) {
            let new = play(&server, &id, asked_out.then_some(&on_error));
            out = new;
            speaker = id;
        }
        let id = router.mic(&mics).map(|d| d.id.clone());
        if mic_on && mics.is_empty() && !asked_in {
            // The server would go on with a "monitor", sending the call its own sound.
            if input.take().is_some() {
                on_error("The microphone was disconnected.".into());
            }
        } else if mic_on && (id != mic || (asked_in && input.is_none()) || misplaced(&input, &id, &mics) || (arrived && router.mic_missing(&mics))) {
            // The last case: PulseAudio turns a Bluetooth headset's microphone on only when a call opens one.
            let new = record(&server, &id, asked_in.then_some(&on_error));
            input = new;
            mic = id;
        }
        teller.tell(&router, &mics, &speakers);
    }
}

/// Whether a stream must be opened (again): it is closed although there is a device for it, or
/// the chosen device is there but it runs on another one.
#[cfg(target_os = "linux")]
fn misplaced(open: &Option<pulse::Stream>, chosen: &Option<String>, devices: &[Device]) -> bool {
    if devices.is_empty() {
        return false;
    }
    match open {
        Some(s) if s.alive() => chosen.as_ref().is_some_and(|c| devices.iter().any(|d| d.id == *c) && s.device() != *c),
        _ => true,
    }
}

/// The chosen device if the server has it, otherwise the default. Also catches the names older
/// versions saved ("pulse", "sysdefault:CARD=PCH").
#[cfg(target_os = "linux")]
fn on_server<'a>(id: Option<&'a str>, devices: &[pulse::Device], what: &str) -> Option<&'a str> {
    let found = id.filter(|id| devices.iter().any(|d| d.id == *id));
    if let (Some(id), None) = (id, found) {
        log::warn!("{what} {id:?} is gone, using the default one");
    }
    found
}

#[cfg(target_os = "linux")]
fn server_play(server: &Arc<Pulse>, id: Option<&str>, title: &str, role: &str, latency_ms: u32, fill: impl FnMut(&mut [f32]) + Send + 'static) -> Result<pulse::Stream, String> {
    let devices = server.speakers();
    if devices.is_empty() {
        return Err("No speakers were found.".into());
    }
    // shared, because a picked device that will not open is followed by a try on the default one
    let fill = Arc::new(Mutex::new(fill));
    let real = Arc::new(Mutex::new(TrueRate::new(RATE)));
    let open = |device: Option<&str>| {
        let (fill, real) = (fill.clone(), real.clone());
        let (mut rs, mut mixed) = (Resampler::new(RATE, RATE), Vec::new());
        server.play(device, title, role, latency_ms, move |out| {
            rs.change(RATE, real.lock().count(out.len(), Instant::now()));
            if rs.passthrough() {
                return (*fill.lock())(out);
            }
            let need = rs.needed_for(out.len());
            if need > 0 {
                mixed.resize(need, 0.0);
                (*fill.lock())(&mut mixed);
                rs.push(&mixed);
            }
            let made = rs.pull(out);
            out[made..].fill(0.0);
        })
    };
    let picked = on_server(id, &devices, "speaker");
    let s = open(picked)
        .or_else(|e| if picked.is_some() { open(None) } else { Err(e) })
        .map_err(|e| format!("The speakers could not be opened ({e})."))?;
    let device = s.device();
    log::info!("{title} speakers: {device:?} through the sound server");
    real.lock().on(format!("speaker {device}"));
    Ok(s)
}

#[cfg(target_os = "linux")]
fn server_record(server: &Arc<Pulse>, id: Option<&str>, title: &str, got: impl FnMut(&[f32], usize) + Send + 'static) -> Result<pulse::Stream, String> {
    let devices = server.microphones();
    if devices.is_empty() {
        // Asking anyway would record a "monitor": what the speakers play.
        return Err("No microphone was found.".into());
    }
    // "phone" lets the server switch a Bluetooth headset to the mode that has a microphone.
    let got = Arc::new(Mutex::new(got));
    let real = Arc::new(Mutex::new(TrueRate::new(RATE)));
    let open = |device: Option<&str>| {
        let (got, real) = (got.clone(), real.clone());
        let mut rs = Resampler::new(RATE, RATE);
        server.record(device, title, "phone", move |d, waited| {
            rs.change(real.lock().count(d.len(), Instant::now()), RATE);
            if rs.passthrough() {
                return (*got.lock())(d, waited);
            }
            let sound = rs.convert(d);
            (*got.lock())(&sound, (waited as f64 / rs.step) as usize)
        })
    };
    let picked = on_server(id, &devices, "microphone");
    let s = open(picked)
        .or_else(|e| if picked.is_some() { open(None) } else { Err(e) })
        .map_err(|e| format!("The microphone could not be opened ({e})."))?;
    let device = s.device();
    log::info!("{title} microphone: {device:?} through the sound server");
    real.lock().on(format!("microphone {device}"));
    Ok(s)
}

/// Tells the person when something they asked for could not be opened; a later try on its own (None) stays quiet.
#[cfg(target_os = "linux")]
fn report(result: Result<pulse::Stream, String>, on_error: Option<&ErrorSink>) -> Option<pulse::Stream> {
    match result {
        Ok(s) => Some(s),
        Err(e) => {
            if let Some(on_error) = on_error {
                log::warn!("{e}");
                on_error(e);
            }
            None
        }
    }
}

fn open_output(dev: &cpal::Device, mixer: &Arc<Mutex<Mixer>>, beat: Beat) -> Result<cpal::Stream, String> {
    let cfg = dev.default_output_config().map_err(|e| format!("The speakers could not be opened ({e})."))?;
    let rate = cfg.sample_rate().0;
    let channels = cfg.channels() as usize;
    log::info!("call speakers: {:?} at {} Hz, {} ch, {:?}", dev.name().unwrap_or_default(), rate, channels, cfg.sample_format());
    let open = |sc: &cpal::StreamConfig| match cfg.sample_format() {
        cpal::SampleFormat::F32 => Some(build_output::<f32>(dev, sc, rate, channels, mixer.clone(), beat.clone())),
        cpal::SampleFormat::I16 => Some(build_output::<i16>(dev, sc, rate, channels, mixer.clone(), beat.clone())),
        cpal::SampleFormat::U16 => Some(build_output::<u16>(dev, sc, rate, channels, mixer.clone(), beat.clone())),
        cpal::SampleFormat::I32 => Some(build_output::<i32>(dev, sc, rate, channels, mixer.clone(), beat.clone())),
        _ => None,
    };
    let usual: cpal::StreamConfig = cfg.clone().into();
    // Windows' own choice is about 20 ms, which runs dry whenever a busy computer is a moment late.
    let roomy = cpal::StreamConfig { buffer_size: cpal::BufferSize::Fixed(rate / 25), ..usual.clone() };
    let stream = match if cfg!(windows) { open(&roomy).filter(|s| s.is_ok()) } else { None } {
        Some(s) => s,
        None => open(&usual).ok_or_else(|| format!("The speakers use a sound format Hearth can't play ({:?}).", cfg.sample_format()))?,
    }
    .map_err(|e| format!("The speakers could not be opened ({e})."))?;
    stream.play().map_err(|e| format!("The speakers could not be started ({e})."))?;
    Ok(stream)
}

fn build_output<T>(dev: &cpal::Device, sc: &cpal::StreamConfig, rate: u32, channels: usize, mixer: Arc<Mutex<Mixer>>, beat: Beat) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let mut rs = Resampler::new(RATE, rate);
    let mut real = TrueRate::new(rate);
    real.on(format!("speaker {}", dev.name().unwrap_or_default()));
    let mut mixed: Vec<f32> = Vec::new();
    let mut mono: Vec<f32> = Vec::new();
    let (mut queue, mut place) = (Queue::default(), Place::new(3, PERIOD));
    let (mut dry, mut told) = (0, Instant::now());
    let failed = beat.clone();
    dev.build_output_stream(
        sc,
        move |data: &mut [T], _| {
            beat.tick();
            let frames = data.len() / channels;
            let rate = real.count(frames, Instant::now());
            rs.change(RATE, rate);
            let need = rs.needed_for(frames);
            let left = queue.left(frames, rate);
            if need > 0 {
                mixed.resize(need, 0.0);
                let at = place.of_played(left, need);
                mixer.lock().mix_into(&mut mixed, at);
                rs.push(&mixed);
            }
            mono.resize(frames, 0.0);
            let made = rs.pull(&mut mono);
            mono[made..].iter_mut().for_each(|s| *s = 0.0);
            for (frame, s) in data.chunks_mut(channels).zip(mono.iter()) {
                let v = T::from_sample(*s);
                frame.iter_mut().for_each(|o| *o = v);
            }
            if place.interruptions != dry && told.elapsed() > Duration::from_secs(30) {
                log::info!("call speakers: ran dry {} times (the computer was busy)", place.interruptions - dry);
                (dry, told) = (place.interruptions, Instant::now());
            }
        },
        move |e| failed.failed("speaker", &e),
        None,
    )
}

fn open_input(dev: &cpal::Device, cap_tx: &mpsc::SyncSender<Recorded>, beat: Beat) -> Result<cpal::Stream, String> {
    let cfg = dev.default_input_config().map_err(|e| format!("The microphone could not be opened ({e})."))?;
    let rate = cfg.sample_rate().0;
    let channels = cfg.channels() as usize;
    log::info!("call microphone: {:?} at {} Hz, {} ch, {:?}", dev.name().unwrap_or_default(), rate, channels, cfg.sample_format());
    let sc: cpal::StreamConfig = cfg.clone().into();
    let tx = cap_tx.clone();
    let stream = match cfg.sample_format() {
        cpal::SampleFormat::F32 => build_input::<f32>(dev, &sc, rate, channels, tx, beat),
        cpal::SampleFormat::I16 => build_input::<i16>(dev, &sc, rate, channels, tx, beat),
        cpal::SampleFormat::U16 => build_input::<u16>(dev, &sc, rate, channels, tx, beat),
        cpal::SampleFormat::I32 => build_input::<i32>(dev, &sc, rate, channels, tx, beat),
        f => return Err(format!("The microphone uses a sound format Hearth can't read ({f:?}).")),
    }
    .map_err(|e| format!("The microphone could not be opened ({e})."))?;
    stream.play().map_err(|e| format!("The microphone could not be started ({e})."))?;
    Ok(stream)
}

fn build_input<T>(dev: &cpal::Device, sc: &cpal::StreamConfig, rate: u32, channels: usize, tx: mpsc::SyncSender<Recorded>, beat: Beat) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: cpal::SizedSample,
    f32: cpal::FromSample<T>,
{
    use cpal::Sample;
    let mut rs = Resampler::new(rate, RATE);
    let mut real = TrueRate::new(rate);
    real.on(format!("microphone {}", dev.name().unwrap_or_default()));
    let mut mono: Vec<f32> = Vec::new();
    let mut place = Place::new(3, PERIOD);
    let failed = beat.clone();
    dev.build_input_stream(
        sc,
        move |data: &[T], info| {
            beat.tick();
            let rate = real.count(data.len() / channels, Instant::now());
            rs.change(rate, RATE);
            let stamp = info.timestamp();
            let length = Duration::from_secs_f64(data.len() as f64 / (channels as f64 * rate as f64));
            // some drivers don't say when they recorded it
            let age = stamp.callback.duration_since(&stamp.capture).filter(|a| *a < Duration::from_secs(1)).unwrap_or(length);
            let recorded = echo::now() - (age.as_secs_f64() * RATE as f64) as i64;
            mono.clear();
            mono.extend(data.chunks(channels).map(|c| c.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / channels as f32));
            let block = rs.convert(&mono);
            let _ = tx.try_send(Recorded::new(place.of(recorded, block.len()), block));
        },
        move |e| failed.failed("microphone", &e),
        None,
    )
}

/// Cleans the microphone (echo, noise, level) and feeds the published track in 10 ms frames.
fn mic_thread(rx: mpsc::Receiver<Recorded>, mixer: Arc<Mutex<Mixer>>, source: NativeAudioSource, rt: tokio::runtime::Handle, less_noise: Arc<AtomicBool>) {
    // HEARTH_APM=<aec><agc><highpass><noise> as 1/0 flags, for diagnosing a bad microphone.
    let f = std::env::var("HEARTH_APM").ok().filter(|v| v.len() == 4).unwrap_or("1111".into()).into_bytes();
    let cleaner = |less_noise: bool| {
        let mut apm = AudioProcessingModule::new(f[0] == b'1', f[1] == b'1', f[2] == b'1', f[3] == b'1' && less_noise);
        let _ = apm.set_stream_delay_ms(40);
        apm
    };
    let mut quiet = less_noise.load(Ordering::Relaxed);
    let mut apm = cleaner(quiet);
    let mut pending: VecDeque<f32> = VecDeque::new();
    let mut far = vec![0i16; FRAME];
    let mut near = vec![0i16; FRAME];
    let mut guard = Guard::default();
    let mut at = 0;
    loop {
        let block = match next_fresh(&rx, Duration::from_millis(500)) {
            Ok(b) => b,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Microphone closed (muted).
                pending.clear();
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if quiet != less_noise.load(Ordering::Relaxed) {
            quiet = !quiet;
            apm = cleaner(quiet);
        }
        // when the oldest waiting sample was recorded
        let starts = block.at - pending.len() as i64;
        let mut jumped = (starts - at).abs() > RATE as i64 / 1000;
        at = starts;
        pending.extend(block.sound);
        while pending.len() >= FRAME {
            // What the speakers played at that moment: the echo canceller's reference.
            let (broken, loud) = {
                let m = mixer.lock();
                m.far.heard_at(at, &mut far);
                (m.far.broken(), m.far.loud_around(at))
            };
            let _ = apm.process_reverse_stream(&mut far, RATE as i32, 1);
            for (o, s) in near.iter_mut().zip(pending.drain(..FRAME)) {
                *o = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
            }
            let _ = apm.process_stream(&mut near, RATE as i32, 1);
            guard.quieten(at, &mut near, broken, std::mem::take(&mut jumped), || loud);
            at += FRAME as i64;
            let frame = AudioFrame { data: near.clone().into(), sample_rate: RATE, num_channels: 1, samples_per_channel: FRAME as u32 };
            let _ = rt.block_on(source.capture_frame(&frame));
        }
    }
}

// ---------------------------------------------------------------------------- outside calls

/// A microphone recorded for something other than a call (a voice note), through the same
/// devices and the same route as calls. Dropping it closes the microphone.
#[cfg(target_os = "linux")]
pub struct MicRecording {
    stop: mpsc::Sender<()>,
}

#[cfg(target_os = "linux")]
impl MicRecording {
    /// Hands over 48 kHz mono in small pieces.
    pub fn start(mic: Option<String>, mut got: impl FnMut(&[f32]) + Send + 'static) -> Result<MicRecording, String> {
        let (stop, stopped) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("microphone".into())
            .spawn(move || {
                let (tx, rx) = mpsc::sync_channel::<Recorded>(64);
                // The one of the two that is open stays so until the end of this closure.
                let opened = match Pulse::connect(|| {}) {
                    Some(p) => server_record(&p, mic.as_deref(), "Voice note", move |d, _| drop(tx.try_send(Recorded::new(0, d.to_vec())))).map(|s| (Some(s), None)),
                    None => match Side::Mic.target(mic.as_deref()) {
                        Some(d) => open_input(&d, &tx, Beat::default()).map(|s| (None, Some(s))),
                        None => Err("No microphone was found.".into()),
                    },
                };
                let _open = match opened {
                    Ok(o) => o,
                    Err(e) => return drop(ready_tx.send(Err(e))),
                };
                let _ = ready_tx.send(Ok(()));
                while matches!(stopped.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                    if let Ok(d) = rx.recv_timeout(Duration::from_millis(20)) {
                        got(&d.sound);
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        ready_rx.recv_timeout(Duration::from_secs(8)).map_err(|_| "the microphone did not answer".to_string())??;
        Ok(MicRecording { stop })
    }
}

#[cfg(target_os = "linux")]
impl Drop for MicRecording {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alsa_cards_have_readable_names() {
        let cards = " 0 [PCH            ]: HDA-Intel - HDA Intel PCH\n                      HDA Intel PCH at 0xe1230000 irq 133\n 1 [Headset        ]: USB-Audio - Jabra Evolve 20\n";
        assert_eq!(card_name_in(cards, "Headset").as_deref(), Some("Jabra Evolve 20"));
        assert_eq!(card_name_in(cards, "PCH").as_deref(), Some("HDA Intel PCH"));
        assert_eq!(card_name_in(cards, "Other"), None);
    }

    #[test]
    fn sound_that_piled_up_is_left_out() {
        let (tx, rx) = mpsc::sync_channel(64);
        for i in 0..40 {
            tx.try_send(Recorded { at: i * 480, sound: vec![], came: Instant::now() - Duration::from_millis(400 - 10 * i as u64) }).ok().unwrap();
        }
        let wait = Duration::from_millis(1);
        assert_eq!(next_fresh(&rx, wait).unwrap().at, 39 * 480);
        assert!(next_fresh(&rx, wait).is_err());
        // a little late is kept whole
        for i in 0..5 {
            tx.try_send(Recorded { at: i * 480, sound: vec![], came: Instant::now() - Duration::from_millis(50) }).ok().unwrap();
        }
        assert_eq!(next_fresh(&rx, wait).unwrap().at, 0);
        assert_eq!(next_fresh(&rx, wait).unwrap().at, 480);
    }

    #[test]
    fn a_stream_that_stops_is_noticed() {
        let t = Instant::now();
        let at = |s: u64| t + Duration::from_secs(s);
        let mut w = Watch::new(t);
        assert!(!w.stopped(100, at(1)));
        assert!(!w.stopped(200, at(2)));
        assert!(!w.stopped(200, at(6)));
        assert!(w.stopped(200, at(7)));
        w.opened(at(7));
        assert!(!w.stopped(10, at(8)));
    }

    #[test]
    fn a_device_that_never_makes_a_sound_is_left_alone_longer_each_time() {
        let t = Instant::now();
        let at = |s: u64| t + Duration::from_secs(s);
        let mut w = Watch::new(t);
        assert!(w.stopped(0, at(5)));
        w.opened(at(5));
        assert!(!w.stopped(0, at(14)));
        assert!(w.stopped(0, at(15)));
        w.opened(at(15));
        assert!(!w.stopped(0, at(34)));
        assert!(w.stopped(0, at(35)));
    }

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

    /// My voice out of the speakers and straight back into the microphone, on a real sound server: nearly nothing of it may
    /// be left in what is sent. Needs a sink "spk" and a microphone "mic" that hears it. HEARTH_APM=0111 shows it uncancelled.
    #[test]
    #[ignore = "needs a sound server with an echo"]
    #[cfg(target_os = "linux")]
    fn echo_is_cancelled() {
        use livekit::webrtc::peer_connection_factory::{native::PeerConnectionFactoryExt, PeerConnectionFactory};
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let call = CallAudio::start(rt.handle().clone(), Some("mic".into()), Some("spk".into()), true, true, Arc::new(|e| println!("error: {e}")), Arc::new(|_| {}));
        let voice = Voice { identity: "x".into(), queue: VecDeque::new(), playing: false, added: Instant::now(), heard: false };
        call.mixer.lock().voices.insert("x".into(), voice);
        let mixer = call.mixer.clone();
        // speech-like: noise through a moving hum, with pauses
        std::thread::spawn(move || {
            let (mut seed, mut low, mut n) = (1u32, 0f32, 0u64);
            let start = Instant::now();
            loop {
                while (n as f64) < start.elapsed().as_secs_f64() * RATE as f64 + 4800.0 {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let t = n as f32 / RATE as f32;
                    low += ((seed >> 16) as f32 / 32768.0 - 1.0 - low) * (0.05 + 0.04 * (t * 5.0).sin());
                    let loud = if t % 1.1 < 0.8 { (t * 9.0).sin().abs() } else { 0.0 };
                    if let Some(v) = mixer.lock().voices.get_mut("x") {
                        v.queue.push_back(low * loud * 1.5);
                    }
                    n += 1;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let track = PeerConnectionFactory::default().create_audio_track("t", call.source());
        let mut sent = NativeAudioStream::new(track, RATE as i32, 1);
        rt.block_on(async {
            let start = Instant::now();
            let (mut sum, mut n, mut second) = (0f64, 0usize, 0);
            while let Ok(Some(f)) = tokio::time::timeout(Duration::from_secs(3), sent.next()).await {
                sum += f.data.iter().map(|s| (*s as f64 / 32768.0).powi(2)).sum::<f64>();
                n += f.data.len();
                if start.elapsed().as_secs() > second {
                    second = start.elapsed().as_secs();
                    println!("{second} s: {:.1} dB", 10.0 * (sum / n.max(1) as f64 + 1e-12).log10());
                    assert!(second < 6 || std::env::var("HEARTH_APM").is_ok() || sum / (n as f64) < 1e-5, "echo is sent");
                    (sum, n) = (0.0, 0);
                }
                if second >= 14 {
                    return;
                }
            }
            panic!("nothing is sent");
        });
    }

    /// A microphone and speakers that say one rate and run at another (or at the one they say), at the sound server.
    /// The "device" is a pipe that this test fills and empties at the real rate.
    #[test]
    #[ignore = "needs a spare sound server"]
    #[cfg(target_os = "linux")]
    fn voices_keep_their_pitch() {
        use std::io::{Read, Write};
        let sh = |c: String| {
            let out = std::process::Command::new("sh").args(["-c", &c]).output().unwrap();
            assert!(out.status.success(), "{c}");
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let check = |(says, real): (u32, u32)| {
            let (name, dir) = (format!("p{says}_{real}"), std::env::temp_dir());
            let (mic, spk) = (dir.join(format!("{name}.mic")), dir.join(format!("{name}.spk")));
            let form = format!("format=s16le rate={says} channels=1");
            let source = sh(format!("pactl load-module module-pipe-source source_name=mic_{name} file={} {form}", mic.display()));
            let sink = sh(format!("pactl load-module module-pipe-sink sink_name=spk_{name} file={} {form}", spk.display()));
            let done = Arc::new(AtomicBool::new(false));
            let heard = Arc::new(Mutex::new(Vec::<f32>::new()));
            let piece = real as usize / 100;
            let wait = move |start: Instant, i: u64| std::thread::sleep((start + Duration::from_millis(i * 10)).saturating_duration_since(Instant::now()));
            let speaking = std::thread::spawn({
                let (done, mut pipe) = (done.clone(), std::fs::OpenOptions::new().read(true).write(true).open(&mic).unwrap());
                move || {
                    let tone = sine(440.0, real, real as usize);
                    let start = Instant::now();
                    for i in 0.. {
                        if done.load(Ordering::Relaxed) {
                            break;
                        }
                        wait(start, i);
                        let at = i as usize % 100 * piece;
                        let _ = pipe.write_all(&tone[at..at + piece].iter().flat_map(|s| ((s * 32767.0) as i16).to_le_bytes()).collect::<Vec<_>>());
                    }
                }
            });
            let listening = std::thread::spawn({
                let (done, heard, mut pipe) = (done.clone(), heard.clone(), std::fs::OpenOptions::new().read(true).write(true).open(&spk).unwrap());
                move || {
                    let mut buf = vec![0u8; piece * 2];
                    let start = Instant::now();
                    for i in 0.. {
                        if done.load(Ordering::Relaxed) || pipe.read_exact(&mut buf).is_err() {
                            break;
                        }
                        heard.lock().extend(buf.chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0));
                        wait(start, i);
                    }
                }
            });
            let server = Pulse::connect(|| {}).expect("a sound server");
            let said = Arc::new(Mutex::new(Vec::<f32>::new()));
            let input = server_record(&server, Some(&format!("mic_{name}")), "Test", {
                let said = said.clone();
                move |d, _| said.lock().extend_from_slice(d)
            });
            let mut n = 0usize;
            let out = server_play(&server, Some(&format!("spk_{name}")), "Test", "phone", 40, move |out| {
                for o in out {
                    *o = (2.0 * std::f64::consts::PI * 440.0 * n as f64 / RATE as f64).sin() as f32 * 0.5;
                    n += 1;
                }
            });
            assert!(input.is_ok() && out.is_ok());
            // the pipe itself holds up to two seconds
            std::thread::sleep(Duration::from_secs(8));
            let last_second = |v: &[f32], rate: u32| freq(&v[v.len().saturating_sub(rate as usize)..], rate);
            let (mic_hz, spk_hz) = (last_second(&said.lock(), RATE), last_second(&heard.lock(), real));
            println!("says {says}, runs at {real}: microphone {mic_hz:.0} Hz, speakers {spk_hz:.0} Hz (440 is right)");
            done.store(true, Ordering::Relaxed);
            speaking.join().unwrap();
            listening.join().unwrap();
            drop((input, out));
            sh(format!("pactl unload-module {source}; pactl unload-module {sink}"));
            (mic_hz - 440.0).abs() < 9.0 && (spk_hz - 440.0).abs() < 9.0
        };
        let rates = [(48_000, 48_000), (44_100, 44_100), (48_000, 16_000), (44_100, 16_000), (48_000, 44_100), (44_100, 48_000), (48_000, 96_000)];
        let right: Vec<bool> = std::thread::scope(|s| rates.map(|r| s.spawn(move || check(r))).map(|t| t.join().unwrap())).into();
        assert!(right.iter().all(|r| *r), "wrong pitch: {rates:?} {right:?}");
    }

    /// The whole route against a real sound server (PulseAudio or PipeWire): names, picking,
    /// switching mid-call, unplugging, re-plugging and the server restarting. Run it alone on a
    /// spare server: `HEARTH_RESTART="<how to restart it>" cargo test -p hearth-call -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a sound server, and changes its devices"]
    #[cfg(target_os = "linux")]
    fn sound_server() {
        use std::process::{Command, Stdio};
        let sh = |c: &str| String::from_utf8(Command::new("sh").args(["-c", c]).output().unwrap().stdout).unwrap().trim().to_string();
        let sink = |n: &str, d: &str| sh(&format!(r#"pactl load-module module-null-sink sink_name={n} "sink_properties='device.description=\"{d}\"'""#));
        // What a sink plays: (loudness, frequency, longest silence in ms) over a second and a half.
        let heard = |n: &str| {
            let out = Command::new("sh")
                .args(["-c", &format!("timeout 1.8 parec -d {n}.monitor --raw --format=float32le --rate=48000 --channels=1 --latency-msec=20")])
                .stderr(Stdio::null())
                .output()
                .unwrap()
                .stdout;
            let v: Vec<f32> = out.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
            let v = &v[v.len().min(9_600)..];
            let (mut gap, mut longest) = (0, 0);
            for s in v {
                gap = if s.abs() < 1e-4 { gap + 1 } else { 0 };
                longest = longest.max(gap);
            }
            let loud = (v.iter().map(|s| s * s).sum::<f32>() / v.len().max(1) as f32).sqrt();
            (loud, freq(v, RATE), longest / 48)
        };
        let plays = |n: &str| {
            let (loud, f, gap) = heard(n);
            println!("{n}: rms {loud:.3}, {f:.1} Hz, longest gap {gap} ms");
            loud > 0.2 && (f - 440.0).abs() < 5.0 && gap < 5
        };
        let wait = || std::thread::sleep(Duration::from_millis(900));

        sink("hearth_a", "Living room speakers");
        let b = sink("hearth_b", "Jabra Evolve 20");
        sh("pactl set-default-sink hearth_a; pactl load-module module-sine-source source_name=hearth_mic frequency=440");
        let shown = speakers();
        println!("speakers {shown:?}\nmicrophones {:?}", microphones());
        assert!(shown.iter().any(|d| d.id == "hearth_b" && d.name == "Jabra Evolve 20"));
        assert!(microphones().iter().all(|d| !d.id.contains("monitor")));

        let rt = tokio::runtime::Runtime::new().unwrap();
        let told = Arc::new(Mutex::new(Devices::default()));
        let t = told.clone();
        // an id an older version saved
        let call = CallAudio::start(rt.handle().clone(), Some("pulse".into()), Some("sysdefault:CARD=PCH".into()), true, true, Arc::new(|e| println!("error: {e}")), Arc::new(move |d| *t.lock() = d));
        call.mixer.lock().voices.insert("x".into(), Voice { identity: "x".into(), queue: VecDeque::new(), playing: false, added: std::time::Instant::now(), heard: false });
        let mixer = Arc::downgrade(&call.mixer);
        std::thread::spawn(move || {
            let (start, mut n) = (std::time::Instant::now(), 0u64);
            while let Some(m) = mixer.upgrade() {
                // 10 ms at a time, in real time, as WebRTC delivers a voice
                while n < start.elapsed().as_millis() as u64 * 48 {
                    let q = (0..480).map(|i| ((n + i) as f64 * 440.0 * std::f64::consts::TAU / 48_000.0).sin() as f32 * 0.5);
                    if let Some(v) = m.lock().voices.get_mut("x") {
                        v.queue.extend(q);
                        if v.queue.len() > MAX_QUEUE {
                            let extra = v.queue.len() - PRIME;
                            v.queue.drain(..extra);
                        }
                    }
                    n += 480;
                }
                drop(m);
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        wait();
        assert!(plays("hearth_a"), "old saved id: the default");
        println!("latency: {}", sh("pactl list sink-inputs | grep -i 'latency\\|media.role'"));
        call.set_speaker(Some("hearth_b".into()));
        wait();
        assert!(plays("hearth_b") && heard("hearth_a").0 < 0.01, "switched mid-call");
        sh(&format!("pactl unload-module {b}"));
        wait();
        assert!(plays("hearth_a"), "unplugged: moves to the default");
        sink("hearth_b", "Jabra Evolve 20");
        wait();
        assert!(plays("hearth_b"), "plugged in again: back to the chosen one");
        call.set_speaker(None);
        wait();
        assert!(plays("hearth_a"), "system default");
        sh("pactl set-default-sink hearth_b");
        wait();
        assert!(plays("hearth_b"), "follows the system default");

        // Bluetooth earbuds, their microphone a moment later, while the person's own choice is something else
        call.set_speaker(Some("hearth_a".into()));
        wait();
        let address = "device.bus=bluetooth device.string=AA:BB:CC:DD:EE:FF";
        let buds = |n: &str| sh(&format!(r#"pactl load-module module-null-sink sink_name={n} "sink_properties='{address} device.description=\"Earbuds\"'""#));
        let connect_mic = || sh(&format!(r#"pactl load-module module-remap-source master=hearth_mic source_name=buds_mic "source_properties='{address} device.description=\"Earbuds\"'""#));
// streams of the server's own modules have no client ("-")
        let recording = |n: &str| sh("pactl list short source-outputs | awk '$3!=\"-\"{print $2}'") == sh(&format!("pactl list short sources | awk '$2==\"{n}\"{{print $1}}'"));
        let first = buds("buds_music");
        wait();
        assert!(told.lock().speakers.iter().any(|d| d.name == "Earbuds"), "in the list");
        assert!(plays("buds_music") && heard("hearth_a").0 < 0.01, "earbuds take over");
        let mic = connect_mic();
        wait();
        assert!(recording("buds_mic"), "with their microphone");
        let now = told.lock().clone();
        assert_eq!((now.mic.as_deref(), now.speaker.as_deref()), (Some("buds_mic"), Some("buds_music")));
        // another mode, so another name
        sh(&format!("pactl unload-module {first}"));
        let second = buds("buds_phone");
        wait();
        assert!(plays("buds_phone"), "through a change of mode");
        call.set_speaker(Some("hearth_a".into()));
        wait();
        assert!(plays("hearth_a"), "picked by hand: stays");
        sh(&format!("pactl unload-module {second}"));
        let third = buds("buds_music");
        wait();
        assert!(plays("hearth_a") && recording("buds_mic"), "also when the earbuds change mode");
        sh(&format!("pactl unload-module {third}; pactl unload-module {mic}"));
        wait();
        assert!(recording("hearth_mic") && !told.lock().speakers.iter().any(|d| d.name == "Earbuds"), "gone: back to the laptop's");
        call.set_speaker(Some("hearth_b".into()));
        wait();
        assert!(plays("hearth_b"));

        // a microphone that hears what hearth_b plays
        sh("pactl load-module module-remap-source master=hearth_b.monitor source_name=hearth_ear");
        let got = Arc::new(Mutex::new(Vec::new()));
        let g = got.clone();
        let mic = MicRecording::start(Some("hearth_ear".into()), move |d| g.lock().extend_from_slice(d)).unwrap();
        std::thread::sleep(Duration::from_secs(1));
        drop(mic);
        let v = got.lock().clone();
        println!("microphone: {} samples in 1 s, {:.1} Hz", v.len(), freq(&v, RATE));
        assert!((freq(&v[v.len() / 4..], RATE) - 440.0).abs() < 6.0 && (40_000..56_000).contains(&v.len()));

        if let Ok(restart) = std::env::var("HEARTH_RESTART") {
            sh(&restart);
            sink("hearth_a", "Living room speakers");
            sh("pactl set-default-sink hearth_a");
            std::thread::sleep(Duration::from_secs(3));
            assert!(plays("hearth_a"), "after the server restarted");
        }
        let t = std::time::Instant::now();
        drop(call);
        std::thread::sleep(Duration::from_millis(300));
        assert!(sh("pactl list short sink-inputs").is_empty(), "closed at the end");
        println!("closed within {} ms", t.elapsed().as_millis());
    }
}
