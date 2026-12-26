// Hearth: whether the graphics chip's encoder on Linux (VA-API or Vulkan) can be trusted. The app runs this in a process of its own
// before a call uses the chip, because a driver can take the whole program down or never come back.

#include <chrono>
#include <cstdint>
#include <cstdlib>
#include <map>
#include <memory>
#include <thread>
#include <utility>
#include <vector>

#include "api/environment/environment_factory.h"
#include "api/video/i420_buffer.h"
#include "api/video/video_frame.h"
#include "api/video_codecs/video_decoder.h"
#include "api/video_codecs/video_encoder.h"
#include "modules/video_coding/codecs/h264/include/h264.h"
#include "modules/video_coding/include/video_codec_interface.h"
#include "modules/video_coding/include/video_error_codes.h"
#include "chip_video_encoder.h"

#if defined(USE_VAAPI_VIDEO_CODEC)
#include "vaapi/vaapi_encoder_factory.h"
#endif

namespace {

constexpr int kPictures = 12;
constexpr int kBlock = 40;

int Grey(int x, int y, int n) {
  return (x / kBlock + y / kBlock + n) % 6 * 30 + 40;
}

webrtc::scoped_refptr<webrtc::I420Buffer> Pattern(int w, int h, int n) {
  auto picture = webrtc::I420Buffer::Create(w, h);
  for (int y = 0; y < h; y++) {
    for (int x = 0; x < w; x++) {
      picture->MutableDataY()[y * picture->StrideY() + x] = Grey(x, y, n);
    }
  }
  for (int y = 0; y < (h + 1) / 2; y++) {
    for (int x = 0; x < (w + 1) / 2; x++) {
      picture->MutableDataU()[y * picture->StrideU() + x] = x < w / 4 ? 90 : 170;
      picture->MutableDataV()[y * picture->StrideV() + x] = y < h / 4 ? 90 : 170;
    }
  }
  return picture;
}

bool LooksRight(const webrtc::I420BufferInterface& picture, int w, int h, int n) {
  if (picture.width() != w || picture.height() != h) {
    return false;
  }
  int all = 0, wrong = 0;
  for (int y = kBlock / 2; y < h; y += kBlock) {
    for (int x = kBlock / 2; x < w; x += kBlock) {
      all++;
      const int light = picture.DataY()[y * picture.StrideY() + x];
      const int u = picture.DataU()[y / 2 * picture.StrideU() + x / 2];
      const int v = picture.DataV()[y / 2 * picture.StrideV() + x / 2];
      wrong += std::abs(light - Grey(x, y, n)) > 16 || std::abs(u - (x / 2 < w / 4 ? 90 : 170)) > 24 ||
               std::abs(v - (y / 2 < h / 4 ? 90 : 170)) > 24;
    }
  }
  return wrong * 25 < all;
}

class Kept final : public webrtc::EncodedImageCallback, public webrtc::DecodedImageCallback {
 public:
  Result OnEncodedImage(const webrtc::EncodedImage& image, const webrtc::CodecSpecificInfo*) override {
    made.push_back(image);
    return Result(Result::OK);
  }
  void OnFrameDropped(uint32_t, int, bool) override {}
  int32_t Decoded(webrtc::VideoFrame& frame) override {
    read[frame.rtp_timestamp()] = frame.video_frame_buffer()->ToI420();
    return 0;
  }
  std::vector<webrtc::EncodedImage> made;
  std::map<uint32_t, webrtc::scoped_refptr<webrtc::I420BufferInterface>> read;
};

// 0: fine. Otherwise what went wrong, for the log.
int Try(const webrtc::Environment& env, webrtc::VideoEncoder& encoder, int w, int h) {
  webrtc::VideoCodec codec;
  codec.codecType = webrtc::kVideoCodecH264;
  *codec.H264() = webrtc::VideoEncoder::GetDefaultH264Settings();
  codec.width = w;
  codec.height = h;
  codec.maxFramerate = 30;
  codec.startBitrate = 2500;
  codec.maxBitrate = 2500;
  codec.minBitrate = 30;
  codec.qpMax = 51;
  codec.active = true;
  Kept kept;
  if (encoder.InitEncode(&codec, webrtc::VideoEncoder::Settings(webrtc::VideoEncoder::Capabilities(false), 1, 1200)) != 0) {
    return 11;
  }
  encoder.RegisterEncodeCompleteCallback(&kept);
  webrtc::VideoBitrateAllocation bitrate;
  bitrate.SetBitrate(0, 0, 2500 * 1000);
  encoder.SetRates(webrtc::VideoEncoder::RateControlParameters(bitrate, 30));
  for (int n = 0; n < kPictures; n++) {
    auto frame = webrtc::VideoFrame::Builder()
                     .set_video_frame_buffer(Pattern(w, h, n))
                     .set_rtp_timestamp(n * 3000 + 3000)
                     .set_timestamp_us(n * 33333 + 33333)
                     .build();
    // a second key picture on request, as when someone joins
    std::vector<webrtc::VideoFrameType> types{n == 0 || n == 7 ? webrtc::VideoFrameType::kVideoFrameKey
                                                               : webrtc::VideoFrameType::kVideoFrameDelta};
    if (encoder.Encode(frame, &types) < 0) {
      return 12;
    }
    // the app's own encoder opens on another thread and leaves out what comes meanwhile
    for (int waited = 0; n == 0 && kept.made.empty() && waited < 300; waited++) {
      std::this_thread::sleep_for(std::chrono::milliseconds(10));
      if (encoder.Encode(frame, &types) < 0) {
        return 12;
      }
    }
  }
  if (kept.made.size() != kPictures) {
    return 13;
  }
  auto decoder = webrtc::H264Decoder::Create();
  webrtc::VideoDecoder::Settings settings;
  settings.set_codec_type(webrtc::kVideoCodecH264);
  settings.set_max_render_resolution({w, h});
  if (!decoder || !decoder->Configure(settings)) {
    return 14;
  }
  decoder->RegisterDecodeCompleteCallback(&kept);
  for (const auto& image : kept.made) {
    if (decoder->Decode(image, 0) < 0) {
      return 15;
    }
  }
  // whoever joins at the second key picture must be able to begin there
  Kept late;
  auto second = webrtc::H264Decoder::Create();
  second->Configure(settings);
  second->RegisterDecodeCompleteCallback(&late);
  if (kept.made[7]._frameType != webrtc::VideoFrameType::kVideoFrameKey || second->Decode(kept.made[7], 0) < 0 || late.read.empty()) {
    return 16;
  }
  for (int n = 0; n < kPictures; n++) {
    auto it = kept.read.find(n * 3000 + 3000);
    if (it == kept.read.end() || !LooksRight(*it->second, w, h, n)) {
      return 17;
    }
  }
  encoder.Release();
  return 0;
}

// The same numbers as `Which` in chip.rs.
enum Which { kVaapi = 0, kSoftware = 1, kOffered = 2 };

std::unique_ptr<webrtc::VideoEncoder> Open(const webrtc::Environment& env, int32_t which) {
  switch (which) {
    case kSoftware:
      return webrtc::CreateH264Encoder(env, webrtc::H264EncoderSettings());
    case kOffered:
      return livekit_ffi::HasChip() ? livekit_ffi::CreateChipEncoder() : nullptr;
  }
#if defined(USE_VAAPI_VIDEO_CODEC)
  if (webrtc::VAAPIVideoEncoderFactory::IsSupported()) {
    webrtc::VAAPIVideoEncoderFactory factory;
    return factory.Create(env, factory.GetSupportedFormats().front());
  }
#endif
  return nullptr;
}

}  // namespace

// 0: the chip can be trusted, 10: there is none, otherwise what went wrong.
extern "C" int32_t hearth_check_chip(int32_t which) {
  const webrtc::Environment env = webrtc::CreateEnvironment();
  // a call with a camera and a shared screen has the first four open at once; the last one is no whole number of blocks wide
  const std::vector<std::vector<std::pair<int, int>>> rounds = {{{1280, 720}, {640, 360}, {320, 180}, {1920, 1080}}, {{1366, 768}}};
  for (const auto& sizes : rounds) {
    std::vector<std::unique_ptr<webrtc::VideoEncoder>> encoders;
    for (size_t i = 0; i < sizes.size(); i++) {
      auto encoder = Open(env, which);
      if (!encoder) {
        return 10;
      }
      encoders.push_back(std::move(encoder));
    }
    for (size_t i = 0; i < sizes.size(); i++) {
      if (const int wrong = Try(env, *encoders[i], sizes[i].first, sizes[i].second)) {
        return wrong;
      }
    }
  }
  return 0;
}
