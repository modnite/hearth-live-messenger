package livekit.org.webrtc;

import android.media.MediaCodecInfo;
import android.media.MediaCodecList;
import java.nio.ByteBuffer;
import java.util.Map;

/**
 * Android's own H.264 encoder in place of a chip's, for the emulator, which has none: WebRTC takes only chips. In this package because WebRTC keeps
 * its parts to itself. With messy it writes the way some chips do: a marker part first and short start codes.
 */
public class SoftChip implements VideoEncoderFactory {
    private final EglBase.Context egl;
    private final boolean messy;

    public SoftChip(EglBase.Context egl, boolean messy) { this.egl = egl; this.messy = messy; }

    @Override public VideoCodecInfo[] getSupportedCodecs() {
        Map<String, String> params = MediaCodecUtils.getCodecProperties(VideoCodecMimeType.H264, false);
        return new VideoCodecInfo[] {new VideoCodecInfo("H264", params, new java.util.ArrayList<>())};
    }

    @Override public VideoEncoder createEncoder(VideoCodecInfo info) {
        for (MediaCodecInfo c : new MediaCodecList(MediaCodecList.REGULAR_CODECS).getCodecInfos()) {
            if (!c.isEncoder() || !MediaCodecUtils.codecSupportsType(c, VideoCodecMimeType.H264)) continue;
            MediaCodecInfo.CodecCapabilities can = c.getCapabilitiesForType(VideoCodecMimeType.H264.mimeType());
            Integer surface = MediaCodecUtils.selectColorFormat(MediaCodecUtils.TEXTURE_COLOR_FORMATS, can);
            Integer yuv = MediaCodecUtils.selectColorFormat(MediaCodecUtils.ENCODER_COLOR_FORMATS, can);
            VideoEncoder e = new HardwareVideoEncoder(new MediaCodecWrapperFactoryImpl(), c.getName(), VideoCodecMimeType.H264, surface, yuv, info.params,
                3600, 0, new BaseBitrateAdjuster(), (EglBase14.Context) egl);
            return messy ? new Messy(e) : e;
        }
        return null;
    }

    private static class Messy implements VideoEncoder {
        private final VideoEncoder in;
        Messy(VideoEncoder in) { this.in = in; }

        @Override public VideoCodecStatus initEncode(Settings settings, Callback callback) {
            return in.initEncode(settings, (image, info) -> {
                byte[] d = new byte[image.buffer.remaining()];
                image.buffer.duplicate().get(d);
                java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
                out.write(new byte[] {0, 0, 0, 1, 9, 16}, 0, 6);
                for (int i = 0; i < d.length; i++) {
                    if (i + 3 < d.length && d[i] == 0 && d[i + 1] == 0 && d[i + 2] == 0 && d[i + 3] == 1) continue; // 00 00 00 01 becomes 00 00 01
                    out.write(d[i]);
                }
                ByteBuffer b = ByteBuffer.allocateDirect(out.size());
                b.put(out.toByteArray()).rewind();
                EncodedImage copy = EncodedImage.builder().setBuffer(b, null).setEncodedWidth(image.encodedWidth).setEncodedHeight(image.encodedHeight)
                    .setCaptureTimeNs(image.captureTimeNs).setFrameType(image.frameType).setRotation(image.rotation).setQp(image.qp).createEncodedImage();
                callback.onEncodedFrame(copy, info);
                copy.release();
            });
        }
        @Override public VideoCodecStatus release() { return in.release(); }
        @Override public VideoCodecStatus encode(VideoFrame frame, EncodeInfo info) { return in.encode(frame, info); }
        @Override public VideoCodecStatus setRateAllocation(BitrateAllocation allocation, int framerate) { return in.setRateAllocation(allocation, framerate); }
        @Override public VideoCodecStatus setRates(RateControlParameters r) { return in.setRates(r); }
        @Override public ScalingSettings getScalingSettings() { return in.getScalingSettings(); }
        @Override public String getImplementationName() { return in.getImplementationName(); }
        @Override public EncoderInfo getEncoderInfo() { return in.getEncoderInfo(); }
        @Override public boolean isHardwareEncoder() { return in.isHardwareEncoder(); }
    }
}
