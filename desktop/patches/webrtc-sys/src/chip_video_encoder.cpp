#include "chip_video_encoder.h"

#include <atomic>
#include <algorithm>
#include <chrono>
#include <deque>
#include <optional>
#include <set>
#include <thread>
#include <utility>
#include <vector>

#include "api/video/encoded_image.h"
#include "api/video/video_frame.h"
#include "api/video_codecs/video_encoder_software_fallback_wrapper.h"
#include "common_video/h264/h264_bitstream_parser.h"
#include "common_video/h264/h264_common.h"
#include "modules/video_coding/include/video_codec_interface.h"
#include "modules/video_coding/include/video_error_codes.h"
#include "rtc_base/logging.h"
#include "rtc_base/synchronization/mutex.h"
#include "rtc_base/time_utils.h"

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

// WebRTC keeps an encoder until the call ends, also after its camera was turned off or when nobody watches its size.
// A chip has places for only a few, so one without pictures gives its place back; the next picture takes one again.
class Resting {
 public:
  virtual ~Resting() = default;
  virtual void RestIfIdle(int64_t now_ms) = 0;

 protected:
  static constexpr int64_t kRestAfterMs = 2000;
  void Watch();
  // first thing in a destructor
  void Unwatch();
};

class RestWatch {
 public:
  static RestWatch& Get() {
    static RestWatch* const watch = new RestWatch();
    return *watch;
  }
  void Add(Resting* one) {
    webrtc::MutexLock lock(&lock_);
    all_.insert(one);
    if (!running_) {
      running_ = true;
      std::thread([this] { Run(); }).detach();
    }
  }
  void Remove(Resting* one) {
    webrtc::MutexLock lock(&lock_);
    all_.erase(one);
  }

 private:
  void Run() {
    for (;;) {
      std::this_thread::sleep_for(std::chrono::milliseconds(500));
      webrtc::MutexLock lock(&lock_);
      if (all_.empty()) {
        running_ = false;
        return;
      }
      for (Resting* one : all_) {
        one->RestIfIdle(webrtc::TimeMillis());
      }
    }
  }
  webrtc::Mutex lock_;
  std::set<Resting*> all_;
  bool running_ = false;
};

void Resting::Watch() {
  RestWatch::Get().Add(this);
}

void Resting::Unwatch() {
  RestWatch::Get().Remove(this);
}

class ChipVideoEncoder final : public webrtc::VideoEncoder, private Resting {
 public:
  ChipVideoEncoder() { Watch(); }
  ~ChipVideoEncoder() override {
    Unwatch();
    outlet_->To(nullptr);
    Close();
  }

