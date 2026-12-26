//! A share whose pictures come compressed, in two sizes, as on Windows with a graphics chip (src/small.rs), but made by
//! OpenH264, so that it runs where there is no such chip. Someone on a slow line should get the small size, others the whole one.
//! HEARTH_TEST_CHIP=<libopenh264.so> cargo run --release -p hearth-call --features test-camera --example two_sizes -- <ws url> <token> <seconds>
use std::time::{Duration, Instant};

use hearth_call::small;
use livekit::options::{DegradationPreference, TrackPublishOptions, VideoCodec, VideoEncoderBackend, VideoEncoding};
use livekit::prelude::*;
use livekit::webrtc::prelude::RtcVideoSource;
use livekit::webrtc::video_frame::{EncodedFrameType, EncodedVideoCodec, EncodedVideoFrame};
use livekit::webrtc::video_source::native::NativeVideoSource;
use livekit::webrtc::video_source::VideoResolution;
use openh264::encoder::{BitRate, Encoder, EncoderConfig, FrameRate, FrameType, IntraFramePeriod};
use openh264::formats::YUVBuffer;
use openh264::OpenH264API;

struct Size {
    w: usize,
    h: usize,
    encoder: Encoder,
}

impl Size {
    fn new(w: usize, h: usize, fps: u32, bitrate: u32) -> Size {
        // SAFETY: the library is of the version the crate is made for.
        let api = unsafe { OpenH264API::from_blob_path_unchecked(std::env::var_os("HEARTH_TEST_CHIP").expect("HEARTH_TEST_CHIP")) }.unwrap();
        let how = EncoderConfig::new().bitrate(BitRate::from_bps(bitrate)).max_frame_rate(FrameRate::from_hz(fps as f32)).intra_frame_period(IntraFramePeriod::from_num_frames(0)).skip_frames(false);
        Size { w, h, encoder: Encoder::with_api_config(api, how).unwrap() }
    }

    /// Stripes that move, with a fine pattern in them.
    fn make(&mut self, n: usize, key: bool) -> (Vec<u8>, bool) {
        let (w, h, scale) = (self.w, self.h, 1920 / self.w);
        let mut all = vec![128u8; w * h * 3 / 2];
        for y in 0..h {
            for x in 0..w {
                let (x0, y0) = (x * scale + n * 6, y * scale + n * 2);
                all[y * w + x] = (((x0 / 40 * 37) ^ (y0 / 24 * 91)) % 200) as u8 + ((x0 ^ y0) % 16) as u8;
            }
        }
        if key {
            self.encoder.force_intra_frame();
        }
        let made = self.encoder.encode(&YUVBuffer::from_vec(all, w, h)).unwrap();
        let key = matches!(made.frame_type(), FrameType::IDR | FrameType::I);
        (made.to_vec(), key)
    }
}

#[tokio::main]
async fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("error")).init();
    let a: Vec<String> = std::env::args().collect();
    let (room, _events) = Room::connect(&a[1], &a[2], RoomOptions::default()).await.expect("connects");
    let whole = VideoResolution { width: 1920, height: 1080 };
    let source = NativeVideoSource::new(whole.clone(), true);
    let track = LocalVideoTrack::create_video_track("screen", RtcVideoSource::Native(source.clone()));
    let options = TrackPublishOptions {
        source: TrackSource::Screenshare,
        video_codec: VideoCodec::H264,
        video_encoder: VideoEncoderBackend::PreEncoded,
        simulcast: std::env::var_os("ONE").is_none(),
        simulcast_layers: Some(vec![small::preset_compressed()]),
        video_encoding: Some(VideoEncoding { max_bitrate: 4_000_000, max_framerate: 40.0 }),
        degradation_preference: Some(DegradationPreference::MaintainFramerateAndResolution),
        ..Default::default()
    };
    small::begin();
    // as encoded_screen in src/lib.rs: the source sends black pictures of its own until it gets one
    source.capture_encoded_frame(&EncodedVideoFrame { codec: EncodedVideoCodec::H264, payload: &[0, 0, 0, 1, 0x65], timestamp_us: 0, frame_type: EncodedFrameType::Delta, resolution: VideoResolution { width: 16, height: 16 }, frame_metadata: None });
    room.local_participant().publish_track(LocalTrack::Video(track), options).await.expect("publishes");
    std::thread::spawn(move || {
        let (mut large, mut little) = (Size::new(1920, 1080, 30, std::env::var("KBIT").map_or(3_500_000, |k| k.parse::<u32>().unwrap() * 1000)), Size::new(960, 540, small::FPS, 400_000));
        let (begun, mut key, mut key_small) = (Instant::now(), true, true);
        let (mut said, mut bytes, mut keys, mut bytes_small, mut keys_small) = (Instant::now(), 0, 0, 0, 0);
        for n in 0.. {
            source.take_rate_control_request();
            key |= source.take_keyframe_request();
            if let Some((_, k)) = small::wanted().filter(|_| n % 2 == 0) {
                key_small |= k;
                let (data, is_key) = little.make(n, std::mem::take(&mut key_small));
                bytes_small += data.len();
                keys_small += is_key as u32;
                small::picture(&data, is_key, small::SIZE);
            }
            let (data, is_key) = large.make(n, std::mem::take(&mut key));
            bytes += data.len();
            keys += is_key as u32;
            let frame_type = if is_key { EncodedFrameType::Key } else { EncodedFrameType::Delta };
            source.capture_encoded_frame(&EncodedVideoFrame { codec: EncodedVideoCodec::H264, payload: &data, timestamp_us: begun.elapsed().as_micros() as i64 + 1, frame_type, resolution: whole.clone(), frame_metadata: None });
            if said.elapsed() > Duration::from_secs(5) {
                println!("made: whole {} kbit/s, {keys} key; small {} kbit/s, {keys_small} key", bytes / 625, bytes_small / 625);
                (said, bytes, keys, bytes_small, keys_small) = (Instant::now(), 0, 0, 0, 0);
            }
            std::thread::sleep((Duration::from_micros(33_333) * (n as u32 + 1)).saturating_sub(begun.elapsed()));
        }
    });
    tokio::time::sleep(Duration::from_secs(a[3].parse().unwrap_or(30))).await;
}
