using System;

namespace HearthLiveMessenger.Core
{
    /// <summary>ITU-T G.711 mu-law, the codec the legacy call bridge speaks.</summary>
    public static class G711
    {
        private const int Bias = 0x84;
        private const int Clip = 32635;

        private static readonly short[] DecodeTable = BuildDecodeTable();

        public static byte Encode(short sample)
        {
            var value = (int)sample;
            var sign = (value >> 8) & 0x80;
            if (sign != 0) value = -value;
            if (value > Clip) value = Clip;
            value += Bias;

            var exponent = 7;
            for (var mask = 0x4000; (value & mask) == 0 && exponent > 0; mask >>= 1) exponent--;
            var mantissa = (value >> (exponent + 3)) & 0x0F;
            return (byte)(~(sign | (exponent << 4) | mantissa) & 0xFF);
        }

        public static short Decode(byte value)
        {
            return DecodeTable[value];
        }

        public static byte[] EncodePcm(byte[] pcm, int extraSamples = 0)
        {
            if (pcm == null) return new byte[0];
            var count = pcm.Length / 2;
            var output = new byte[count + extraSamples];
            for (var i = 0; i < count; i++)
            {
                var sample = (short)(pcm[i * 2] | (pcm[i * 2 + 1] << 8));
                output[i] = Encode(sample);
            }
            return output;
        }

        public static byte[] DecodeToPcm(byte[] mulaw)
        {
            if (mulaw == null) return new byte[0];
            var output = new byte[mulaw.Length * 2];
            for (var i = 0; i < mulaw.Length; i++)
            {
                var sample = DecodeTable[mulaw[i]];
                output[i * 2] = (byte)(sample & 0xFF);
                output[i * 2 + 1] = (byte)((sample >> 8) & 0xFF);
            }
            return output;
        }

        private static short[] BuildDecodeTable()
        {
            var table = new short[256];
            for (var i = 0; i < 256; i++)
            {
                var u = ~i & 0xFF;
                var sign = u & 0x80;
                var exponent = (u >> 4) & 7;
                var mantissa = u & 0x0F;
                var sample = ((mantissa << 3) + Bias) << exponent;
                sample -= Bias;
                table[i] = (short)(sign != 0 ? -sample : sample);
            }
            return table;
        }
    }
}
