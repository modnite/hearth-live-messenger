//! Native Hearth calls.
//!
//! One [`CallEngine`] per call window. It joins the LiveKit room with a token from the Hearth
//! server, publishes the microphone and plays everyone else through the speakers with Hearth's
//! own sound path ([`audio`]: each device opened in its native format or through the Linux sound server, with WebRTC's echo
//! cancelling, noise suppression and gain control), and sends the webcam. The window listens to [`CallEvent`]s and asks
//! for the latest [`Picture`] of each person on its own frame timer.
//!
//! Reliability rules carried over from the earlier call page, each learnt from a real failure:
//! - The people list is rebuilt from the room's current state on every change, never patched
//!   from one event, so a stale "left" of an earlier session cannot remove the new one.
//! - The microphone is published before, and independently of, the camera: a missing or busy
//!   camera never leaves someone unheard, and "joined" is reported once the mic is out.
//! - A connection LiveKit could not resume is reported as `RejoinNeeded` (the window fetches a
//!   fresh token and joins again); the call ends only when the person leaves or it is ended.

mod audio;
mod background;
mod camera;
mod chip;
mod echo;
mod line;
mod pace;
#[cfg(windows)]
mod dshow;
#[cfg(windows)]
mod gpu;
#[cfg(windows)]
mod gpucheck;
#[cfg(windows)]
mod gpushare;
mod h264;
#[cfg(windows)]
mod mf;
mod model;
mod person;
mod pixels;
mod route;
#[cfg(target_os = "linux")]
mod pulse;
mod screen;
mod sharelog;
mod sharefit;
#[cfg(not(feature = "test-camera"))]
mod small;
#[cfg(feature = "test-camera")]
pub mod small;
mod truerate;
mod uplink;
#[cfg(any(target_os = "linux", feature = "test-camera"))]
mod vulkan;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod win_audio;
#[cfg(target_os = "linux")]
mod v4l2;

#[cfg(target_os = "linux")]
pub use audio::{MicRecording, RATE};
#[cfg(feature = "test-camera")]
pub use chip::try_vulkan;
#[cfg(target_os = "linux")]
pub use {chip::linux::answer as answer_chip_question, screen::linux::prepare_session};
pub use screen::{share_choices, wayland as share_picked_by_desktop, ShareChoice, ShareKind, SharePick, ShareQuality, Thumb};

/// Call this last when the app quits on purpose. Without it, quitting in a call could look like the graphics chip
/// had taken the app down.
pub fn quitting() {
    #[cfg(windows)]
    gpucheck::quitting();
}

pub use model::{CallEvent, CallParticipant, Connection, Devices, LocalMedia, MediaDevice, Picture};

use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::StreamExt;
use livekit::e2ee::key_provider::{KeyProvider, KeyProviderOptions};
use livekit::e2ee::{E2eeOptions, EncryptionType};
use livekit::options::{DegradationPreference, compute_appropriate_encoding, compute_default_simulcast_presets, TrackPublishOptions, VideoCodec, VideoEncoderBackend, VideoEncoding, VideoPreset};
use livekit::prelude::*;
use livekit::track::VideoQuality;
use livekit::webrtc::stats::RtcStats;
use livekit::webrtc::prelude::{
    I420Buffer, RtcVideoSource, VideoBuffer, VideoFrame, VideoResolution, VideoRotation,
};
use livekit::webrtc::video_frame::{EncodedFrameType, EncodedVideoCodec, EncodedVideoFrame};
use livekit::webrtc::video_source::native::NativeVideoSource;
use livekit::webrtc::video_stream::native::NativeVideoStream;
use parking_lot::Mutex;
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use audio::CallAudio;
pub use background::Background;
use background::BackgroundFilter;
use camera::Camera;
use line::{own_address, Line, Moves, Traffic};
use pace::Pace;
use sharefit::ShareFit;
use uplink::{Sending, Uplink};
use livekit::webrtc::audio_source::RtcAudioSource;
use model::user_of;

/// The id this device's own camera picture is kept under.
pub const LOCAL: &str = "local";

/// How long one attempt to reach the call server may take.
const CONNECT_LIMIT: Duration = Duration::from_secs(20);
/// Someone's camera can be sent anew in the middle of a call: their app picks another way to send it when their line
/// changes. The new picture takes a second or two, and the old one stays that long, so their camera doesn't seem to go
/// off and on. Gone for longer than this, it was turned off. The same rule and times are in the web app (heldCamera.ts)
/// and the Android app (HeldCamera.kt): change all three together.
const CAMERA_GONE: Duration = Duration::from_secs(2);
/// A new camera was announced: its picture gets longer to arrive.
const CAMERA_COMING: Duration = Duration::from_secs(5);
/// A camera sent anew counts as arrived this long after its first picture went out: the others need a moment to get it.
const CAMERA_ARRIVES: Duration = Duration::from_secs(3);
/// With nobody looking, no picture ever goes out.
const CAMERA_FLOWS: Duration = Duration::from_secs(6);
/// One attempt to move the call to another network gets this long before the next.
const MOVE_AGAIN_AFTER: Duration = Duration::from_secs(10);

#[derive(Default)]
struct State {
    room: Option<Arc<Room>>,
    generation: u64,
    leaving: bool,
    /// The call was left for good; nothing may open or join any more.
    over: bool,
    joined_once: bool,
    mic_on: bool,
    cam_on: bool,
    muted_for_me: HashSet<String>,
    speaking: HashSet<String>,
    audio: Option<Arc<CallAudio>>,
    mic_track: Option<LocalAudioTrack>,
    camera: Option<Camera>,
    cam_source: Option<NativeVideoSource>,
    cam_track: Option<LocalVideoTrack>,
    /// The camera sent anew, until the others have a picture of it. Both run until then.
    cam_next: Option<(NativeVideoSource, LocalVideoTrack)>,
    /// The way it is sent no longer fits, so the next picture sends it anew.
    cam_anew: bool,
    /// Width, height and pictures per second.
    cam_size: (u32, u32, u32),
    cam_publishing: bool,
    /// The camera goes out as one picture that adapts to a slow line, not in several sizes.
    cam_single: bool,
    video_readers: HashMap<String, JoinHandle<()>>,
    /// Which track each picture comes from now (by its sid).
    showing: HashMap<String, String>,
    /// Cameras that just stopped, and since when: their last picture stays for a moment (see [`keeps_picture`]).
    held: HashMap<String, Instant>,
    /// The others in the order they came, and since when they are gone (see [`keep_people`]).
    people: Vec<(CallParticipant, Option<Instant>)>,
    people_timer: bool,
    events_task: Option<JoinHandle<()>>,
    mic_device: Option<String>,
    keep_noise: bool,
    speaker_device: Option<String>,
    camera_device: Option<String>,
    screen: Option<screen::ScreenShare>,
    screen_track: Option<LocalVideoTrack>,
    /// Where the shared pictures go. It stays when something else is shared instead, so for the
    /// others the picture just changes.
    /// Its video, and whether the graphics chip compresses it.
    screen_source: Option<(NativeVideoSource, ShareQuality, bool)>,
    /// What was picked instead, until its first picture is there.
    screen_next: Option<screen::ScreenShare>,
    screen_starting: bool,
    share_quality: Option<ShareQuality>,
    /// The share is being started anew in another quality.
    screen_anew: bool,
}

struct Inner {
    events: broadcast::Sender<CallEvent>,
    state: Mutex<State>,
    pictures: Mutex<HashMap<String, Picture>>,
    /// How big each picture is shown, in screen pixels, and whether it fills that space.
    shown: Mutex<HashMap<String, ((u32, u32), bool)>>,
    /// Nobody can see the call's window, so no pictures are made for it.
    hidden: AtomicBool,
    share_flow: Arc<sharefit::Flow>,
    /// What happens to the room behind me, and the filter doing it (kept only while it is wanted).
    background: Mutex<Background>,
    filter: Mutex<Option<BackgroundFilter>>,
    /// The background could not be shown, so my camera was turned off. Turning the background off brings it back.
    background_broke: AtomicBool,
    rt: tokio::runtime::Handle,
}

/// One call's media. Cheap to clone; every clone is the same call.
#[derive(Clone)]
pub struct CallEngine {
    inner: Arc<Inner>,
}

