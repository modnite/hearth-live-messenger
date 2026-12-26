//! A shared screen goes out in two sizes: whoever has a slow line gets the small one from the call server, where the whole
//! one wouldn't get through and they'd see nothing. WebRTC makes both by itself, but not from pictures that come compressed
//! from the graphics chip: LiveKit takes only one of those at a time. The small ones go to WebRTC through here
//! (patches/webrtc-sys/src/passthrough_video_encoder.cpp).

use livekit::options::{VideoEncoding, VideoPreset};
use livekit::webrtc::stats::{OutboundRtpStats, RtcStats};

/// Of a share at its largest, so half of any other.
pub const SIZE: (u32, u32) = (960, 540);
pub const FPS: u32 = 15;
/// rtp_parameters.cpp knows it by this.
const BITRATE: u64 = 450_000;

pub fn preset() -> VideoPreset {
    VideoPreset { width: SIZE.0, height: SIZE.1, encoding: VideoEncoding { max_bitrate: BITRATE, max_framerate: FPS as f64 } }
}

/// The numbers of the whole size of the video that comes from `source`.
pub fn whole<'a>(stats: &'a [RtcStats], source: &str) -> Option<&'a OutboundRtpStats> {
    let of_it = stats.iter().filter_map(|s| match s {
        RtcStats::OutboundRtp(o) if o.outbound.media_source_id == source => Some(o),
        _ => None,
    });
    of_it.max_by_key(|o| o.outbound.rid != "q")
}

#[cfg(any(windows, feature = "test-camera"))]
mod compressed {
    extern "C" {
        fn hearth_small_begin();
        fn hearth_small_wanted(key: *mut bool) -> u32;
        fn hearth_small_picture(data: *const u8, size: usize, key: bool, w: i32, h: i32);
    }

    /// For a share whose pictures come compressed. WebRTC asks for a small one with every large one, and the pace is ours.
    pub fn preset() -> super::VideoPreset {
        let mut p = super::preset();
        p.encoding.max_framerate = 90.0;
        p
    }

    pub fn begin() {
        // SAFETY: takes nothing.
        unsafe { hearth_small_begin() }
    }

    /// The bitrate it may take, and whether the next one has to be readable by itself. None: nobody wants it now.
    pub fn wanted() -> Option<(u32, bool)> {
        let mut key = false;
        // SAFETY: a place for the answer.
        let bitrate = unsafe { hearth_small_wanted(&mut key) };
        (bitrate > 0).then_some((bitrate, key))
    }

    pub fn picture(data: &[u8], key: bool, (w, h): (u32, u32)) {
        // SAFETY: the bytes are copied before it returns.
        unsafe { hearth_small_picture(data.as_ptr(), data.len(), key, w as i32, h as i32) }
    }
}
#[cfg(any(windows, feature = "test-camera"))]
pub use compressed::{begin, picture, preset as preset_compressed, wanted};
