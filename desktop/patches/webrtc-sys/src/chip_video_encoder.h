// Hearth: H.264 from the graphics chip, made by the app itself (hearth-call/src/chip.rs). WebRTC treats it like any other
// encoder: each size of the camera gets one, sizes nobody watches stop, and the processor takes over in the same video when
// the chip fails.
#pragma once

#include <cstddef>
#include <cstdint>
#include <memory>

#include "api/environment/environment.h"
#include "api/video_codecs/sdp_video_format.h"
#include "api/video_codecs/video_encoder.h"

extern "C" {

// The same order as `Table` in chip.rs.
struct HearthChip {
  // `out` gets the finished pictures, from any thread; `done` is called once `to` will not be used again. Null: no encoder.
  void* (*open)(int32_t width, int32_t height, uint32_t fps, uint32_t bitrate, void* to,
                void (*out)(void* to, const uint8_t* data, size_t len, int64_t time, bool key), void (*done)(void* to));
  // 0: taken, 1: no room for this picture, 2: broken
  int32_t (*encode)(void* encoder, const uint8_t* y, int32_t stride_y, const uint8_t* u, int32_t stride_u, const uint8_t* v,
                    int32_t stride_v, int64_t time, bool key);
  void (*rate)(void* encoder, uint32_t bitrate);
  void (*close)(void* encoder);
};

// Null: there is none (any more). The table must live as long as the app.
void hearth_set_chip(const HearthChip* chip);
}

namespace livekit_ffi {

bool HasChip();
std::unique_ptr<webrtc::VideoEncoder> CreateChipEncoder();

// `software` takes over, in the same video, as soon as `chip` can't go on.
std::unique_ptr<webrtc::VideoEncoder> WithSoftwareBehind(const webrtc::Environment& env,
                                                         std::unique_ptr<webrtc::VideoEncoder> chip,
                                                         std::unique_ptr<webrtc::VideoEncoder> software);

}  // namespace livekit_ffi