impl CallEngine {
    /// Must be called inside a tokio runtime (it keeps the handle for its background work).
    pub fn new() -> Self {
        let (events, _) = broadcast::channel(256);
        CallEngine {
            inner: Arc::new(Inner {
                events,
                state: Mutex::new(State { mic_on: true, cam_on: true, ..Default::default() }),
                pictures: Mutex::new(HashMap::new()),
                shown: Mutex::new(HashMap::new()),
                hidden: AtomicBool::new(false),
                share_flow: Default::default(),
                background: Mutex::new(Background::Off),
                filter: Mutex::new(None),
                background_broke: AtomicBool::new(false),
                rt: tokio::runtime::Handle::current(),
            }),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CallEvent> {
        self.inner.events.subscribe()
    }

    fn emit(&self, e: CallEvent) {
        let _ = self.inner.events.send(e);
    }

    /// The latest picture of one person (LOCAL for this device's camera).
    pub fn picture(&self, id: &str) -> Option<Picture> {
        self.inner.pictures.lock().get(id).cloned()
    }

    /// The size a picture is shown in; it is then made in that size, smoothly. `fill`: it fills the space and is cut
    /// at the edges, otherwise it is seen whole.
    pub fn set_shown(&self, id: &str, size: (u32, u32), fill: bool) {
        let mut shown = self.inner.shown.lock();
        if shown.get(id) != Some(&(size, fill)) {
            shown.insert(id.to_string(), (size, fill));
        }
    }

    /// While the call's window is minimised no pictures are made for it. My own camera still goes out.
    pub fn set_hidden(&self, hidden: bool) {
        self.inner.hidden.store(hidden, Ordering::Relaxed);
    }

    fn hidden(&self) -> bool {
        self.inner.hidden.load(Ordering::Relaxed)
    }

    /// The size to make a picture of `id` in.
    fn size_for(&self, id: &str, full: (u32, u32)) -> (u32, u32) {
        self.inner.shown.lock().get(id).and_then(|(space, fill)| shown_size(full, *space, *fill)).unwrap_or(full)
    }

    pub fn mic_on(&self) -> bool {
        self.inner.state.lock().mic_on
    }

    pub fn camera_on(&self) -> bool {
        self.inner.state.lock().cam_on
    }

    // ------------------------------------------------------------------ devices

    pub fn microphones(&self) -> Vec<MediaDevice> {
        audio::microphones()
    }

    pub fn speakers(&self) -> Vec<MediaDevice> {
        audio::speakers()
    }

    /// Whether a call should start with the camera on: with a real camera, or a virtual one that was picked.
    /// OBS's is there on every computer that has OBS, whether or not it is started.
    pub fn camera_ready(picked: Option<&str>) -> bool {
        Camera::list().iter().any(|d| !d.id.starts_with("ds:") || picked == Some(d.id.as_str()))
    }

    pub fn cameras() -> Vec<MediaDevice> {
        Camera::list()
    }

    /// The person's own pick during a call (None = the system's default). Unlike [`Self::set_devices`] it counts even
    /// when it is what was saved, because connected earbuds may have taken over since.
    pub fn pick_microphone(&self, id: Option<String>) {
        let mut s = self.inner.state.lock();
        if let Some(audio) = &s.audio {
            audio.set_microphone(id.clone());
        }
        s.mic_device = id;
    }

    /// Whether background noise is taken out of the microphone (it is unless told otherwise).
    pub fn set_less_noise(&self, on: bool) {
        let mut s = self.inner.state.lock();
        s.keep_noise = !on;
        if let Some(audio) = &s.audio {
            audio.set_less_noise(on);
        }
    }

    pub fn pick_speaker(&self, id: Option<String>) {
        let mut s = self.inner.state.lock();
        if let Some(audio) = &s.audio {
            audio.set_speaker(id.clone());
        }
        s.speaker_device = id;
    }

    /// Picks the devices (None = the system's default). Takes effect at once during a call;
    /// only a device that actually changed is reopened.
    pub fn set_devices(&self, mic: Option<String>, speaker: Option<String>, camera: Option<String>) {
        let restart_cam;
        {
            let mut s = self.inner.state.lock();
            restart_cam = s.camera_device != camera && s.camera.is_some();
            if let Some(audio) = &s.audio {
                if s.mic_device != mic {
                    audio.set_microphone(mic.clone());
                }
                if s.speaker_device != speaker {
                    audio.set_speaker(speaker.clone());
                }
            }
            s.mic_device = mic;
            s.speaker_device = speaker;
            s.camera_device = camera;
        }
        if restart_cam {
            let me = self.clone();
            self.inner.rt.spawn(async move {
                me.stop_camera();
                let generation = me.inner.state.lock().generation;
                me.start_camera(generation).await;
            });
        }
    }

    // ------------------------------------------------------------------ preview

    /// Opens the camera before joining so the person sees themselves; the same camera carries on into the call.
    pub async fn start_preview(&self) {
        let (on, running, generation) = {
            let s = self.inner.state.lock();
            (s.cam_on, s.camera.is_some(), s.generation)
        };
        if on && !running {
            self.start_camera(generation).await;
        }
    }

    // ------------------------------------------------------------------ join

    /// Joins the media room, or joins it again with a fresh token. `key` is the shared secret of an encrypted
    /// chat: sound and pictures are then sealed on this device. An engine is one call: once it was left, a join
    /// that was still on its way does nothing, so no microphone stays open behind a closed window.
    pub async fn join(&self, url: &str, token: &str, mic: bool, cam: bool, key: Option<&str>) -> Result<(), String> {
        let generation;
        {
            let mut s = self.inner.state.lock();
            if s.over {
                return Ok(());
            }
            s.generation += 1;
            generation = s.generation;
            s.leaving = false;
            s.cam_single = false;
            s.mic_on = mic;
            s.cam_on = cam;
        }
        self.drop_room().await;
        // trying out the graphics chip takes a moment, which neither the camera nor a share should have to wait for
        drop(tokio::task::spawn_blocking(chip::available));

        // Speakers and microphone (kept across rejoins).
        {
            let mut s = self.inner.state.lock();
            if s.generation != generation {
                return Ok(());
            }
            if s.audio.is_none() {
                let events = self.inner.events.clone();
                let on_error: audio::ErrorSink = Arc::new(move |m: String| {
                    let _ = events.send(CallEvent::Failed(m));
                });
                let events = self.inner.events.clone();
                let on_devices: audio::DeviceSink = Arc::new(move |d| {
                    let _ = events.send(CallEvent::Devices(d));
                });
                let a = CallAudio::start(self.inner.rt.clone(), s.mic_device.clone(), s.speaker_device.clone(), mic, !s.keep_noise, on_error, on_devices);
                for id in &s.muted_for_me {
                    a.set_muted(id, true);
                }
                s.audio = Some(Arc::new(a));
            } else if let Some(a) = &s.audio {
                a.set_mic_on(mic);
            }
        }

        let mut options = RoomOptions::default();
        options.auto_subscribe = true;
        options.adaptive_stream = false;
        options.dynacast = true;
        if let Some(key) = key {
            // The library's default key settings are the ones every Hearth client uses.
            let provider = KeyProvider::with_shared_key(KeyProviderOptions::default(), key.as_bytes().to_vec());
            options.encryption = Some(E2eeOptions { encryption_type: EncryptionType::Gcm, key_provider: provider });
        }
        let started = std::time::Instant::now();
        let (room, rx) = match tokio::time::timeout(CONNECT_LIMIT, Room::connect(url, token, options)).await {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => {
                log::warn!("call: connect failed after {} ms: {e}", started.elapsed().as_millis());
                return Err(e.to_string());
            }
            Err(_) => {
                log::warn!("call: connect timed out");
                return Err("the call server did not answer".into());
            }
        };
        log::info!("call: connected to the media room in {} ms", started.elapsed().as_millis());
        let room = Arc::new(room);
        {
            let mut s = self.inner.state.lock();
            if s.generation != generation {
                let r = room.clone();
                self.inner.rt.spawn(async move {
                    let _ = r.close().await;
                });
                return Ok(());
            }
            s.room = Some(room.clone());
        }
        let me = self.clone();
        let task = self.inner.rt.spawn(async move { me.event_loop(rx, generation).await });
        self.inner.state.lock().events_task = Some(task);

        // People already there: their cameras and voices.
        for (_, p) in room.remote_participants() {
            for (_, publication) in p.track_publications() {
                match publication.track() {
                    Some(RemoteTrack::Video(v)) => self.start_video_reader(&publication, picture_key(&p.identity().to_string(), publication.source()), v, generation),
                    Some(RemoteTrack::Audio(a)) => self.start_voice(publication.sid().to_string(), p.identity().to_string(), a),
                    None => {}
                }
            }
        }

        // Microphone first: it is what makes this person part of the call.
        self.publish_mic(&room).await;

        let (rejoined, cam_wanted) = {
            let mut s = self.inner.state.lock();
            if s.generation != generation {
                return Ok(());
            }
            let r = s.joined_once;
            s.joined_once = true;
            (r, s.cam_on)
        };
        let identity = room.local_participant().identity().to_string();
        self.emit(CallEvent::Joined { identity, rejoined });
        self.report_participants();
        self.report_local();
        {
            let me = self.clone();
            self.inner.rt.spawn(async move { me.watch_connection(room, generation).await });
        }

        // The camera follows on its own; a camera that fails or hangs cannot hold up the call.
        if cam_wanted {
            let me = self.clone();
            self.inner.rt.spawn(async move {
                let running = me.inner.state.lock().camera.is_some();
                if running {
                    me.ensure_camera_published();
                } else {
                    me.start_camera(generation).await;
                }
            });
        }
        Ok(())
    }

    /// Watches the connection for as long as the room is up. The library notices a dead line late, and its own
    /// repair can stall, so the call also counts as lost when nothing at all arrives any more; still lost a while
    /// later, it asks for a new join. When the computer moves to another network the call moves over at once.
    async fn watch_connection(&self, room: Arc<Room>, generation: u64) {
        let mut line = Line::new(Instant::now());
        let mut moves = Moves::new(own_address());
        let mut moved_at: Option<Instant> = None;
        let mut uplink = Uplink::new(Instant::now());
        let mut share_fit = ShareFit::default();
        let mut cam_was_on = false;
        let mut lost = false;
        let mut share_log = sharelog::ShareLog::default();
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let stats = tokio::time::timeout(Duration::from_secs(2), room.get_stats()).await.ok().and_then(|r| r.ok());
            if let Some(s) = &stats {
                let track = self.inner.state.lock().screen_track.as_ref().map(|t| t.rtc_track().id());
                share_log.look(&s.publisher_stats, track.as_deref());
            }
            let traffic = stats.as_ref().and_then(|s| Traffic::of(&s.publisher_stats, &s.subscriber_stats));
            {
                let s = self.inner.state.lock();
                if s.generation != generation || s.leaving {
                    return;
                }
            }
            let state = room.connection_state();
            if state == ConnectionState::Disconnected {
                return; // the event loop deals with it
            }
            let now = Instant::now();
            let connected = state == ConnectionState::Connected;
            let (now_lost, rejoin) = line.look(traffic, connected, now);
            if now_lost != lost {
                lost = now_lost;
                log::info!("call: connection {} ({state:?})", if lost { "lost" } else { "back" });
                self.emit(CallEvent::Connection(if lost { Connection::Reconnecting } else { Connection::Reconnected }));
            }
            if rejoin {
                self.emit(CallEvent::RejoinNeeded("nothing arrived for too long".into()));
                return;
            }
            let address = own_address();
            let moved = moves.look(address);
            if connected && (moved || (lost && address.is_some())) && moved_at.is_none_or(|t| now.duration_since(t) >= MOVE_AGAIN_AFTER) {
                moved_at = Some(now);
                log::info!("call: {}, moving the call over", if moved { "another network" } else { "nothing arrives" });
                uplink.new_line(now);
                share_fit = ShareFit::default();
                let room = room.clone();
                self.inner.rt.spawn(async move {
                    // A new connection, not a repair of the old one: after a repair the server goes on believing the
                    // line to be as slow as in the old network's last moments, and pictures stay tiny for minutes.
                    if let Err(e) = room.simulate_scenario(livekit::SimulateScenario::FullReconnect).await {
                        log::warn!("call: could not move over: {e}");
                    }
                });
                continue;
            }
            if let (Some(stats), true, false) = (&stats, connected, lost) {
                self.fit_camera_to_line(&room, &stats.publisher_stats, &mut uplink, &mut cam_was_on, now);
                self.fit_share_to_line(&stats.publisher_stats, &mut share_fit);
            }
        }
    }

    /// Makes a shared screen that moves smaller when its pictures don't get through.
    fn fit_share_to_line(&self, stats: &[RtcStats], fit: &mut ShareFit) {
        let track = {
            let s = self.inner.state.lock();
            s.screen_track.as_ref().filter(|_| s.screen_source.as_ref().is_some_and(|(_, q, chip)| q.may_shrink() && !chip)).map(|t| t.rtc_track().id())
        };
        let source = track.and_then(|id| {
            stats.iter().find_map(|s| match s {
                RtcStats::MediaSource(m) if m.source.track_identifier == id => Some(&m.rtc.id),
                _ => None,
            })
        });
        let Some(source) = source else {
            *fit = ShareFit::default();
            self.inner.share_flow.whole();
            return;
        };
        // not sent at all while the line has just begun, or while everybody watching gets the small one
        if let Some(o) = small::whole(stats, source).filter(|o| o.outbound.active && o.outbound.frames_per_second > 0.0) {
            let line = stats.iter().filter_map(|s| match s {
                RtcStats::CandidatePair(p) => Some(p.candidate_pair.available_outgoing_bitrate),
                _ => None,
            });
            fit.look(&self.inner.share_flow, o.outbound.frames_per_second, line.fold(0.0, f64::max));
        }
    }

    /// Looks at the line of my camera and sends it the way the line can take. The camera itself keeps running.
    fn fit_camera_to_line(&self, room: &Room, stats: &[RtcStats], uplink: &mut Uplink, cam_was_on: &mut bool, now: Instant) {
        let (size, sid) = {
            let s = self.inner.state.lock();
            if s.cam_publishing {
                return; // two may be sent now
            }
            (s.cam_size, s.cam_track.as_ref().map(|t| t.sid().to_string()))
        };
        if sid.is_none() {
            *cam_was_on = false;
            return;
        }
        if !std::mem::replace(cam_was_on, true) {
            uplink.new_line(now);
        }
        let options = camera_options(size.0, size.1, size.2, false);
        let need: u64 = options.video_encoding.iter().map(|e| e.max_bitrate).chain(options.simulcast_layers.iter().flatten().map(|p| p.encoding.max_bitrate)).sum();
        let mut available: Option<f64> = None;
        let mut sizes = Vec::new();
        for s in stats {
            match s {
                RtcStats::CandidatePair(p) if p.candidate_pair.available_outgoing_bitrate > 0.0 => {
                    available = Some(available.unwrap_or(0.0).max(p.candidate_pair.available_outgoing_bitrate));
                }
                // My shared screen goes out in one size and has no name.
                RtcStats::OutboundRtp(o) if o.stream.kind == "video" && !o.outbound.rid.is_empty() && o.outbound.active => {
                    sizes.push((o.outbound.rid == "f", o.outbound.frames_per_second, o.outbound.quality_limitation_reason));
                }
                _ => {}
            }
        }
        let held_back = uplink::held_back(&sizes);
        let before = uplink.sending();
        let sending = uplink.look(now, need as f64, available, held_back, room.remote_participants().len() == 1);
        if sending == before {
            return;
        }
        log::info!("call: upload of about {:.0} kbit/s, sending {}", available.unwrap_or(0.0) / 1000.0, if sending == Sending::One { "one picture that adapts" } else { "every size" });
        self.inner.state.lock().cam_single = sending == Sending::One;
        self.ensure_camera_published();
    }

    async fn event_loop(&self, mut rx: tokio::sync::mpsc::UnboundedReceiver<RoomEvent>, generation: u64) {
        while let Some(event) = rx.recv().await {
            if self.inner.state.lock().generation != generation {
                break;
            }
            match event {
                RoomEvent::TrackSubscribed { track, publication, participant } => {
                    let identity = participant.identity().to_string();
                    match track {
                        RemoteTrack::Video(v) => self.start_video_reader(&publication, picture_key(&identity, publication.source()), v, generation),
                        RemoteTrack::Audio(a) => self.start_voice(publication.sid().to_string(), identity, a),
                    }
                    self.report_participants();
                }
                RoomEvent::TrackUnsubscribed { publication, participant, .. } => {
                    let sid = publication.sid().to_string();
                    let (reader, audio) = {
                        let mut s = self.inner.state.lock();
                        (s.video_readers.remove(&sid), s.audio.clone())
                    };
                    if let Some(h) = reader {
                        h.abort();
                        self.picture_stopped(picture_key(&participant.identity().to_string(), publication.source()), &sid, publication.is_muted(), generation);
                    }
                    if let Some(a) = audio {
                        a.remove_voice(&sid);
                    }
                    self.report_participants();
                }
                RoomEvent::ActiveSpeakersChanged { speakers } => {
                    self.inner.state.lock().speaking = speakers.iter().map(|p| p.identity().to_string()).collect();
                    self.report_participants();
                }
                RoomEvent::Reconnecting => self.emit(CallEvent::Connection(Connection::Reconnecting)),
                RoomEvent::Reconnected => {
                    self.emit(CallEvent::Connection(Connection::Reconnected));
                    self.report_participants();
                }
                RoomEvent::Disconnected { reason } => {
                    self.on_disconnected(reason);
                    break;
                }
                RoomEvent::E2eeStateChanged { participant, state } => {
                    log::info!("call: encryption with {}: {state:?}", participant.identity());
                }
                RoomEvent::ParticipantConnected(_)
                | RoomEvent::ParticipantDisconnected(_)
                | RoomEvent::TrackMuted { .. }
                | RoomEvent::TrackUnmuted { .. }
                | RoomEvent::TrackPublished { .. }
                | RoomEvent::TrackUnpublished { .. }
                | RoomEvent::ParticipantNameChanged { .. } => self.report_participants(),
                _ => {}
            }
        }
    }

    fn on_disconnected(&self, reason: livekit::DisconnectReason) {
        if self.inner.state.lock().leaving {
            return;
        }
        match reason {
            livekit::DisconnectReason::DuplicateIdentity => {
                self.inner.state.lock().leaving = true;
                self.stop_devices();
                self.emit(CallEvent::Replaced);
            }
            livekit::DisconnectReason::RoomDeleted | livekit::DisconnectReason::RoomClosed => {
                self.inner.state.lock().leaving = true;
                self.stop_devices();
                self.emit(CallEvent::Left { reason: "ended".into() });
            }
            livekit::DisconnectReason::ParticipantRemoved => {
                self.inner.state.lock().leaving = true;
                self.stop_devices();
                self.emit(CallEvent::Left { reason: "removed".into() });
            }
            livekit::DisconnectReason::ClientInitiated => {}
            other => {
                // LiveKit gave up resuming: join again with a fresh token; devices stay open.
                self.emit(CallEvent::Connection(Connection::Reconnecting));
                self.emit(CallEvent::RejoinNeeded(format!("{other:?}")));
            }
        }
    }

    // ------------------------------------------------------------------ remote video

    /// A track with someone's picture ended.
    fn picture_stopped(&self, key: String, sid: &str, muted: bool, generation: u64) {
        {
            let mut s = self.inner.state.lock();
            if s.showing.get(&key).is_some_and(|now| now != sid) {
                return; // another one took its place already
            }
            s.showing.remove(&key);
            // The last frame of a shared screen must not stay behind.
            if key.starts_with(SCREEN) || muted {
                drop(s);
                self.inner.pictures.lock().remove(&key);
                return;
            }
            s.held.insert(key.clone(), Instant::now());
        }
        let me = self.clone();
        self.inner.rt.spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(100)).await;
                let room = {
                    let s = me.inner.state.lock();
                    if s.generation != generation || !s.held.contains_key(&key) {
                        return;
                    }
                    s.room.clone()
                };
                // My own line is gone: nothing is known in that time, so it doesn't count.
                if room.as_ref().is_some_and(|r| r.connection_state() != ConnectionState::Connected) {
                    if let Some(since) = me.inner.state.lock().held.get_mut(&key) {
                        *since = Instant::now();
                    }
                    continue;
                }
                let coming = room.is_some_and(|r| {
                    r.remote_participants().into_values().filter(|p| p.identity().to_string() == key).any(|p| {
                        p.track_publications().into_values().any(|x| x.kind() == TrackKind::Video && x.source() != TrackSource::Screenshare && !x.is_muted())
                    })
                });
                let mut s = me.inner.state.lock();
                let Some(since) = s.held.get(&key).copied() else { return };
                if keeps_picture(since.elapsed(), coming) {
                    continue;
                }
                s.held.remove(&key);
                drop(s);
                me.inner.pictures.lock().remove(&key);
                me.report_participants();
                return;
            }
        });
    }

    fn start_video_reader(&self, publication: &RemoteTrackPublication, identity: String, track: RemoteVideoTrack, generation: u64) {
        let publication = publication.clone();
        let sid = publication.sid().to_string();
        let own = sid.clone();
        let me = self.clone();
        let id = identity.clone();
        let handle = self.inner.rt.spawn(async move {
            let mut stream = NativeVideoStream::new(track.rtc_track());
            let subscribed = std::time::Instant::now();
            let mut first = true;
            let mut pace = Pace::new();
            let mut asked = Asked::new();
            // the last picture as it came, for when the space it is shown in changes and no new one comes
            let mut last: Option<(I420Buffer, (u32, u32))> = None;
            loop {
                let frame = match tokio::time::timeout(RESIZED, stream.next()).await {
                    Ok(Some(frame)) => frame,
                    Ok(None) => break,
                    Err(_) => {
                        {
                            let s = me.inner.state.lock();
                            if s.generation != generation || (!first && s.showing.get(&id) != Some(&own)) {
                                break;
                            }
                        }
                        me.ask_for_size(&publication, &id, &mut asked);
                        if let Some((full, made)) = last.as_mut().filter(|_| !pace.late() && !me.hidden()) {
                            let size = me.size_for(&id, (full.width(), full.height()));
                            if size != *made {
                                *made = size;
                                let picture = screen::picture_in(full, size);
                                me.inner.pictures.lock().insert(id.clone(), picture);
                            }
                        }
                        continue;
                    }
                };
                // a camera that stops can send one last black picture of a few pixels
                if frame.buffer.width() <= 16 || frame.buffer.height() <= 16 {
                    continue;
                }
                if first {
                    first = false;
                    let mut s = me.inner.state.lock();
                    s.held.remove(&id);
                    s.showing.insert(id.clone(), own.clone());
                    drop(s);
                    me.report_participants();
                    log::info!("call: first picture from {id} {} ms after subscribing", subscribed.elapsed().as_millis());
                }
                {
                    // While a camera is sent anew both tracks can be here for a moment: the new one counts.
                    let s = me.inner.state.lock();
                    if s.generation != generation || s.showing.get(&id) != Some(&own) {
                        break;
                    }
                }
                let (w, h) = (frame.buffer.width(), frame.buffer.height());
                let began = Instant::now();
                if !pace.came(subscribed.elapsed().as_micros() as i64, frame.timestamp_us, began) {
                    continue;
                }
                me.ask_for_size(&publication, &id, &mut asked);
                let mut full = frame.buffer.to_i420();
                if me.hidden() {
                    last = Some((full, (0, 0)));
                    continue;
                }
                let size = pace.size((w, h), me.size_for(&id, (w, h)), began);
                let picture = screen::picture_in(&mut full, size);
                pace.made(began.elapsed(), Instant::now());
                me.inner.pictures.lock().insert(id.clone(), picture);
                last = Some((full, size));
            }
        });
        if let Some(old) = self.inner.state.lock().video_readers.insert(sid, handle) {
            old.abort();
        }
        let _ = identity;
    }

    /// Tells the server how large this camera is shown here. It asks the camera's owner only for the sizes somebody
    /// shows, and the largest costs their computer as much as everything else in the call together.
    fn ask_for_size(&self, publication: &RemoteTrackPublication, id: &str, asked: &mut Asked) {
        let TrackDimension(w, h) = publication.dimension();
        if publication.source() != TrackSource::Camera || !publication.simulcasted() || w.max(h) < 960 {
            return; // less than three sizes
        }
        let shown = self.inner.shown.lock().get(id).copied();
        if let Some(quality) = asked.look(quality_for((w, h), shown, self.hidden()), Instant::now()) {
            log::info!("call: asking for {quality:?} of {id} ({w}x{h}, shown in {shown:?})");
            publication.set_video_quality(quality);
        }
    }

    // ------------------------------------------------------------------ voices

    fn start_voice(&self, sid: String, identity: String, track: RemoteAudioTrack) {
        let audio = self.inner.state.lock().audio.clone();
        if let Some(a) = audio {
            a.add_voice(sid, identity, track);
        }
    }

    // ------------------------------------------------------------------ microphone

    async fn publish_mic(&self, room: &Room) {
        let (source, mic_on) = {
            let s = self.inner.state.lock();
            (s.audio.as_ref().map(|a| a.source()), s.mic_on)
        };
        let Some(source) = source else { return };
        let track = LocalAudioTrack::create_audio_track("microphone", RtcAudioSource::Native(source));
        let options = TrackPublishOptions { source: TrackSource::Microphone, dtx: true, red: true, ..Default::default() };
        match room.local_participant().publish_track(LocalTrack::Audio(track.clone()), options).await {
            Ok(_) => {
                if !mic_on {
                    track.mute();
                }
                self.inner.state.lock().mic_track = Some(track);
            }
            Err(e) => self.emit(CallEvent::Failed(format!("Your microphone could not be sent ({e})."))),
        }
    }

    pub async fn set_mic(&self, on: bool) {
        {
            let mut s = self.inner.state.lock();
            s.mic_on = on;
            if let Some(t) = &s.mic_track {
                if on { t.unmute() } else { t.mute() }
            }
            if let Some(a) = &s.audio {
                // Closed while muted, so the system's "microphone in use" light goes out too.
                a.set_mic_on(on);
            }
        }
        self.report_local();
        self.report_participants();
    }

    // ------------------------------------------------------------------ camera

    async fn start_camera(&self, generation: u64) {
        self.inner.background_broke.store(false, Ordering::SeqCst);
        let device = self.inner.state.lock().camera_device.clone();
        let me = self.clone();
        let sink: camera::PictureSink = Arc::new(move |p, captured_us, rate| me.on_camera_picture(p, captured_us, rate));
        let result = tokio::task::spawn_blocking(move || Camera::start(device.as_deref(), sink)).await;
        let result = match result {
            Ok(r) => r,
            Err(e) => Err(e.to_string()),
        };
        match result {
            Ok(cam) => {
                let mut s = self.inner.state.lock();
                if s.generation != generation || !s.cam_on {
                    drop(s);
                    cam.stop();
                    return;
                }
                if let Some(old) = s.camera.replace(cam) {
                    drop(s);
                    old.stop();
                }
            }
            Err(message) => {
                {
                    let mut s = self.inner.state.lock();
                    if s.generation != generation {
                        return;
                    }
                    s.cam_on = false;
                }
                self.emit(CallEvent::Failed(message));
                self.report_local();
                self.report_participants();
            }
        }
    }

    /// Blurs or removes the room behind me, for everyone in the call. At once, also mid-call.
    pub fn set_background(&self, what: Background) {
        *self.inner.background.lock() = what;
        if self.camera_comes_back(what) {
            let me = self.clone();
            self.inner.rt.spawn(async move { me.set_camera(true).await });
        }
    }

    fn camera_comes_back(&self, what: Background) -> bool {
        what == Background::Off && self.inner.background_broke.swap(false, Ordering::SeqCst)
    }

    /// Runs on a thread of the camera's, so a slow computer sends fewer pictures and nothing else waits.
    /// False: the background is on but could not be made, so the picture still shows the room.
    fn change_background(&self, picture: &mut I420Buffer, rate: u32) -> bool {
        let what = *self.inner.background.lock();
        let mut filter = self.inner.filter.lock();
        if what == Background::Off {
            *filter = None;
            return true;
        }
        let changed = catch_unwind(AssertUnwindSafe(|| filter.get_or_insert_with(BackgroundFilter::new).keeping_up(rate).apply(picture, what))).unwrap_or(false);
        if !changed {
            *filter = None;
        }
        changed
    }

    /// Someone who hides their room relies on it: rather than show it, the camera goes off and the call goes on.
    fn background_failed(&self) {
        if self.inner.background_broke.swap(true, Ordering::SeqCst) {
            return;
        }
        log::warn!("call: the background could not be shown, turning the camera off");
        let me = self.clone();
        self.inner.rt.spawn(async move {
            if me.camera_comes_back(*me.inner.background.lock()) {
                return; // turned off in the meantime: the pictures go out again by themselves
            }
            me.switch_camera(false).await;
            me.emit(CallEvent::Failed("Your background isn't working, so your camera is off. Turn the background off to get the camera back.".into()));
        });
    }

    fn on_camera_picture(&self, mut picture: I420Buffer, captured_us: i64, rate: u32) {
        if !self.change_background(&mut picture, rate) {
            self.background_failed();
            return;
        }
        let (sources, publish) = {
            let mut s = self.inner.state.lock();
            if !s.cam_on {
                return;
            }
            let size = (picture.width(), picture.height(), rate);
            let room_up = s.room.is_some();
            if s.cam_size != size {
                s.cam_size = size;
                s.cam_anew = true;
            }
            let publish = room_up && (s.cam_source.is_none() || s.cam_anew) && !s.cam_publishing;
            if publish {
                s.cam_publishing = true;
            }
            ([s.cam_source.clone(), s.cam_next.as_ref().map(|(source, _)| source.clone())], publish)
        };
        if sources.iter().any(Option::is_some) {
            // A real capture time: with 0 on every frame WebRTC saw no time pass between
            // pictures, which upset its frame-rate and bitrate control (slow, choppy video).
            let frame = VideoFrame { rotation: VideoRotation::VideoRotation0, timestamp_us: captured_us, frame_metadata: None, buffer: picture };
            for source in sources.iter().flatten() {
                send_picture(source, &frame);
            }
            picture = frame.buffer;
        }
        if !self.hidden() {
            let size = self.size_for(LOCAL, (picture.width(), picture.height()));
            let picture = screen::picture_in(&mut picture, size);
            self.inner.pictures.lock().insert(LOCAL.to_string(), picture);
        }
        if publish {
            let me = self.clone();
            self.inner.rt.spawn(async move { me.publish_camera().await });
        }
    }

    /// The next picture sends the camera, anew if it already goes out.
    fn ensure_camera_published(&self) {
        self.inner.state.lock().cam_anew = true;
    }

    /// A track keeps the sizes it was published with. So when the camera already goes out, another track with the same
    /// pictures is published, and the old one goes only once the others can be expected to have the new one: they always
    /// have a picture that runs.
    async fn publish_camera(&self) {
        let (room, size, single) = {
            let mut s = self.inner.state.lock();
            let Some(room) = s.room.clone() else {
                s.cam_publishing = false;
                return;
            };
            s.cam_anew = false;
            (room, s.cam_size, s.cam_single)
        };
        let source = NativeVideoSource::new(VideoResolution { width: size.0, height: size.1 }, false);
        let track = LocalVideoTrack::create_video_track("camera", RtcVideoSource::Native(source.clone()));
        let chip = tokio::task::spawn_blocking(chip::available).await.unwrap_or(false);
        let mut options = camera_options(size.0, size.1, size.2, single);
        if chip {
            // decided here and not during the call: another kind of video would be a new one, with a gap for the others
            options.video_codec = VideoCodec::H264;
            options.video_encoder = VideoEncoderBackend::Hardware;
        }
        let result = room.local_participant().publish_track(LocalTrack::Video(track.clone()), options).await;
        let same_room = |s: &State| s.room.as_ref().is_some_and(|r| Arc::ptr_eq(r, &room));
        let (kept, anew) = {
            let mut s = self.inner.state.lock();
            if !same_room(&s) {
                return; // that room is closed, and the next one starts afresh
            }
            let anew = s.cam_source.is_some();
            let kept = result.is_ok() && s.cam_on;
            if kept && anew {
                s.cam_next = Some((source, track.clone()));
            } else {
                s.cam_publishing = false;
                if kept {
                    s.cam_source = Some(source);
                    s.cam_track = Some(track.clone());
                }
            }
            (kept, anew)
        };
        match result {
            Ok(_) if kept && anew => self.change_over(&room, track).await,
            Ok(_) if kept => self.report_participants(),
            Ok(_) => {
                // Turned off while it was being published: nothing may stay behind.
                let _ = room.local_participant().unpublish_track(&track.sid()).await;
            }
            Err(e) if anew => log::warn!("call: the camera could not be sent anew, it goes on as it was: {e}"),
            Err(e) => self.emit(CallEvent::Failed(format!("Your camera could not be sent ({e})."))),
        }
    }

    /// Both cameras run; the old one goes when the new one has arrived.
    async fn change_over(&self, room: &Arc<Room>, track: LocalVideoTrack) {
        let began = Instant::now();
        let mut flows: Option<Instant> = None;
        let old = loop {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if flows.is_none() {
                let stats = tokio::time::timeout(Duration::from_secs(1), track.get_stats()).await;
                let sent = stats.is_ok_and(|r| r.is_ok_and(|all| all.iter().any(|s| matches!(s, RtcStats::OutboundRtp(o) if o.outbound.frames_sent > 0))));
                flows = sent.then(Instant::now);
            }
            let mut s = self.inner.state.lock();
            if !s.room.as_ref().is_some_and(|r| Arc::ptr_eq(r, room)) {
                return;
            }
            let id = track.rtc_track().id();
            if !s.cam_next.as_ref().is_some_and(|(_, t)| t.rtc_track().id() == id) {
                s.cam_publishing = false;
                return; // turned off meanwhile, which stopped both
            }
            if match flows { Some(t) => t.elapsed() >= CAMERA_ARRIVES, None => began.elapsed() >= CAMERA_FLOWS } {
                s.cam_publishing = false;
                let (source, track) = s.cam_next.take().unzip();
                s.cam_source = source;
                break std::mem::replace(&mut s.cam_track, track);
            }
        };
        if let Some(old) = old {
            let _ = room.local_participant().unpublish_track(&old.sid()).await;
        }
    }

    async fn unpublish_camera(&self, room: &Room) {
        let tracks = {
            let mut s = self.inner.state.lock();
            s.cam_source = None;
            [s.cam_track.take(), s.cam_next.take().map(|(_, t)| t)]
        };
        for t in tracks.into_iter().flatten() {
            let _ = room.local_participant().unpublish_track(&t.sid()).await;
        }
    }

    fn stop_camera(&self) {
        let cam = self.inner.state.lock().camera.take();
        if let Some(c) = cam {
            c.stop();
        }
        self.inner.pictures.lock().remove(LOCAL);
    }

    pub async fn set_camera(&self, on: bool) {
        self.inner.background_broke.store(false, Ordering::SeqCst);
        self.switch_camera(on).await;
    }

    async fn switch_camera(&self, on: bool) {
        let (room, generation) = {
            let mut s = self.inner.state.lock();
            s.cam_on = on;
            (s.room.clone(), s.generation)
        };
        if on {
            self.ensure_camera_published();
            self.start_camera(generation).await;
        } else {
            let me = self.clone();
            let _ = tokio::task::spawn_blocking(move || me.stop_camera()).await;
            if let Some(room) = room {
                self.unpublish_camera(&room).await;
            }
            self.inner.state.lock().cam_size = (0, 0, 0);
        }
        self.report_local();
        self.report_participants();
    }

    // ------------------------------------------------------------------ people

    /// Silences one person on this device only.
    pub fn set_muted_for_me(&self, identity: &str, muted: bool) {
        {
            let mut s = self.inner.state.lock();
            if muted { s.muted_for_me.insert(identity.to_string()); } else { s.muted_for_me.remove(identity); }
            if let Some(a) = &s.audio {
                a.set_muted(identity, muted);
            }
        }
        self.report_participants();
    }

    fn report_local(&self) {
        let s = self.inner.state.lock();
        let m = LocalMedia { mic: s.mic_on, cam: s.cam_on, screen: s.screen.is_some() || s.screen_starting };
        drop(s);
        self.emit(CallEvent::Local(m));
    }

    fn report_participants(&self) {
        let (room, speaking, muted, cam_on, mic_on, sharing, held) = {
            let s = self.inner.state.lock();
            (s.room.clone(), s.speaking.clone(), s.muted_for_me.clone(), s.cam_on && s.camera.is_some(), s.mic_on, s.screen_track.is_some(), s.held.keys().cloned().collect::<HashSet<_>>())
        };
        let mut list = Vec::new();
        if let Some(room) = room {
            let local = room.local_participant();
            let id = local.identity().to_string();
            list.push(CallParticipant {
                user_id: user_of(&id),
                name: local.name(),
                has_video: cam_on,
                mic_on,
                speaking: speaking.contains(&id),
                muted_for_me: false,
                is_local: true,
                is_screen: false,
                id: id.clone(),
            });
            // My own share has a tile too, as on the web.
            if sharing {
                list.push(CallParticipant {
                    user_id: user_of(&id),
                    name: local.name(),
                    has_video: true,
                    mic_on: true,
                    speaking: false,
                    muted_for_me: false,
                    is_local: true,
                    is_screen: true,
                    id: format!("{SCREEN}{id}"),
                });
            }
            let mut here = Vec::new();
            let mut sharers = HashSet::new();
            for p in room.remote_participants().into_values() {
                let id = p.identity().to_string();
                let pubs: Vec<_> = p.track_publications().into_values().collect();
                let showing = |x: &&RemoteTrackPublication| x.kind() == TrackKind::Video && !x.is_muted() && x.track().is_some();
                if pubs.iter().any(|x| showing(&x) && x.source() == TrackSource::Screenshare) {
                    sharers.insert(id.clone());
                }
                here.push(CallParticipant {
                    user_id: user_of(&id),
                    name: p.name(),
                    has_video: held.contains(&id) || pubs.iter().any(|x| showing(&x) && x.source() != TrackSource::Screenshare),
                    mic_on: pubs.iter().any(|x| x.kind() == TrackKind::Audio && !x.is_muted()),
                    speaking: speaking.contains(&id),
                    muted_for_me: muted.contains(&id),
                    is_local: false,
                    is_screen: false,
                    id,
                });
            }
            let connected = room.connection_state() == ConnectionState::Connected;
            for p in self.with_who_is_coming_back(here, connected) {
                let share = sharers.contains(&p.id).then(|| CallParticipant {
                    has_video: true,
                    mic_on: true,
                    speaking: false,
                    muted_for_me: false,
                    is_screen: true,
                    id: format!("{SCREEN}{}", p.id),
                    ..p.clone()
                });
                list.push(p);
                // A shared screen is a tile of its own (it used to land on the sharer's camera tile,
                // and the two pictures took turns there).
                list.extend(share);
            }
        }
        self.emit(CallEvent::Participants(list));
    }

    /// Who is in the call now, and who just went (see [`keep_people`]).
    fn with_who_is_coming_back(&self, here: Vec<CallParticipant>, connected: bool) -> Vec<CallParticipant> {
        let mut s = self.inner.state.lock();
        let again = keep_people(&mut s.people, here, connected, Instant::now());
        if let Some(wait) = again.filter(|_| !std::mem::replace(&mut s.people_timer, true)) {
            let me = self.clone();
            self.inner.rt.spawn(async move {
                tokio::time::sleep(wait + Duration::from_millis(20)).await;
                me.inner.state.lock().people_timer = false;
                me.report_participants();
            });
        }
        s.people.iter().map(|(p, _)| p.clone()).collect()
    }

    /// Diagnostics: samples decoded from each remote voice (WebRTC inbound-rtp stats).
    pub async fn debug_inbound_audio(&self) -> String {
        let room = self.inner.state.lock().room.clone();
        let mut out = Vec::new();
        if let Some(room) = room {
            for (id, p) in room.remote_participants() {
                for (_, publication) in p.track_publications() {
                    if let Some(RemoteTrack::Audio(a)) = publication.track() {
                        if let Ok(stats) = a.get_stats().await {
                            for st in stats {
                                if let livekit::webrtc::stats::RtcStats::InboundRtp(i) = st {
                                    out.push(format!("{id}: packets {} samples {} emitted {}", i.received.packets_received, i.inbound.total_samples_received, i.inbound.jitter_buffer_emitted_count));
                                }
                            }
                        }
                    }
                }
            }
        }
        out.join("; ")
    }

    // ------------------------------------------------------------------ leave

    /// Leaves the media room (bounded), closes every device. Safe to call more than once.
    pub async fn leave(&self) {
        {
            let mut s = self.inner.state.lock();
            s.leaving = true;
            s.over = true;
            s.generation += 1;
        }
        let _ = tokio::time::timeout(Duration::from_secs(2), self.drop_room()).await;
        let me = self.clone();
        let _ = tokio::task::spawn_blocking(move || me.stop_devices()).await;
        self.emit(CallEvent::Left { reason: "left".into() });
    }

    async fn drop_room(&self) {
        let (room, readers, task) = {
            let mut s = self.inner.state.lock();
            s.cam_source = None;
            s.cam_track = None;
            s.cam_next = None;
            s.cam_publishing = false;
            s.cam_size = (0, 0, 0);
            s.mic_track = None;
            s.screen = None;
            s.screen_next = None;
            s.screen_track = None;
            s.screen_source = None;
            s.showing.clear();
            s.held.clear();
            s.people.clear();
            (s.room.take(), std::mem::take(&mut s.video_readers), s.events_task.take())
        };
        for (_, h) in readers {
            h.abort();
        }
        if let Some(t) = task {
            t.abort();
        }
        self.inner.pictures.lock().retain(|k, _| k == LOCAL);
        if let Some(a) = self.inner.state.lock().audio.clone() {
            a.remove_all_voices();
        }
        if let Some(room) = room {
            let _ = room.close().await;
        }
    }

    // ------------------------------------------------------------------ screen sharing

    pub fn share_quality(&self) -> ShareQuality {
        self.inner.state.lock().share_quality.unwrap_or(ShareQuality::Everyday)
    }

    /// Takes effect at once, also on what is shared now.
    pub fn set_share_quality(&self, q: ShareQuality) {
        self.inner.state.lock().share_quality = Some(q);
        self.share_in_quality();
    }

    /// Starts the share anew when it goes out in another quality than the one picked: the call only takes the size of
    /// the stream and what gives way on a slow line when a video starts.
    fn share_in_quality(&self) {
        let pick = {
            let mut s = self.inner.state.lock();
            let q = s.share_quality.unwrap_or(ShareQuality::Everyday);
            let s = &mut *s;
            let (Some(share), Some(source)) = (&s.screen, &mut s.screen_source) else { return };
            if source.1 == q || s.screen_anew {
                return;
            }
            if screen::wayland() {
                // the desktop would ask again what to share, so only the pace changes until the next share
                share.set_fps(q.fps());
                source.1 = q;
                return;
            }
            s.screen_anew = true;
            // what was picked last, if it is only about to take over
            s.screen_next.as_ref().unwrap_or(share).pick()
        };
        let me = self.clone();
        self.inner.rt.spawn(async move {
            me.stop_screen().await;
            // stopped by the person meanwhile
            if std::mem::take(&mut me.inner.state.lock().screen_anew) {
                me.share(pick).await;
            }
        });
    }

    /// Starts or stops sharing the screen (the first whole screen; on Wayland the desktop's own
    /// picker asks for a screen or a window). On while sharing: see `share`.
    pub async fn set_screen(&self, on: bool) {
        if on {
            self.share(None).await;
        } else {
            self.inner.state.lock().screen_anew = false;
            self.stop_screen().await;
        }
    }

    /// Shares what was picked from `share_choices`. Already sharing: this takes its place once its
    /// first picture is there. Until then, and when nothing comes of it, the old share goes on.
    pub async fn share(&self, pick: Option<SharePick>) {
        if self.share_instead(pick) {
            return;
        }
        let (room, q) = {
            let mut s = self.inner.state.lock();
            if s.screen.is_some() || s.screen_starting {
                return;
            }
            let Some(room) = s.room.clone() else { return };
            s.screen_starting = true;
            (room, s.share_quality.unwrap_or(ShareQuality::Everyday))
        };
        self.report_local();
        #[cfg(windows)]
        let chip = tokio::task::spawn_blocking(gpushare::available).await.unwrap_or(false);
        #[cfg(not(windows))]
        let chip = false;
        // WebRTC gives the ordinary pictures to the chip itself
        #[cfg(not(windows))]
        let inside = tokio::task::spawn_blocking(chip::available_for_screens).await.unwrap_or(false);
        #[cfg(windows)]
        let inside = false;
        let size = VideoResolution { width: 1920, height: 1080 };
        let source = if chip { encoded_screen(size) } else { NativeVideoSource::new(size, true) };
        let track = LocalVideoTrack::create_video_track("screen", RtcVideoSource::Native(source.clone()));
        #[cfg(windows)]
        let small = if chip { small::preset_compressed() } else { small::preset() };
        #[cfg(not(windows))]
        let small = small::preset();
        let options = TrackPublishOptions {
            source: TrackSource::Screenshare,
            video_codec: if chip || inside { VideoCodec::H264 } else { VideoCodec::VP8 },
            video_encoder: match (chip, inside) {
                (true, _) => VideoEncoderBackend::PreEncoded,
                (_, true) => VideoEncoderBackend::Hardware,
                _ => VideoEncoderBackend::Auto,
            },
            simulcast: true,
            simulcast_layers: Some(vec![small]),
            // a cap at exactly the share's rate would drop pictures that come a little early
            video_encoding: Some(VideoEncoding { max_bitrate: q.bitrate(), max_framerate: q.fps() as f64 * 1.25 }),
            degradation_preference: Some(if chip { DegradationPreference::MaintainFramerateAndResolution } else { DegradationPreference::MaintainResolution }),
            ..Default::default()
        };
        if screen::wayland() {
            self.share_picked(room, source, track, options, q).await;
            return;
        }
        let result = room.local_participant().publish_track(LocalTrack::Video(track.clone()), options).await;
        if let Err(e) = result {
            self.inner.state.lock().screen_starting = false;
            self.report_local();
            self.emit(CallEvent::Failed(format!("Your screen could not be shared ({e}).")));
            return;
        }
        let kept = source.clone();
        {
            // Under the lock, so it can't end before it is stored.
            let mut s = self.inner.state.lock();
            s.screen_starting = false;
            s.screen = Some(screen::ScreenShare::start(source, q, chip, pick, |_| {}, self.own_screen(&room), self.share_ended()));
            s.screen_track = Some(track);
            s.screen_source = Some((kept, q, chip));
        }
        log::info!("screen share: started ({})", q.label());
        self.report_local();
        self.report_participants();
        // another one may have been picked while it started
        self.share_in_quality();
    }

    /// Something else in the place of what is shared now. False when nothing is.
    fn share_instead(&self, pick: Option<SharePick>) -> bool {
        // Under the lock, so the new share can't show or end before it is stored.
        let mut s = self.inner.state.lock();
        let (Some(room), Some((source, q, chip)), true) = (s.room.clone(), s.screen_source.clone(), s.screen.is_some()) else { return false };
        if pick.is_none() && s.screen_next.is_some() {
            return true; // the desktop is already asking
        }
        let me = self.clone();
        let showing = move |id: u64| {
            let mut s = me.inner.state.lock();
            if s.screen_next.as_ref().is_some_and(|n| n.id() == id) {
                // the old one stops as it is dropped
                s.screen = s.screen_next.take();
                log::info!("screen share: now something else");
            }
        };
        s.screen_next = Some(screen::ScreenShare::start(source, q, chip, pick, showing, self.own_screen(&room), self.share_ended()));
        true
    }

    /// For when a share ends by itself or can't start. One that was only waiting to take over, or
    /// was already replaced, doesn't end what is shared now.
    fn share_ended(&self) -> impl FnOnce(u64, screen::End) + Send + 'static {
        let me = self.clone();
        let rt = self.inner.rt.clone();
        move |id, why| {
            rt.spawn(async move {
                let current = {
                    let mut s = me.inner.state.lock();
                    if s.screen_next.as_ref().is_some_and(|n| n.id() == id) {
                        s.screen_next = None;
                    }
                    s.screen.as_ref().is_some_and(|c| c.id() == id)
                };
                if current {
                    me.stop_screen().await;
                }
                match why {
                    screen::End::Closed => {}
                    screen::End::Failed(msg) => me.emit(CallEvent::Failed(msg)),
                    screen::End::Chip(pick) => me.share_without_chip(pick).await,
                }
            });
        }
    }

    /// The same share again, compressed by the processor.
    fn share_without_chip(&self, pick: Option<SharePick>) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
        #[cfg(windows)]
        gpushare::lost();
        let me = self.clone();
        Box::pin(async move { me.share(pick).await })
    }

    /// Keeps the pictures of my own share, so I see it in the call like the others do.
    fn own_screen(&self, room: &Room) -> screen::Preview {
        let key = picture_key(&room.local_participant().identity().to_string(), TrackSource::Screenshare);
        let (me, id) = (self.clone(), key.clone());
        screen::Preview {
            flow: self.inner.share_flow.clone(),
            size: Box::new(move |full| me.size_for(&id, full)),
            show: {
                let me = self.clone();
                Box::new(move |picture, stopped| {
                    let mut pictures = me.inner.pictures.lock();
                    // `stop_screen` sets this before it removes the last picture, so none can come after
                    if !stopped.load(Ordering::SeqCst) {
                        pictures.insert(key.clone(), picture);
                    }
                })
            },
        }
    }

    /// Wayland: the desktop asks what to share, which can take a while or be cancelled, so the
    /// others are only shown a shared screen once there is one.
    async fn share_picked(&self, room: Arc<Room>, source: NativeVideoSource, track: LocalVideoTrack, options: TrackPublishOptions, q: ShareQuality) {
        let (tx, picked) = tokio::sync::oneshot::channel::<()>();
        let kept = source.clone();
        {
            // Under the lock, so `ended` can't clean up before the share is stored.
            let mut s = self.inner.state.lock();
            s.screen_starting = false;
            s.screen = Some(screen::ScreenShare::start(
                source,
                q,
                false,
                None,
                move |_| {
                    let _ = tx.send(());
                },
                self.own_screen(&room),
                self.share_ended(),
            ));
        }
        if picked.await.is_err() {
            return; // cancelled, stopped or failed; the share cleaned up after itself
        }
        let result = room.local_participant().publish_track(LocalTrack::Video(track.clone()), options).await;
        let stopped = {
            let mut s = self.inner.state.lock();
            let current = s.screen.is_some() && s.room.as_ref().is_some_and(|r| Arc::ptr_eq(r, &room));
            if current && result.is_ok() {
                s.screen_track = Some(track.clone());
                s.screen_source = Some((kept, q, false));
            }
            !current
        };
        match result {
            Ok(_) if stopped => {
                let _ = room.local_participant().unpublish_track(&track.sid()).await;
            }
            Ok(_) => log::info!("screen share: started ({})", q.label()),
            Err(_) if stopped => {}
            Err(e) => {
                self.stop_screen().await;
                self.emit(CallEvent::Failed(format!("Your screen could not be shared ({e}).")));
            }
        }
        self.report_local();
        self.report_participants();
    }

    async fn stop_screen(&self) {
        let (share, track, room) = {
            let mut s = self.inner.state.lock();
            s.screen_next = None;
            s.screen_source = None;
            (s.screen.take(), s.screen_track.take(), s.room.clone())
        };
        if let Some(sh) = share {
            sh.stop();
        }
        if let Some(room) = room {
            let key = picture_key(&room.local_participant().identity().to_string(), TrackSource::Screenshare);
            self.inner.pictures.lock().remove(&key);
            self.report_participants();
            if let Some(t) = track {
                let _ = room.local_participant().unpublish_track(&t.sid()).await;
            }
        }
        self.report_local();
    }

    fn stop_devices(&self) {
        {
            let mut s = self.inner.state.lock();
            (s.screen, s.screen_next) = (None, None);
        }
        self.stop_camera();
        let audio = self.inner.state.lock().audio.take();
        if let Some(a) = audio {
            a.stop();
        }
    }
}

