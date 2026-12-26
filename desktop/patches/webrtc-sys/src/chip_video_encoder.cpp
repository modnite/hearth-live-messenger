#include "chip_video_encoder.h"

#include <atomic>
#include <algorithm>
#include <deque>
#include <utility>

#include "api/video/encoded_image.h"
#include "api/video/video_frame.h"
#include "api/video_codecs/video_encoder_software_fallback_wrapper.h"
#include "common_video/h264/h264_bitstream_parser.h"
#include "modules/video_coding/include/video_codec_interface.h"
#include "modules/video_coding/include/video_error_codes.h"
#include "rtc_base/logging.h"
#include "rtc_base/synchronization/mutex.h"

namespace {
std::atomic<const HearthChip*> g_chip{nullptr};
}

extern "C" void hearth_set_chip(const HearthChip* chip) {
  g_chip.store(chip);
}

namespace livekit_ffi {
namespace {

// Where finished pictures go. The chip's thread may outlive the encoder, so both hold it.
class Outlet {
 public:
  void Expect(int64_t time, uint32_t rtp_time, int width, int height) {
    webrtc::MutexLock lock(&waiting_lock_);
    waiting_.push_back({time, rtp_time, width, height});
    if (waiting_.size() > 60) {
      waiting_.pop_front();
    }
  }

  // Pictures still inside the chip belong to the video as it was before.
  void Forget() {
    webrtc::MutexLock lock(&waiting_lock_);
    waiting_.clear();
  }

  // After this returns nothing more goes to the callback before.
  void To(webrtc::EncodedImageCallback* callback) {
    webrtc::MutexLock lock(&callback_lock_);
    callback_ = callback;
  }

  void Came(const uint8_t* data, size_t len, int64_t time, bool key) {
    Waiting it;
    {
      webrtc::MutexLock lock(&waiting_lock_);
      // in order, and some drivers round the time
      while (!waiting_.empty() && waiting_.front().time < time - 4000) {
        waiting_.pop_front();
      }
      if (waiting_.empty() || waiting_.front().time > time + 4000) {
        return;
      }
      it = waiting_.front();
      waiting_.pop_front();
    }
    webrtc::EncodedImage image;
    image.SetEncodedData(webrtc::EncodedImageBuffer::Create(data, len));
    image._encodedWidth = it.width;
    image._encodedHeight = it.height;
    image.SetRtpTimestamp(it.rtp_time);
    image._frameType = key ? webrtc::VideoFrameType::kVideoFrameKey : webrtc::VideoFrameType::kVideoFrameDelta;
    webrtc::CodecSpecificInfo info;
    info.codecType = webrtc::kVideoCodecH264;
    info.end_of_picture = true;
    info.codecSpecific.H264.packetization_mode = webrtc::H264PacketizationMode::NonInterleaved;
    info.codecSpecific.H264.temporal_idx = webrtc::kNoTemporalIdx;
    info.codecSpecific.H264.base_layer_sync = false;
    info.codecSpecific.H264.idr_frame = key;
    webrtc::MutexLock lock(&callback_lock_);
    parser_.ParseBitstream(image);
    image.qp_ = parser_.GetLastSliceQp().value_or(-1);
    if (callback_) {
      callback_->OnEncodedImage(image, &info);
    }
  }

 private:
  struct Waiting {
    int64_t time = 0;
    uint32_t rtp_time = 0;
    int width = 0;
    int height = 0;
  };
  webrtc::Mutex waiting_lock_;
  std::deque<Waiting> waiting_;
  webrtc::Mutex callback_lock_;
  webrtc::EncodedImageCallback* callback_ = nullptr;
  webrtc::H264BitstreamParser parser_;
};

using Held = std::shared_ptr<Outlet>;

void Out(void* to, const uint8_t* data, size_t len, int64_t time, bool key) {
  (*static_cast<Held*>(to))->Came(data, len, time, key);
}

void Done(void* to) {
  delete static_cast<Held*>(to);
}

class ChipVideoEncoder final : public webrtc::VideoEncoder {
 public:
  ~ChipVideoEncoder() override {
    outlet_->To(nullptr);
    Close();
  }

