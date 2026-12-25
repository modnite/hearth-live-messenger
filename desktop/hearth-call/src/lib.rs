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
#[cfg(windows)]
mod dshow;
#[cfg(windows)]
mod mf;
mod model;
mod person;
mod pixels;
mod route;
#[cfg(target_os = "linux")]
mod pulse;
mod screen;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod win_audio;
#[cfg(target_os = "linux")]
mod v4l2;

#[cfg(target_os = "linux")]
pub use audio::{MicRecording, RATE};
#[cfg(target_os = "linux")]
pub use screen::linux::prepare_session;
pub use screen::{share_choices, wayland as share_picked_by_desktop, ShareChoice, ShareKind, SharePick, ShareQuality, Thumb};

pub use model::{CallEvent, CallParticipant, Connection, Devices, LocalMedia, MediaDevice, Picture};

use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::StreamExt;
use livekit::e2ee::key_provider::{KeyProvider, KeyProviderOptions};
use livekit::e2ee::{E2eeOptions, EncryptionType};
use livekit::options::{compute_appropriate_encoding, compute_default_simulcast_presets, TrackPublishOptions, VideoCodec, VideoEncoding, VideoPreset};
use livekit::prelude::*;
use livekit::webrtc::native::yuv_helper;
use livekit::webrtc::stats::RtcStats;
use livekit::webrtc::prelude::{
    I420Buffer, RtcVideoSource, VideoFormatType, VideoFrame, VideoResolution, VideoRotation,
};
use livekit::webrtc::video_source::native::NativeVideoSource;
use livekit::webrtc::video_stream::native::NativeVideoStream;
use parking_lot::Mutex;
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use audio::CallAudio;
pub use background::Background;
use background::BackgroundFilter;
use camera::Camera;
use livekit::webrtc::audio_source::RtcAudioSource;
use model::user_of;

/// The id this device's own camera picture is kept under.
pub const LOCAL: &str = "local";

/// How long one attempt to reach the call server may take.
const CONNECT_LIMIT: Duration = Duration::from_secs(20);
/// Nothing arriving for this long means the line is dead (the network's own check-ups come every few seconds).
const SILENT_LIMIT: Duration = Duration::from_secs(7);
/// A call that was lost for this long is joined again.
const REJOIN_AFTER: Duration = Duration::from_secs(15);

/// Everything that arrived over the call's connections: packets, and the answers to the network's own check-ups,
/// which keep coming when nobody speaks. `None` when there is nothing to measure yet.
fn received(publisher: &[RtcStats], subscriber: &[RtcStats]) -> Option<u64> {
    let mut any = false;
    let mut total = 0u64;
    for s in publisher.iter().chain(subscriber) {
        if let RtcStats::CandidatePair(p) = s {
            any = true;
            total += p.candidate_pair.bytes_received + p.candidate_pair.responses_received;
        }
    }
    any.then_some(total)
}

/// Tells a live connection from a dead one.
struct Line {
    received: Option<u64>,
    changed: Instant,
    lost_since: Option<Instant>,
}

impl Line {
    fn new(now: Instant) -> Line {
        Line { received: None, changed: now, lost_since: None }
    }

    /// (lost, time to join again)
    fn look(&mut self, received: Option<u64>, connected: bool, now: Instant) -> (bool, bool) {
        if received.is_none() || received != self.received {
            self.received = received;
            self.changed = now;
        }
        if connected && now.duration_since(self.changed) < SILENT_LIMIT {
            self.lost_since = None;
            return (false, false);
        }
        let since = *self.lost_since.get_or_insert(now);
        (true, now.duration_since(since) >= REJOIN_AFTER)
    }
}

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
    /// Width, height and pictures per second.
    cam_size: (u32, u32, u32),
    cam_publishing: bool,
    video_readers: HashMap<String, JoinHandle<()>>,
    events_task: Option<JoinHandle<()>>,
    mic_device: Option<String>,
    speaker_device: Option<String>,
    camera_device: Option<String>,
    screen: Option<screen::ScreenShare>,
    screen_track: Option<LocalVideoTrack>,
    /// Where the shared pictures go. It stays when something else is shared instead, so for the
    /// others the picture just changes.
    screen_source: Option<(NativeVideoSource, ShareQuality)>,
    /// What was picked instead, until its first picture is there.
    screen_next: Option<screen::ScreenShare>,
    screen_starting: bool,
    share_quality: Option<ShareQuality>,
}