impl Default for CallEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// How soon a picture is made anew when the space it is shown in changes and no new one comes.
const RESIZED: Duration = Duration::from_millis(150);

/// Pictures of a shared screen are kept under this prefix plus the sharer's identity.
pub const SCREEN: &str = "screen:";

/// For a screen that comes compressed. LiveKit's own source for that counts as a camera, and a line that got slow for a moment
/// then stays slow: only a screen is looked after by trying what the line takes. The usual source sends black pictures until
/// the first real one, which would go to the wrong encoder; this one goes nowhere, as nobody is listening yet.
fn encoded_screen(size: VideoResolution) -> NativeVideoSource {
    let source = NativeVideoSource::new(size, true);
    source.capture_encoded_frame(&EncodedVideoFrame {
        codec: EncodedVideoCodec::H264,
        payload: &[0, 0, 0, 1, 0x65],
        timestamp_us: 0,
        frame_type: EncodedFrameType::Delta,
        resolution: VideoResolution { width: 16, height: 16 },
        frame_metadata: None,
    });
    source
}

fn send_picture(source: &NativeVideoSource, frame: &VideoFrame<I420Buffer>) {
    source.capture_frame(frame);
}

/// Someone whose line changes leaves the call for a moment and comes straight back: they keep their place for that long.
/// Whether someone means to leave can't be told: an app that only moves to another network says the same.
/// While my own line is gone (`connected` is false) nothing is known, so everyone stays. Returns when to look again.
fn keep_people(seen: &mut Vec<(CallParticipant, Option<Instant>)>, here: Vec<CallParticipant>, connected: bool, now: Instant) -> Option<Duration> {
    let mut again: Option<Duration> = None;
    seen.retain_mut(|(p, gone)| {
        if here.iter().any(|h| h.id == p.id) {
            return false; // comes in below as they are now
        }
        p.speaking = false;
        let since = if connected { *gone.get_or_insert(now) } else { *gone.insert(now) };
        let left = CAMERA_GONE.saturating_sub(now.duration_since(since));
        again = Some(again.map_or(left, |a| a.min(left)));
        !left.is_zero()
    });
    seen.extend(here.into_iter().map(|p| (p, None)));
    seen.sort_by(|a, b| a.0.id.cmp(&b.0.id));
    again.filter(|left| !left.is_zero())
}