  int InitEncode(const webrtc::VideoCodec* codec, const Settings&) override {
    if (!codec || codec->codecType != webrtc::kVideoCodecH264 || codec->width < 2 || codec->height < 2) {
      return WEBRTC_VIDEO_CODEC_ERR_PARAMETER;
    }
    const HearthChip* chip = g_chip.load();
    // once it failed here the processor keeps this size: trying again would make a gap each time
    if (failed_ || !chip || (codec->width | codec->height) & 1) {
      return WEBRTC_VIDEO_CODEC_FALLBACK_SOFTWARE;
    }
    outlet_->Forget();
    want_key_ = true;
    paused_ = false;
    const uint32_t most = codec->maxBitrate ? codec->maxBitrate : codec->startBitrate;
    // WebRTC starts its encoders anew whenever a size is switched on or off; the chip takes long to open, so it stays
    if (encoder_ && width_ == codec->width && height_ == codec->height && most_ == most) {
      return WEBRTC_VIDEO_CODEC_OK;
    }
    Close();
    width_ = codec->width;
    height_ = codec->height;
    most_ = most;
    Held* to = new Held(outlet_);
    chip_ = chip;
    encoder_ = chip->open(width_, height_, codec->maxFramerate, most * 1000, to, &Out, &Done);
    if (!encoder_) {
      failed_ = true;
      return WEBRTC_VIDEO_CODEC_FALLBACK_SOFTWARE;
    }
    return WEBRTC_VIDEO_CODEC_OK;
  }

  int32_t RegisterEncodeCompleteCallback(webrtc::EncodedImageCallback* callback) override {
    outlet_->To(callback);
    return WEBRTC_VIDEO_CODEC_OK;
  }

  int32_t Release() override {
    outlet_->Forget();
    return WEBRTC_VIDEO_CODEC_OK;
  }

  int32_t Encode(const webrtc::VideoFrame& frame, const std::vector<webrtc::VideoFrameType>* types) override {
    if (failed_ || !encoder_) {
      return WEBRTC_VIDEO_CODEC_FALLBACK_SOFTWARE;
    }
    if (types && !types->empty()) {
      if ((*types)[0] == webrtc::VideoFrameType::kEmptyFrame) {
        return WEBRTC_VIDEO_CODEC_OK;
      }
      want_key_ |= (*types)[0] == webrtc::VideoFrameType::kVideoFrameKey;
    }
    if (paused_) {
      return WEBRTC_VIDEO_CODEC_OK;
    }
    auto picture = frame.video_frame_buffer()->ToI420();
    if (!picture || picture->width() != width_ || picture->height() != height_) {
      return WEBRTC_VIDEO_CODEC_ENCODER_FAILURE;
    }
    // its own clock, always forwards
    const int64_t time = std::max(frame.timestamp_us(), last_time_ + 1000);
    outlet_->Expect(time, frame.rtp_timestamp(), width_, height_);
    const int32_t result = chip_->encode(encoder_, picture->DataY(), picture->StrideY(), picture->DataU(), picture->StrideU(),
                                         picture->DataV(), picture->StrideV(), time, want_key_);
    if (result == 2) {
      RTC_LOG(LS_WARNING) << "the graphics chip gave up at " << width_ << "x" << height_ << ", the processor goes on";
      failed_ = true;
      outlet_->Forget();
      Close();
      return WEBRTC_VIDEO_CODEC_FALLBACK_SOFTWARE;
    }
    if (result == 0) {
      want_key_ = false;
      last_time_ = time;
    }
    return WEBRTC_VIDEO_CODEC_OK;
  }

  void SetRates(const RateControlParameters& parameters) override {
    const uint32_t bitrate = parameters.bitrate.get_sum_bps();
    if (bitrate > 0 && paused_) {
      want_key_ = true;
    }
    paused_ = bitrate == 0;
    if (encoder_ && !paused_) {
      chip_->rate(encoder_, bitrate);
    }
  }

  EncoderInfo GetEncoderInfo() const override {
    EncoderInfo info;
    info.implementation_name = "Hearth graphics chip";
    info.is_hardware_accelerated = true;
    info.supports_native_handle = false;
    info.supports_simulcast = false;
    info.requested_resolution_alignment = 2;
    info.scaling_settings = ScalingSettings(24, 37);
    info.preferred_pixel_formats = {webrtc::VideoFrameBuffer::Type::kI420};
    return info;
  }

 private:
  void Close() {
    if (encoder_) {
      chip_->close(encoder_);
      encoder_ = nullptr;
    }
  }

  Held outlet_ = std::make_shared<Outlet>();
  const HearthChip* chip_ = nullptr;
  void* encoder_ = nullptr;
  int width_ = 0;
  int height_ = 0;
  uint32_t most_ = 0;
  int64_t last_time_ = 0;
  bool want_key_ = true;
  bool paused_ = false;
  bool failed_ = false;
};

// LiveKit's encoders report a failure as an error, on which WebRTC would only try the next picture.
class FailuresHandOver final : public webrtc::VideoEncoder {
 public:
  explicit FailuresHandOver(std::unique_ptr<webrtc::VideoEncoder> encoder) : encoder_(std::move(encoder)) {}

