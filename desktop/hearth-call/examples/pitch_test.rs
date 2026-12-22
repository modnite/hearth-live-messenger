//! End-to-end call sound check against a LiveKit server (e.g. `livekit-server --dev`).
//!
//! Person A is a plain LiveKit client that sends a 440 Hz tone and measures what it hears from
//! B. Person B is Hearth's own [`CallEngine`] using the real speakers and microphone, so record
//! B's speakers (e.g. a PulseAudio null sink's monitor) and check the tone is still 440 Hz.
//!
//! cargo run -p hearth-call --example pitch_test -- <ws url> <token A> <token B> [seconds]
use std::time::Duration;

use futures::StreamExt;
use hearth_call::CallEngine;
use livekit::options::TrackPublishOptions;
use livekit::prelude::*;
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::native::NativeAudioSource;
use livekit::webrtc::audio_source::{AudioSourceOptions, RtcAudioSource};
use livekit::webrtc::audio_stream::native::NativeAudioStream;

fn freq(samples: &[i16], rate: u32) -> f64 {
    let crossings = samples.windows(2).filter(|w| w[0] <= 0 && w[1] > 0).count();
    crossings as f64 * rate as f64 / samples.len() as f64
}

#[tokio::main]
async fn main() {
    env_logger_lite();
    let args: Vec<String> = std::env::args().collect();
    let (url, ta, tb) = (args[1].clone(), args[2].clone(), args[3].clone());
    let secs: u64 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(10);

    // A: tone sender + listener
    // KEY_A / KEY_B: call each side with that secret (an encrypted chat); different ones must not hear each other
    let (key_a, key_b) = (std::env::var("KEY_A").ok(), std::env::var("KEY_B").ok());
    let mut options_a = RoomOptions::default();
    if let Some(k) = &key_a {
        use livekit::e2ee::key_provider::{KeyProvider, KeyProviderOptions};
        use livekit::e2ee::{E2eeOptions, EncryptionType};
        let key_provider = KeyProvider::with_shared_key(KeyProviderOptions::default(), k.as_bytes().to_vec());
        options_a.encryption = Some(E2eeOptions { encryption_type: EncryptionType::Gcm, key_provider });
    }
    let (room_a, mut rx_a) = Room::connect(&url, &ta, options_a).await.expect("A connects");
    let source = NativeAudioSource::new(AudioSourceOptions::default(), 48_000, 1, 100);
    let track = LocalAudioTrack::create_audio_track("tone", RtcAudioSource::Native(source.clone()));
    room_a
        .local_participant()
        .publish_track(LocalTrack::Audio(track), TrackPublishOptions { source: TrackSource::Microphone, ..Default::default() })
        .await
        .expect("A publishes");
    if std::env::var("VIDEO").is_ok() {
        use livekit::webrtc::prelude::{I420Buffer, RtcVideoSource, VideoFrame, VideoResolution, VideoRotation};
        use livekit::webrtc::video_source::native::NativeVideoSource;
        let (vw, vh): (u32, u32) = match std::env::var("RES").as_deref() { Ok("540") => (960, 540), Ok("360") => (640, 360), _ => (1280, 720) };
        let vs = NativeVideoSource::new(VideoResolution { width: vw, height: vh }, false);
        let vt = LocalVideoTrack::create_video_track("camera", RtcVideoSource::Native(vs.clone()));
        {
            let vt = vt.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    if let Ok(stats) = vt.get_stats().await {
                        for st in stats {
                            if let livekit::webrtc::stats::RtcStats::OutboundRtp(o) = st {
                                let o2 = &o.outbound;
                                println!("A sends rid {:?}: {}x{} {:.0} fps, target {:.0} kbps, encode {:.1} ms/frame, limited by {:?}", o2.rid, o2.frame_width, o2.frame_height, o2.frames_per_second, o2.target_bitrate / 1000.0, if o2.frames_encoded > 0 { o2.total_encode_time * 1000.0 / o2.frames_encoded as f64 } else { 0.0 }, o2.quality_limitation_reason);
                            }
                        }
                    }
                }
            });
        }
        room_a
            .local_participant()
            .publish_track(LocalTrack::Video(vt), TrackPublishOptions { source: TrackSource::Camera, simulcast: std::env::var("NOSIM").is_err(), ..Default::default() })
            .await
            .expect("A publishes video");
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_millis(33));
            let mut n = 0u32;
            let real_ts = std::env::var("ZERO_TS").is_err();
            let start = std::time::Instant::now();
            loop {
                tick.tick().await;
                n += 1;
                let mut buf = I420Buffer::new(vw, vh);
                let (y, _, _) = buf.data_mut();
                // camera-like: a still background with a small moving square
                for (i, p) in y.iter_mut().enumerate() {
                    let (x, yy) = (i as u32 % vw, i as u32 / vw);
                    let sq = (n * 6) % vw;
                    *p = if x >= sq && x < sq + vh / 6 && yy > vh / 3 && yy < vh / 2 { 235 } else { (40 + yy * 150 / vh) as u8 };
                }
                vs.capture_frame(&VideoFrame { rotation: VideoRotation::VideoRotation0, timestamp_us: if real_ts { start.elapsed().as_micros() as i64 + 1 } else { 0 }, frame_metadata: None, buffer: buf });
            }
        });
    }
    tokio::spawn(async move {
        let amp: f64 = std::env::var("TONE_AMP").ok().and_then(|v| v.parse().ok()).unwrap_or(12_000.0);
        let mut n: u64 = 0;
        let mut tick = tokio::time::interval(Duration::from_millis(10));
        loop {
            tick.tick().await;
            let data: Vec<i16> = (0..480)
                .map(|i| ((2.0 * std::f64::consts::PI * 440.0 * (n + i) as f64 / 48_000.0).sin() * amp) as i16)
                .collect();
            n += 480;
            let frame = AudioFrame { data: data.into(), sample_rate: 48_000, num_channels: 1, samples_per_channel: 480 };
            let _ = source.capture_frame(&frame).await;
        }
    });
    let heard = std::sync::Arc::new(parking_lot::Mutex::new(Vec::<i16>::new()));
    let h = heard.clone();
    tokio::spawn(async move {
        while let Some(ev) = rx_a.recv().await {
            if let RoomEvent::TrackSubscribed { track: RemoteTrack::Audio(a), .. } = ev {
                let mut stream = NativeAudioStream::new(a.rtc_track(), 48_000, 1);
                while let Some(f) = stream.next().await {
                    h.lock().extend_from_slice(&f.data);
                }
            }
        }
    });

    // B: Hearth's call engine with the real devices
    let engine = CallEngine::new();
    let mut events = engine.subscribe();
    tokio::spawn(async move {
        while let Ok(e) = events.recv().await {
            println!("B event: {e:?}");
        }
    });
    let t0 = std::time::Instant::now();
    engine.join(&url, &tb, true, false, key_b.as_deref()).await.expect("B joins");
    println!("B join() returned after {} ms", t0.elapsed().as_millis());
    {
        let e = engine.clone();
        tokio::spawn(async move {
            loop {
                if e.picture("alice").is_some() {
                    println!("B has A's picture {} ms after starting to join", t0.elapsed().as_millis());
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            // pictures per second received, over 4 s once settled
            for round in 0..6 {
                let mut seen = std::collections::HashSet::new();
                let mut size = (0, 0);
                let t = std::time::Instant::now();
                while t.elapsed() < Duration::from_secs(3) {
                    if let Some(p) = e.picture("alice") {
                        seen.insert(p.serial);
                        size = (p.width, p.height);
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                println!("B received about {:.1} pictures/s from A at {}x{} (seconds {}-{})", seen.len() as f64 / 3.0, size.0, size.1, round * 3, round * 3 + 3);
            }
        });
    }
    println!("B joined; mics {:?} speakers {:?}", engine.microphones(), engine.speakers());
    if std::env::var("SWITCH").is_ok() {
        // mid-call: switch both devices, mute and unmute, then leave and join a second call
        tokio::time::sleep(Duration::from_secs(secs / 3)).await;
        println!("B switches to the 'pulse' devices");
        engine.set_devices(Some("pulse".into()), Some("pulse".into()), None);
        tokio::time::sleep(Duration::from_secs(secs / 3)).await;
        println!("B mutes for 1 s");
        engine.set_mic(false).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        engine.set_mic(true).await;
        tokio::time::sleep(Duration::from_secs(secs / 3)).await;
        println!("B leaves and joins again");
        engine.leave().await;
        let tb2 = args.get(5).cloned().expect("second token for B");
        let engine = CallEngine::new(); // an engine is one call
        engine.join(&url, &tb2, true, false, key_b.as_deref()).await.expect("B rejoins");
    }
    tokio::time::sleep(Duration::from_secs(secs)).await;
    let all = heard.lock().clone();
    if let Ok(path) = std::env::var("HEARD_WAV") {
        let mut wav = Vec::new();
        let len = (all.len() * 2) as u32;
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&[16, 0, 0, 0, 1, 0, 1, 0]);
        wav.extend_from_slice(&48_000u32.to_le_bytes());
        wav.extend_from_slice(&96_000u32.to_le_bytes());
        wav.extend_from_slice(&[2, 0, 16, 0]);
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&len.to_le_bytes());
        all.iter().for_each(|s| wav.extend_from_slice(&s.to_le_bytes()));
        let _ = std::fs::write(path, wav);
    }
    // skip the first 2 s (echo canceller and gain settle)
    let tail = if all.len() > 96_000 { &all[96_000..] } else { &all[..] };
    let peak = tail.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
    engine.leave().await;
    let _ = room_a.close().await;
    println!("A heard B's microphone: {:.1} Hz over {:.1} s, peak {}", freq(tail, 48_000), tail.len() as f64 / 48_000.0, peak);
}

fn env_logger_lite() {
    struct L;
    impl log::Log for L {
        fn enabled(&self, m: &log::Metadata) -> bool {
            m.level() <= log::Level::Info && (m.target().starts_with("hearth") || m.level() <= log::Level::Warn)
        }
        fn log(&self, r: &log::Record) {
            if self.enabled(r.metadata()) {
                println!("[{}] {}", r.level(), r.args());
            }
        }
        fn flush(&self) {}
    }
    static LOGGER: L = L;
    let _ = log::set_logger(&LOGGER);
    log::set_max_level(log::LevelFilter::Info);
}