/// Whether the last picture of a camera that stopped `gone` ago is still shown.
fn keeps_picture(gone: Duration, coming: bool) -> bool {
    gone < if coming { CAMERA_COMING } else { CAMERA_GONE }
}

fn picture_key(identity: &str, source: TrackSource) -> String {
    if source == TrackSource::Screenshare {
        format!("{SCREEN}{identity}")
    } else {
        identity.to_string()
    }
}

/// Which of the three sizes of a camera (all, half and a quarter of its width) is enough for the space it is shown in.
fn quality_for(full: (u32, u32), shown: Option<((u32, u32), bool)>, hidden: bool) -> VideoQuality {
    let Some((space, fill)) = shown else { return VideoQuality::High };
    match shown_size(full, space, fill) {
        _ if hidden => VideoQuality::Low,
        // a tenth larger than it came can't be seen
        Some((_, h)) if h as f32 <= full.1 as f32 * 0.55 => VideoQuality::Medium,
        _ => VideoQuality::High,
    }
}

/// What was last asked for. More is asked for at once, less only when it has been enough for a while.
struct Asked {
    quality: VideoQuality,
    enough_since: Option<Instant>,
}

impl Asked {
    const WAIT: Duration = Duration::from_secs(3);

    fn new() -> Asked {
        Asked { quality: VideoQuality::High, enough_since: None }
    }