  int InitEncode(const webrtc::VideoCodec* codec, const Settings& settings) override {
    return failed_ ? WEBRTC_VIDEO_CODEC_FALLBACK_SOFTWARE : HandOver(encoder_->InitEncode(codec, settings));
  }
  int32_t RegisterEncodeCompleteCallback(webrtc::EncodedImageCallback* callback) override {
    return encoder_->RegisterEncodeCompleteCallback(callback);
  }
  int32_t Release() override { return encoder_->Release(); }
  int32_t Encode(const webrtc::VideoFrame& frame, const std::vector<webrtc::VideoFrameType>* types) override {
    return HandOver(encoder_->Encode(frame, types));
  }
  void SetRates(const RateControlParameters& parameters) override { encoder_->SetRates(parameters); }
  void OnPacketLossRateUpdate(float loss) override { encoder_->OnPacketLossRateUpdate(loss); }
  void OnRttUpdate(int64_t rtt_ms) override { encoder_->OnRttUpdate(rtt_ms); }
  EncoderInfo GetEncoderInfo() const override { return encoder_->GetEncoderInfo(); }

 private:
  int32_t HandOver(int32_t result) {
    if (result >= 0) {
      return result;
    }
    failed_ = true;
    return WEBRTC_VIDEO_CODEC_FALLBACK_SOFTWARE;
  }
  std::unique_ptr<webrtc::VideoEncoder> encoder_;
  bool failed_ = false;
};

// The processor's encoder behind a chip. By itself it describes which pictures need which, and the chip doesn't: when that
// changes within a video, the others can read nothing but its key pictures any more. So it keeps that to itself.
class PlainPictures final : public webrtc::VideoEncoder, private webrtc::EncodedImageCallback {
 public:
  explicit PlainPictures(std::unique_ptr<webrtc::VideoEncoder> encoder) : encoder_(std::move(encoder)) {}
  ~PlainPictures() override { encoder_->Release(); }

  void SetFecControllerOverride(webrtc::FecControllerOverride* fec) override { encoder_->SetFecControllerOverride(fec); }
  int InitEncode(const webrtc::VideoCodec* codec, const Settings& settings) override {
    want_key_ = true;
    return encoder_->InitEncode(codec, settings);
  }
  int32_t RegisterEncodeCompleteCallback(webrtc::EncodedImageCallback* callback) override {
    callback_ = callback;
    return encoder_->RegisterEncodeCompleteCallback(callback ? this : nullptr);
  }
  int32_t Release() override { return encoder_->Release(); }
  int32_t Encode(const webrtc::VideoFrame& frame, const std::vector<webrtc::VideoFrameType>* types) override {
    // the first one here continues nothing
    const std::vector<webrtc::VideoFrameType> key(types ? types->size() : 1, webrtc::VideoFrameType::kVideoFrameKey);
    return encoder_->Encode(frame, want_key_ ? &key : types);
  }
  void SetRates(const RateControlParameters& parameters) override { encoder_->SetRates(parameters); }
  void OnPacketLossRateUpdate(float loss) override { encoder_->OnPacketLossRateUpdate(loss); }
  void OnRttUpdate(int64_t rtt_ms) override { encoder_->OnRttUpdate(rtt_ms); }
  void OnLossNotification(const LossNotification& loss) override { encoder_->OnLossNotification(loss); }
  EncoderInfo GetEncoderInfo() const override { return encoder_->GetEncoderInfo(); }

 private:
  Result OnEncodedImage(const webrtc::EncodedImage& image, const webrtc::CodecSpecificInfo* info) override {
    want_key_ = false;
    webrtc::EncodedImage plain = image;
    plain.SetTemporalIndex(std::nullopt);
    webrtc::CodecSpecificInfo plain_info = *info;
    plain_info.generic_frame_info.reset();
    plain_info.template_structure.reset();
    plain_info.scalability_mode.reset();
    plain_info.codecSpecific.H264.temporal_idx = webrtc::kNoTemporalIdx;
    plain_info.codecSpecific.H264.base_layer_sync = false;
    return callback_->OnEncodedImage(plain, &plain_info);
  }
  void OnFrameDropped(uint32_t rtp_time, int spatial_id, bool end) override { callback_->OnFrameDropped(rtp_time, spatial_id, end); }

  std::unique_ptr<webrtc::VideoEncoder> encoder_;
  webrtc::EncodedImageCallback* callback_ = nullptr;
  bool want_key_ = true;
};

}  // namespace

bool HasChip() {
  return g_chip.load() != nullptr;
}

std::unique_ptr<webrtc::VideoEncoder> CreateChipEncoder() {
  return std::make_unique<ChipVideoEncoder>();
}

std::unique_ptr<webrtc::VideoEncoder> WithSoftwareBehind(const webrtc::Environment& env,
                                                         std::unique_ptr<webrtc::VideoEncoder> chip,
                                                         std::unique_ptr<webrtc::VideoEncoder> software) {
  if (!software) {
    return chip;
  }
  return webrtc::CreateVideoEncoderSoftwareFallbackWrapper(env, std::make_unique<PlainPictures>(std::move(software)),
                                                           std::make_unique<FailuresHandOver>(std::move(chip)), false);
}

}  // namespace livekit_ffi