struct Inner {
    events: broadcast::Sender<CallEvent>,
    state: Mutex<State>,
    pictures: Mutex<HashMap<String, Picture>>,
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
            s.mic_on = mic;
            s.cam_on = cam;
        }
        self.drop_room().await;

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
                let a = CallAudio::start(self.inner.rt.clone(), s.mic_device.clone(), s.speaker_device.clone(), mic, on_error, on_devices);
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
                    Some(RemoteTrack::Video(v)) => self.start_video_reader(publication.sid().to_string(), picture_key(&p.identity().to_string(), publication.source()), v, generation),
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
    /// repair can stall, so the call also counts as lost when nothing at all arrives any more; still lost
    /// [`REJOIN_AFTER`] later, it asks for a new join.
    async fn watch_connection(&self, room: Arc<Room>, generation: u64) {
        let mut line = Line::new(Instant::now());
        let mut lost = false;
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let received = tokio::time::timeout(Duration::from_secs(2), room.get_stats()).await.ok().and_then(|r| r.ok()).and_then(|s| received(&s.publisher_stats, &s.subscriber_stats));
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
            let (now_lost, rejoin) = line.look(received, state == ConnectionState::Connected, Instant::now());
            if now_lost != lost {
                lost = now_lost;
                log::info!("call: connection {} ({state:?})", if lost { "lost" } else { "back" });
                self.emit(CallEvent::Connection(if lost { Connection::Reconnecting } else { Connection::Reconnected }));
            }
            if rejoin {
                self.emit(CallEvent::RejoinNeeded("nothing arrived for too long".into()));
                return;
            }
        }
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
                        RemoteTrack::Video(v) => self.start_video_reader(publication.sid().to_string(), picture_key(&identity, publication.source()), v, generation),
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
                        // the last frame must not stay behind (a stopped screen share left a frozen picture)
                        let key = picture_key(&participant.identity().to_string(), publication.source());
                        self.inner.pictures.lock().remove(&key);
                    }
                    if let Some(a) = audio {
                        a.remove_voice(&sid);
                    }
                    let _ = participant;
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

    fn start_video_reader(&self, sid: String, identity: String, track: RemoteVideoTrack, generation: u64) {
        let me = self.clone();
        let id = identity.clone();
        let handle = self.inner.rt.spawn(async move {
            let mut stream = NativeVideoStream::new(track.rtc_track());
            let subscribed = std::time::Instant::now();
            let mut first = true;
            while let Some(frame) = stream.next().await {
                if first {
                    first = false;
                    log::info!("call: first picture from {id} {} ms after subscribing", subscribed.elapsed().as_millis());
                }
                if me.inner.state.lock().generation != generation {
                    break;
                }
                let (w, h) = (frame.buffer.width(), frame.buffer.height());
                if w == 0 || h == 0 {
                    continue;
                }
                let mut rgba = vec![0u8; (w * h * 4) as usize];
                // libyuv's "ABGR" is R,G,B,A in memory: exactly RGBA bytes.
                frame.buffer.to_argb(VideoFormatType::ABGR, &mut rgba, w * 4, w as i32, h as i32);
                me.inner.pictures.lock().insert(id.clone(), Picture::new(w, h, rgba));
            }
        });
        if let Some(old) = self.inner.state.lock().video_readers.insert(sid, handle) {
            old.abort();
        }
        let _ = identity;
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
        let sink: camera::PictureSink = Arc::new(move |p: Picture, rate: u32| me.on_camera_picture(p, rate));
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
    fn change_background(&self, picture: &mut Picture, rate: u32) -> bool {
        let what = *self.inner.background.lock();
        let mut filter = self.inner.filter.lock();
        if what == Background::Off {
            *filter = None;
            return true;
        }
        let (w, h) = (picture.width as usize, picture.height as usize);
        let rgba = Arc::make_mut(&mut picture.rgba).as_mut_slice();
        let changed = catch_unwind(AssertUnwindSafe(|| filter.get_or_insert_with(BackgroundFilter::new).keeping_up(rate).apply(rgba, w, h, what))).unwrap_or(false);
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

    fn on_camera_picture(&self, mut picture: Picture, rate: u32) {
        if !self.change_background(&mut picture, rate) {
            self.background_failed();
            return;
        }
        let (source, publish) = {
            let mut s = self.inner.state.lock();
            if !s.cam_on {
                return;
            }
            let size = (picture.width, picture.height, rate);
            let room_up = s.room.is_some();
            if s.cam_size != size {
                s.cam_size = size;
                s.cam_source = None;
            }
            let publish = room_up && s.cam_source.is_none() && !s.cam_publishing;
            if publish {
                s.cam_publishing = true;
            }
            (s.cam_source.clone(), publish)
        };
        if let Some(source) = source {
            let (w, h) = (picture.width, picture.height);
            let mut buffer = I420Buffer::new(w, h);
            let (sy, su, sv) = buffer.strides();
            let (y, u, v) = buffer.data_mut();
            yuv_helper::abgr_to_i420(&picture.rgba, w * 4, y, sy, u, su, v, sv, w as i32, h as i32);
            // A real capture time: with 0 on every frame WebRTC saw no time pass between
            // pictures, which upset its frame-rate and bitrate control (slow, choppy video).
            let frame = VideoFrame { rotation: VideoRotation::VideoRotation0, timestamp_us: picture.captured_us, frame_metadata: None, buffer };
            source.capture_frame(&frame);
        }
        self.inner.pictures.lock().insert(LOCAL.to_string(), picture);
        if publish {
            let me = self.clone();
            self.inner.rt.spawn(async move { me.publish_camera().await });
        }
    }

    fn ensure_camera_published(&self) {
        let mut s = self.inner.state.lock();
        // The next picture publishes it.
        s.cam_source = None;
        s.cam_size = (0, 0, 0);
        s.cam_publishing = false;
    }

    async fn publish_camera(&self) {
        let (room, size) = {
            let s = self.inner.state.lock();
            (s.room.clone(), s.cam_size)
        };
        let Some(room) = room else {
            self.inner.state.lock().cam_publishing = false;
            return;
        };
        self.unpublish_camera(&room).await;
        let source = NativeVideoSource::new(VideoResolution { width: size.0, height: size.1 }, false);
        let track = LocalVideoTrack::create_video_track("camera", RtcVideoSource::Native(source.clone()));
        let options = camera_options(size.0, size.1, size.2);
        let result = room.local_participant().publish_track(LocalTrack::Video(track.clone()), options).await;
        let kept = {
            let mut s = self.inner.state.lock();
            s.cam_publishing = false;
            let kept = result.is_ok() && s.cam_on;
            if kept {
                s.cam_source = Some(source);
                s.cam_track = Some(track.clone());
            }
            kept
        };
        match result {
            Ok(_) if kept => self.report_participants(),
            Ok(_) => {
                // Turned off while it was being published: nothing may stay behind.
                let _ = room.local_participant().unpublish_track(&track.sid()).await;
            }
            Err(e) => self.emit(CallEvent::Failed(format!("Your camera could not be sent ({e})."))),
        }
    }

    async fn unpublish_camera(&self, room: &Room) {
        let track = {
            let mut s = self.inner.state.lock();
            s.cam_source = None;
            s.cam_track.take()
        };
        if let Some(t) = track {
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
        let (room, speaking, muted, cam_on, mic_on, sharing) = {
            let s = self.inner.state.lock();
            (s.room.clone(), s.speaking.clone(), s.muted_for_me.clone(), s.cam_on && s.camera.is_some(), s.mic_on, s.screen_track.is_some())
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
            let mut remotes: Vec<_> = room.remote_participants().into_values().collect();
            remotes.sort_by_key(|p| p.identity().to_string());
            for p in remotes {
                let id = p.identity().to_string();
                let pubs: Vec<_> = p.track_publications().into_values().collect();
                let showing = |x: &&RemoteTrackPublication| x.kind() == TrackKind::Video && !x.is_muted() && x.track().is_some();
                let sharing = pubs.iter().any(|x| showing(&x) && x.source() == TrackSource::Screenshare);
                list.push(CallParticipant {
                    user_id: user_of(&id),
                    name: p.name(),
                    has_video: pubs.iter().any(|x| showing(&x) && x.source() != TrackSource::Screenshare),
                    mic_on: pubs.iter().any(|x| x.kind() == TrackKind::Audio && !x.is_muted()),
                    speaking: speaking.contains(&id),
                    muted_for_me: muted.contains(&id),
                    is_local: false,
                    is_screen: false,
                    id: id.clone(),
                });
                // A shared screen is a tile of its own (it used to land on the sharer's camera tile,
                // and the two pictures took turns there).
                if sharing {
                    list.push(CallParticipant {
                        user_id: user_of(&id),
                        name: p.name(),
                        has_video: true,
                        mic_on: true,
                        speaking: false,
                        muted_for_me: false,
                        is_local: false,
                        is_screen: true,
                        id: format!("{SCREEN}{id}"),
                    });
                }
            }
        }
        self.emit(CallEvent::Participants(list));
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
            s.cam_publishing = false;
            s.cam_size = (0, 0, 0);
            s.mic_track = None;
            s.screen = None;
            s.screen_next = None;
            s.screen_track = None;
            s.screen_source = None;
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

    /// Takes effect the next time sharing starts (as on Android).
    pub fn set_share_quality(&self, q: ShareQuality) {
        self.inner.state.lock().share_quality = Some(q);
    }

    /// Starts or stops sharing the screen (the first whole screen; on Wayland the desktop's own
    /// picker asks for a screen or a window). On while sharing: see `share`.
    pub async fn set_screen(&self, on: bool) {
        if on {
            self.share(None).await;
        } else {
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
        let source = NativeVideoSource::new(VideoResolution { width: 1920, height: 1080 }, true);
        let track = LocalVideoTrack::create_video_track("screen", RtcVideoSource::Native(source.clone()));
        let options = TrackPublishOptions {
            source: TrackSource::Screenshare,
            video_codec: VideoCodec::VP8,
            simulcast: false,
            video_encoding: Some(livekit::options::VideoEncoding { max_bitrate: q.bitrate(), max_framerate: q.fps() as f64 }),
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
            s.screen = Some(screen::ScreenShare::start(source, q, pick, |_| {}, self.own_screen(&room), self.share_ended()));
            s.screen_track = Some(track);
            s.screen_source = Some((kept, q));
        }
        log::info!("screen share: started ({})", q.label());
        self.report_local();
        self.report_participants();
    }

    /// Something else in the place of what is shared now. False when nothing is.
    fn share_instead(&self, pick: Option<SharePick>) -> bool {
        // Under the lock, so the new share can't show or end before it is stored.
        let mut s = self.inner.state.lock();
        let (Some(room), Some((source, q)), true) = (s.room.clone(), s.screen_source.clone(), s.screen.is_some()) else { return false };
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
        s.screen_next = Some(screen::ScreenShare::start(source, q, pick, showing, self.own_screen(&room), self.share_ended()));
        true
    }

    /// For when a share ends by itself or can't start. One that was only waiting to take over, or
    /// was already replaced, doesn't end what is shared now.
    fn share_ended(&self) -> impl FnOnce(u64, Option<String>) + Send + 'static {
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
                if let Some(msg) = why {
                    me.emit(CallEvent::Failed(msg));
                }
            });
        }
    }

    /// Keeps the pictures of my own share, so I see it in the call like the others do.
    fn own_screen(&self, room: &Room) -> impl FnMut(Picture, &AtomicBool) + Send + 'static {
        let key = picture_key(&room.local_participant().identity().to_string(), TrackSource::Screenshare);
        let me = self.clone();
        move |picture, stopped| {
            let mut pictures = me.inner.pictures.lock();
            // `stop_screen` sets this before it removes the last picture, so none can come after
            if !stopped.load(Ordering::SeqCst) {
                pictures.insert(key.clone(), picture);
            }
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
                s.screen_source = Some((kept, q));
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

/// Pictures of a shared screen are kept under this prefix plus the sharer's identity.
pub const SCREEN: &str = "screen:";

fn picture_key(identity: &str, source: TrackSource) -> String {
    if source == TrackSource::Screenshare {
        format!("{SCREEN}{identity}")
    } else {
        identity.to_string()
    }
}

/// How the camera is sent. LiveKit's own settings send no more than 30 pictures a second, and only 15
/// or 20 in the small versions a receiver with less room gets. Here every version has the camera's rate.
fn camera_options(width: u32, height: u32, rate: u32) -> TrackPublishOptions {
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
        simulcast: true,
        video_encoding: Some(full.encoding),
        simulcast_layers: Some(small),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn striped(w: u32, h: u32) -> Picture {
        Picture::new(w, h, (0..w * h).flat_map(|i| if i % w / 8 % 2 == 0 { [40, 40, 40, 255] } else { [220, 220, 220, 255] }).collect::<Vec<u8>>().into())
    }

    /// Already the first picture has its background.
    #[tokio::test]
    async fn first_picture_is_blurred() {
        let call = CallEngine::new();
        call.set_background(Background::Blur);
        let plain = striped(640, 360);
        call.on_camera_picture(plain.clone(), 30);
        assert!(call.picture(LOCAL).expect("a picture").rgba[..] != plain.rgba[..]);
        assert!(call.camera_on());
    }

    /// A picture whose room can't be hidden goes nowhere, the camera goes off and the person is told.
    #[tokio::test]
    async fn no_picture_without_its_background() {
        let call = CallEngine::new();
        let mut events = call.subscribe();
        call.set_background(Background::Blur);
        call.on_camera_picture(striped(640, 360), 30);
        // too small for the finder: from here on the background can't be made
        for _ in 0..3 {
            call.on_camera_picture(striped(8, 8), 30);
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
    fn every_version_has_the_cameras_rate() {
        for (rate, most) in [(30, 3_000_000), (60, 4_242_640)] {
            let o = camera_options(1280, 720, rate);
            assert_eq!(o.video_encoding.as_ref().unwrap().max_bitrate, most);
            let encodings = livekit::options::compute_video_encodings(1280, 720, &o);
            assert_eq!(encodings.len(), 3);
            assert!(encodings.iter().all(|e| e.max_framerate.unwrap() > rate as f64), "{encodings:?}");
        }
    }

    #[test]
    fn a_quiet_call_is_not_a_lost_one() {
        let t = Instant::now();
        let at = |s: u64| t + Duration::from_secs(s);
        let mut l = Line::new(t);
        // the network's check-ups arrive every 3 s, nobody speaks
        for s in 1..60 {
            assert_eq!(l.look(Some(s / 3), true, at(s)), (false, false), "second {s}");
        }
    }

    #[test]
    fn a_dead_line_is_noticed_and_joined_again() {
        let t = Instant::now();
        let at = |s: u64| t + Duration::from_secs(s);
        let mut l = Line::new(t);
        assert_eq!(l.look(Some(100), true, at(1)), (false, false));
        assert_eq!(l.look(Some(100), true, at(7)), (false, false));
        assert_eq!(l.look(Some(100), true, at(8)), (true, false));
        assert_eq!(l.look(Some(100), true, at(22)), (true, false));
        assert_eq!(l.look(Some(100), true, at(23)), (true, true));
        // back before that: nothing to do
        let mut l = Line::new(t);
        l.look(Some(100), true, at(1));
        assert!(l.look(Some(100), true, at(9)).0);
        assert_eq!(l.look(Some(101), true, at(10)), (false, false));
    }

    #[test]
    fn a_repair_that_never_ends_is_given_up() {
        let t = Instant::now();
        let mut l = Line::new(t);
        assert_eq!(l.look(None, false, t), (true, false));
        assert_eq!(l.look(None, false, t + Duration::from_secs(15)), (true, true));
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
                feeder.on_camera_picture(Picture::new(1280, 720, rgba), rate);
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
}