    /// The quality to ask for now, when it is another one.
    fn look(&mut self, wanted: VideoQuality, now: Instant) -> Option<VideoQuality> {
        if wanted >= self.quality {
            self.enough_since = None;
        } else if now.duration_since(*self.enough_since.get_or_insert(now)) < Self::WAIT {
            return None;
        }
        if wanted == self.quality {
            return None;
        }
        (self.quality, self.enough_since) = (wanted, None);
        Some(wanted)
    }
}

/// The size to make a picture in for the space it is shown in; `None` when it stays as it is.
fn shown_size((w, h): (u32, u32), space: (u32, u32), fill: bool) -> Option<(u32, u32)> {
    // past this the rest is left to the window, so that a huge screen doesn't cost more than it shows
    const MOST: f64 = 1920.0 * 1200.0;
    if w == 0 || h == 0 || space.0 == 0 || space.1 == 0 {
        return None;
    }
    let (w, h) = (w as f64, h as f64);
    let (x, y) = (space.0 as f64 / w, space.1 as f64 / h);
    let by = if fill { x.max(y) } else { x.min(y) }.min((MOST / (w * h)).sqrt());
    let size = (((w * by).round() as u32).max(2), ((h * by).round() as u32).max(2));
    (size != (w as u32, h as u32)).then_some(size)
}