  int InitEncode(const webrtc::VideoCodec* codec, const Settings&) override {
    if (!codec || codec->codecType != webrtc::kVideoCodecH264 || codec->width < 2 || codec->height < 2) {
      return WEBRTC_VIDEO_CODEC_ERR_PARAMETER;
    }
    webrtc::MutexLock lock(&lock_);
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
    fps_ = codec->maxFramerate;
    chip_ = chip;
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
    webrtc::MutexLock lock(&lock_);
    if (failed_ || !chip_) {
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
    last_picture_ms_ = webrtc::TimeMillis();
    // only now: a size nobody watches takes no place on the chip
    if (!encoder_) {
      encoder_ = chip_->open(width_, height_, fps_, most_ * 1000, new Held(outlet_), &Out, &Done);
      if (!encoder_) {
        failed_ = true;
        return WEBRTC_VIDEO_CODEC_FALLBACK_SOFTWARE;
      }
      if (bitrate_) {
        chip_->rate(encoder_, bitrate_);
      }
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
    webrtc::MutexLock lock(&lock_);
    const uint32_t bitrate = parameters.bitrate.get_sum_bps();
    if (bitrate > 0 && paused_) {
      want_key_ = true;
    }
    paused_ = bitrate == 0;
    if (!paused_) {
      bitrate_ = bitrate;
      if (encoder_) {
        chip_->rate(encoder_, bitrate);
      }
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
  void RestIfIdle(int64_t now_ms) override {
    webrtc::MutexLock lock(&lock_);
    if (encoder_ && now_ms - last_picture_ms_ > kRestAfterMs) {
      Close();
      want_key_ = true;
    }
  }

  void Close() {
    if (encoder_) {
      chip_->close(encoder_);
      encoder_ = nullptr;
    }
  }

  webrtc::Mutex lock_;
  int64_t last_picture_ms_ = 0;
  Held outlet_ = std::make_shared<Outlet>();
  const HearthChip* chip_ = nullptr;
  void* encoder_ = nullptr;
  int width_ = 0;
  int height_ = 0;
  uint32_t most_ = 0;
  uint32_t fps_ = 0;
  uint32_t bitrate_ = 0;
  int64_t last_time_ = 0;
  bool want_key_ = true;
  bool paused_ = false;
  bool failed_ = false;
};

// The same picture with four-byte start codes and only what is needed to read it, like `tidy` in h264.rs: drivers write it in
// their own ways, and in an encrypted call the others can't read it unless it has the form it gets on arrival.
std::vector<uint8_t> Tidy(const uint8_t* data, size_t len, bool* key) {
  std::vector<uint8_t> tidy;
  tidy.reserve(len + 32);
  for (const auto& part : webrtc::H264::FindNaluIndices({data, len})) {
    const uint8_t* begin = data + part.payload_start_offset;
    size_t size = part.payload_size;
    while (size > 0 && begin[size - 1] == 0) {
      size--;
    }
    if (size == 0) {
      continue;
    }
    const int type = begin[0] & 31;
    if (type == webrtc::H264::kSlice || type == webrtc::H264::kIdr || type == webrtc::H264::kSps || type == webrtc::H264::kPps) {
      *key |= type == webrtc::H264::kIdr;
      tidy.insert(tidy.end(), {0, 0, 0, 1});
      tidy.insert(tidy.end(), begin, begin + size);
    }
  }
  return tidy;
}

// LiveKit's encoders report a failure as an error, on which WebRTC would only try the next picture.
class FailuresHandOver final : public webrtc::VideoEncoder, private Resting, private webrtc::EncodedImageCallback {
 public:
  explicit FailuresHandOver(std::unique_ptr<webrtc::VideoEncoder> encoder) : encoder_(std::move(encoder)) { Watch(); }
  ~FailuresHandOver() override { Unwatch(); }

  int InitEncode(const webrtc::VideoCodec* codec, const Settings& settings) override {
    webrtc::MutexLock lock(&lock_);
    if (failed_ || !codec) {
      return WEBRTC_VIDEO_CODEC_FALLBACK_SOFTWARE;
    }
    codec_ = *codec;
    settings_.emplace(settings);
    resting_ = false;
    last_picture_ms_ = webrtc::TimeMillis();
    return HandOver(encoder_->InitEncode(codec, settings));
  }
  int32_t RegisterEncodeCompleteCallback(webrtc::EncodedImageCallback* callback) override {
    webrtc::MutexLock lock(&lock_);
    if (callback) {
      callback_ = callback;
      return encoder_->RegisterEncodeCompleteCallback(this);
    }
    // nothing comes any more once this is back
    const int32_t result = encoder_->RegisterEncodeCompleteCallback(nullptr);
    callback_ = nullptr;
    return result;
  }
  int32_t Release() override {
    webrtc::MutexLock lock(&lock_);
    settings_.reset();
    resting_ = false;
    return encoder_->Release();
  }
  int32_t Encode(const webrtc::VideoFrame& frame, const std::vector<webrtc::VideoFrameType>* types) override {
    webrtc::MutexLock lock(&lock_);
    if (failed_) {
      return WEBRTC_VIDEO_CODEC_FALLBACK_SOFTWARE;
    }
    if (!types || types->empty() || (*types)[0] != webrtc::VideoFrameType::kEmptyFrame) {
      last_picture_ms_ = webrtc::TimeMillis();
    }
    if (!resting_) {
      return HandOver(encoder_->Encode(frame, types));
    }
    resting_ = false;
    const int32_t begun = HandOver(encoder_->InitEncode(&codec_, *settings_));
    if (begun != WEBRTC_VIDEO_CODEC_OK) {
      return begun;
    }
    if (rates_) {
      encoder_->SetRates(*rates_);
    }
    const std::vector<webrtc::VideoFrameType> key = {webrtc::VideoFrameType::kVideoFrameKey};
    return HandOver(encoder_->Encode(frame, &key));
  }
  void SetRates(const RateControlParameters& parameters) override {
    webrtc::MutexLock lock(&lock_);
    rates_ = parameters;
    if (!resting_) {
      encoder_->SetRates(parameters);
    }
  }
  void OnPacketLossRateUpdate(float loss) override { encoder_->OnPacketLossRateUpdate(loss); }
  void OnRttUpdate(int64_t rtt_ms) override { encoder_->OnRttUpdate(rtt_ms); }
  EncoderInfo GetEncoderInfo() const override {
    EncoderInfo info = encoder_->GetEncoderInfo();
    // H.264 has no odd sizes, and a shared window can have one
    info.requested_resolution_alignment = std::max<uint32_t>(info.requested_resolution_alignment, 2);
    return info;
  }

 private:
  // On the encoder's own thread, so without the lock.
  Result OnEncodedImage(const webrtc::EncodedImage& image, const webrtc::CodecSpecificInfo* info) override {
    webrtc::EncodedImageCallback* const callback = callback_;
    if (!callback) {
      return Result(Result::OK);
    }
    bool key = false;
    const std::vector<uint8_t> tidy = Tidy(image.data(), image.size(), &key);
    webrtc::EncodedImage plain = image;
    plain.SetEncodedData(webrtc::EncodedImageBuffer::Create(tidy.data(), tidy.size()));
    webrtc::CodecSpecificInfo plain_info = *info;
    // some make key pictures by themselves now and then without saying so
    if (key) {
      plain._frameType = webrtc::VideoFrameType::kVideoFrameKey;
      plain_info.codecSpecific.H264.idr_frame = true;
    }
    return callback->OnEncodedImage(plain, &plain_info);
  }
  void OnFrameDropped(uint32_t rtp_time, int spatial_id, bool end) override {
    if (webrtc::EncodedImageCallback* const callback = callback_) {
      callback->OnFrameDropped(rtp_time, spatial_id, end);
    }
  }

  void RestIfIdle(int64_t now_ms) override {
    webrtc::MutexLock lock(&lock_);
    if (settings_ && !resting_ && !failed_ && now_ms - last_picture_ms_ > kRestAfterMs) {
      encoder_->Release();
      resting_ = true;
    }
  }

  int32_t HandOver(int32_t result) {
    if (result >= 0) {
      return result;
    }
    failed_ = true;
    return WEBRTC_VIDEO_CODEC_FALLBACK_SOFTWARE;
  }

  webrtc::Mutex lock_;
  std::unique_ptr<webrtc::VideoEncoder> encoder_;
  std::atomic<webrtc::EncodedImageCallback*> callback_{nullptr};
  webrtc::VideoCodec codec_;
  std::optional<Settings> settings_;
  std::optional<RateControlParameters> rates_;
  int64_t last_picture_ms_ = 0;
  bool resting_ = false;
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