/// How the camera is sent. LiveKit's own settings send no more than 30 pictures a second, and only 15
/// or 20 in the small versions a receiver with less room gets. Here every version has the camera's rate.
/// `single`: only the full version, which then adapts to a slow line (see uplink.rs).
fn camera_options(width: u32, height: u32, rate: u32, single: bool) -> TrackPublishOptions {
    // a cap at exactly the camera's rate would drop pictures that come a little early
    let cap = rate as f64 * 1.25;
    // twice the pictures need less than twice the data: they differ less
    let at_full_rate = |e: &VideoEncoding| VideoEncoding {
        max_bitrate: (e.max_bitrate as f64 * (rate as f64 / e.max_framerate).max(1.0).sqrt()) as u64,
        max_framerate: cap,
    };
    let usual = compute_appropriate_encoding(false, width, height, VideoCodec::VP8);
    let full = VideoPreset { width, height, encoding: at_full_rate(&usual) };
    let small = compute_default_simulcast_presets(false, &full).into_iter().map(|p| VideoPreset { encoding: at_full_rate(&p.encoding), ..p }).collect();
    TrackPublishOptions {
        source: TrackSource::Camera,
        video_codec: VideoCodec::VP8,
        simulcast: !single,
        video_encoding: Some(full.encoding),
        simulcast_layers: Some(small),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn striped(w: u32, h: u32) -> I420Buffer {
        pixels::from_rgba(&(0..w * h).flat_map(|i| if i % w / 8 % 2 == 0 { [40, 40, 40, 255] } else { [220, 220, 220, 255] }).collect::<Vec<u8>>(), w, h)
    }

    /// Already the first picture has its background.
    #[tokio::test]
    async fn first_picture_is_blurred() {
        let call = CallEngine::new();
        call.set_background(Background::Blur);
        let plain = screen::picture_in(&mut striped(640, 360), (640, 360));
        call.on_camera_picture(striped(640, 360), 1, 30);
        assert!(call.picture(LOCAL).expect("a picture").rgba[..] != plain.rgba[..]);
        assert!(call.camera_on());
    }

    /// A picture whose room can't be hidden goes nowhere, the camera goes off and the person is told.
    #[tokio::test]
    async fn no_picture_without_its_background() {
        let call = CallEngine::new();
        let mut events = call.subscribe();
        call.set_background(Background::Blur);
        call.on_camera_picture(striped(640, 360), 1, 30);
        // too small for the finder: from here on the background can't be made
        for _ in 0..3 {
            call.on_camera_picture(striped(8, 8), 1, 30);
            assert!(call.picture(LOCAL).map_or(true, |p| p.width == 640));
        }
        let mut told = 0;
        while let Ok(Ok(e)) = tokio::time::timeout(Duration::from_millis(500), events.recv()).await {
            told += matches!(e, CallEvent::Failed(_)) as u32;
        }
        assert_eq!(told, 1);
        assert!(!call.camera_on());
        assert!(call.picture(LOCAL).is_none());
        assert!(!call.camera_comes_back(Background::Colour([0, 0, 0])));
        assert!(call.camera_comes_back(Background::Off));
        assert!(!call.camera_comes_back(Background::Off));
    }

    #[test]
    fn pictures_are_made_in_the_size_they_are_shown_in() {
        // filling a square: the sides are cut off later
        assert_eq!(shown_size((640, 360), (720, 720), true), Some((1280, 720)));
        assert_eq!(shown_size((640, 360), (720, 720), false), Some((720, 405)));
        assert_eq!(shown_size((1280, 720), (180, 112), true), Some((199, 112)));
        assert_eq!(shown_size((640, 360), (640, 360), true), None);
        assert_eq!(shown_size((640, 360), (0, 0), true), None);
        let (w, h) = shown_size((640, 360), (3840, 2160), true).unwrap();
        assert!(w * h <= 1920 * 1201);
    }

    #[test]
    fn a_camera_that_is_sent_anew_keeps_its_picture() {
        let after = Duration::from_millis;
        assert!(keeps_picture(after(1_900), false));
        assert!(!keeps_picture(after(2_000), false), "turned off");
        assert!(keeps_picture(after(4_900), true));
        assert!(!keeps_picture(after(5_000), true));
    }

    #[test]
    fn asks_for_no_more_than_is_shown() {
        use VideoQuality::*;
        let hd = (1280, 720);
        assert_eq!(quality_for(hd, Some(((352, 264), true)), false), Medium);
        assert_eq!(quality_for(hd, Some(((930, 700), true)), false), High);
        assert_eq!(quality_for(hd, Some(((930, 700), true)), true), Low);
        assert_eq!(quality_for(hd, None, false), High);
        assert_eq!(quality_for(hd, Some(((0, 0), true)), false), High);
        assert_eq!(quality_for((720, 1280), Some(((352, 264), false)), false), Medium);

        let (mut a, t) = (Asked::new(), Instant::now());
        let at = |s: u64| t + Duration::from_secs(s);
        assert_eq!(a.look(High, at(0)), None);
        assert_eq!(a.look(Medium, at(1)), None);
        assert_eq!(a.look(High, at(2)), None);
        assert_eq!(a.look(Medium, at(3)), None);
        assert_eq!(a.look(Medium, at(6)), Some(Medium));
        assert_eq!(a.look(Medium, at(20)), None);
        assert_eq!(a.look(High, at(21)), Some(High));
    }

    #[test]
    fn every_version_has_the_cameras_rate() {
        for (rate, most) in [(30, 3_000_000), (60, 4_242_640)] {
            let o = camera_options(1280, 720, rate, false);
            assert_eq!(o.video_encoding.as_ref().unwrap().max_bitrate, most);
            let encodings = livekit::options::compute_video_encodings(1280, 720, &o);
            assert_eq!(encodings.len(), 3);
            assert!(encodings.iter().all(|e| e.max_framerate.unwrap() > rate as f64), "{encodings:?}");
        }
    }

    #[tokio::test]
    async fn a_call_that_was_left_can_not_join_any_more() {
        let e = CallEngine::new();
        e.leave().await;
        // would fail to connect if it tried
        assert_eq!(e.join("ws://127.0.0.1:9", "t", true, true, None).await, Ok(()));
        assert!(e.inner.state.lock().audio.is_none(), "no microphone was opened");
    }

    /// How many pictures a second reach the other side: LK_URL, TOKEN_A (identity "a"), TOKEN_B and RATE in the
    /// environment, a `livekit-server --dev` running.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs a LiveKit server"]
    async fn sent_rate() {
        let env = |k: &str| std::env::var(k).unwrap();
        let rate: u32 = env("RATE").parse().unwrap();
        let (a, b) = (CallEngine::new(), CallEngine::new());
        a.join(&env("LK_URL"), &env("TOKEN_A"), false, false, None).await.unwrap();
        b.join(&env("LK_URL"), &env("TOKEN_B"), false, false, None).await.unwrap();
        a.inner.state.lock().cam_on = true;
        let feeder = a.clone();
        std::thread::spawn(move || {
            let wide: Vec<u8> = (0..1400u32 * 720).flat_map(|i| { let (x, y) = (i % 1400, i / 1400); [(x ^ y) as u8, (x / 3) as u8, (y / 3 + x / 7) as u8, 255] }).collect();
            let start = Instant::now();
            for n in 0..rate * 25 {
                let shift = (n % 100) as usize;
                let rgba: Vec<u8> = (0..720).flat_map(|y| { let at = (y * 1400 + shift) * 4; &wide[at..at + 1280 * 4] }).copied().collect();
                feeder.on_camera_picture(pixels::from_rgba(&rgba, 1280, 720), model::now_us(), rate);
                std::thread::sleep((start + Duration::from_secs_f64((n + 1) as f64 / rate as f64)).saturating_duration_since(Instant::now()));
            }
        });
        tokio::time::sleep(Duration::from_secs(12)).await;
        let (mut last, mut n, mut size) = (0, 0, (0, 0));
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(10) {
            if let Some(p) = b.picture("a") {
                if p.serial != last {
                    (last, n, size) = (p.serial, n + 1, (p.width, p.height));
                }
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        println!("sent {rate}, got {:.1} a second at {size:?}", n as f64 / 10.0);
        a.leave().await;
        b.leave().await;
    }

    #[test]
    fn who_comes_straight_back_keeps_their_place() {
        let person = |id: &str| CallParticipant { user_id: id.into(), name: id.into(), has_video: true, mic_on: true, speaking: true, muted_for_me: false, is_local: false, is_screen: false, id: id.into() };
        let names = |seen: &Vec<(CallParticipant, Option<Instant>)>| seen.iter().map(|(p, _)| p.id.clone()).collect::<String>();
        let (start, mut seen) = (Instant::now(), Vec::new());
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(keep_people(&mut seen, vec![person("b"), person("a")], true, at(0)), None);
        assert_eq!(keep_people(&mut seen, vec![person("b")], true, at(100)), Some(CAMERA_GONE));
        assert_eq!((names(&seen).as_str(), seen[0].0.speaking), ("ab", false));
        // my own line goes, and comes back much later
        keep_people(&mut seen, vec![], false, at(1_000));
        keep_people(&mut seen, vec![], false, at(30_000));
        assert_eq!(names(&seen), "ab");
        keep_people(&mut seen, vec![person("a")], true, at(30_100));
        assert_eq!(names(&seen), "ab");
        assert_eq!(keep_people(&mut seen, vec![person("a")], true, at(32_100)), None);
        assert_eq!(names(&seen), "a");
    }

    /// While a camera is sent anew the other side always has a picture that moves, and it goes once the camera is off:
    /// LK_URL, TOKEN_A (identity "a") and TOKEN_B in the environment, a `livekit-server --dev` running.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs a LiveKit server"]
    async fn a_camera_sent_anew_does_not_blink() {
        let env = |k: &str| std::env::var(k).unwrap();
        let (a, b) = (CallEngine::new(), CallEngine::new());
        a.join(&env("LK_URL"), &env("TOKEN_A"), false, false, None).await.unwrap();
        b.join(&env("LK_URL"), &env("TOKEN_B"), false, false, None).await.unwrap();
        a.inner.state.lock().cam_on = true;
        let feeder = a.clone();
        std::thread::spawn(move || {
            for n in 0..30 * 28u32 {
                let rgba: Vec<u8> = (0..640u32 * 360).flat_map(|i| [(i + n * 7) as u8, (i / 640) as u8, n as u8, 255]).collect();
                feeder.on_camera_picture(pixels::from_rgba(&rgba, 640, 360), model::now_us(), 30);
                std::thread::sleep(Duration::from_millis(33));
            }
        });
        tokio::time::sleep(Duration::from_secs(4)).await;
        let first = b.picture("a").expect("a picture").serial;
        let mut events = b.subscribe();
        for _ in 0..2 {
            a.ensure_camera_published();
            let began = Instant::now();
            let mut newest = (0, Instant::now());
            while began.elapsed() < Duration::from_secs(6) {
                let p = b.picture("a").unwrap_or_else(|| panic!("no picture {:?} after the camera was sent anew", began.elapsed()));
                let light = p.rgba.iter().map(|x| *x as u64).sum::<u64>() / p.rgba.len() as u64;
                if p.serial != newest.0 {
                    newest = (p.serial, Instant::now());
                }
                assert!(newest.1.elapsed() < Duration::from_millis(400), "the picture stood still {:?} after the camera was sent anew", began.elapsed());
                assert!(p.width > 100 && light > 90, "a black picture of {}x{} after {:?}", p.width, p.height, began.elapsed());
                while let Ok(e) = events.try_recv() {
                    if let CallEvent::Participants(list) = e {
                        assert!(list.iter().any(|p| p.id == "a" && p.has_video), "shown as off after {:?}", began.elapsed());
                    }
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }
        assert!(b.picture("a").unwrap().serial > first, "the new camera is shown");
        // Each of the two moves to another network: the last picture stays until the next one.
        for who in [&a, &b] {
            let room = who.inner.state.lock().room.clone().unwrap();
            tokio::spawn(async move { room.simulate_scenario(livekit::SimulateScenario::FullReconnect).await });
            let (began, before) = (Instant::now(), b.picture("a").unwrap().serial);
            while began.elapsed() < Duration::from_secs(5) {
                assert!(b.picture("a").is_some(), "no picture {:?} into the move", began.elapsed());
                while let Ok(e) = events.try_recv() {
                    if let CallEvent::Participants(list) = e {
                        assert!(list.iter().any(|p| p.id == "a" && p.has_video), "gone or shown as off {:?} into the move: {list:?}", began.elapsed());
                    }
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            assert!(b.picture("a").unwrap().serial > before + 30, "the picture runs again");
        }
        a.set_camera(false).await;
        a.inner.state.lock().cam_on = false;
        tokio::time::sleep(Duration::from_millis(3_000)).await;
        assert!(b.picture("a").is_none(), "the camera is off");
        a.leave().await;
        b.leave().await;
    }

    /// One side of a call, to be watched on a slow or changing network: LK_URL, TOKEN and SECS in the environment, a
    /// `livekit-server --dev` running, and the test program started once per side (in a network namespace of its own,
    /// to slow it down or move it). WIDE can name a file with a 1400x720 picture (RGBA) to send.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs a LiveKit server"]
    async fn one_side() {
        struct Print;
        impl log::Log for Print {
            fn enabled(&self, _: &log::Metadata) -> bool {
                true
            }
            fn log(&self, r: &log::Record) {
                if r.target().starts_with("hearth_call") {
                    println!("   # {}", r.args());
                }
            }
            fn flush(&self) {}
        }
        let _ = log::set_logger(&Print);
        log::set_max_level(log::LevelFilter::Info);
        let secs: u64 = std::env::var("SECS").unwrap().parse().unwrap();
        let call = CallEngine::new();
        let mut events = call.subscribe();
        call.join(&std::env::var("LK_URL").unwrap(), &std::env::var("TOKEN").unwrap(), true, false, None).await.unwrap();
        call.inner.state.lock().cam_on = true;
        let feeder = call.clone();
        std::thread::spawn(move || {
            let wide: Vec<u8> = std::env::var("WIDE").ok().and_then(|f| std::fs::read(f).ok()).unwrap_or_else(|| {
                (0..1400u32 * 720).flat_map(|i| { let (x, y) = (i % 1400, i / 1400); [(x ^ y) as u8, (x / 3) as u8, (y / 3 + x / 7) as u8, 255] }).collect()
            });
            let start = Instant::now();
            for n in 0..30 * secs {
                let shift = (60.0 + 59.0 * (n as f64 / 15.0).sin()) as usize;
                let rgba: Vec<u8> = (0..720).flat_map(|y| { let at = (y * 1400 + shift) * 4; &wide[at..at + 1280 * 4] }).copied().collect();
                feeder.on_camera_picture(pixels::from_rgba(&rgba, 1280, 720), model::now_us(), 30);
                std::thread::sleep((start + Duration::from_secs_f64((n + 1) as f64 / 30.0)).saturating_duration_since(Instant::now()));
            }
        });
        let start = Instant::now();
        let (mut last, mut n) = (0, 0);
        for s in 0..secs {
            let mut size = None;
            while start.elapsed() < Duration::from_secs(s + 1) {
                for (k, p) in call.inner.pictures.lock().iter().filter(|(k, _)| *k != LOCAL) {
                    let _ = k;
                    size = Some((p.width, p.height));
                    if p.serial != last {
                        (last, n) = (p.serial, n + 1);
                    }
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            while let Ok(e) = events.try_recv() {
                if matches!(e, CallEvent::Connection(_) | CallEvent::RejoinNeeded(_) | CallEvent::Failed(_)) {
                    println!("   # {e:?}");
                }
            }
            println!("{s:3}s got {n:2} pictures {size:?}");
            n = 0;
        }
        call.leave().await;
    }
}
