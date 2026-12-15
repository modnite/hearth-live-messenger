using System;
using System.Runtime.InteropServices;
using System.Threading;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// 16 kHz mono 16-bit audio over winmm, which is what Windows 7 SP1 ships.
    /// Capture is delivered in 20 ms blocks so they map 1:1 to G.711 frames; playback
    /// queues decoded mu-law from the call bridge.
    /// </summary>
    internal sealed class CallAudio : IDisposable
    {
        public const int SampleRate = 16000;
        public const int BlockSamples = 320;
        public const int BlockBytes = BlockSamples * 2;

        private const int WAVE_MAPPER = -1;
        private const int CALLBACK_FUNCTION = 0x00030000;

        public event Action<byte[]> PcmCaptured;              // 640-byte 20 ms blocks

        private readonly WaveDelegate _captureCallback;
        private readonly WaveDelegate _playCallback;
        private IntPtr _capture;
        private IntPtr _play;
        private bool _started;
        private int _disposed;

        public CallAudio()
        {
            _captureCallback = OnCapture;
            _playCallback = OnPlay;
        }

        /// <summary>False when the machine has no capture or playback device.</summary>
        public bool Available { get; private set; }

        public string LastError { get; private set; }

        public bool Start()
        {
            if (_started) return Available;
            _started = true;

            try
            {
                var format = Format();
                var capture = OpenDevice(true, format);
                var play = OpenDevice(false, format);
                _capture = capture;
                _play = play;
                Available = true;
            }
            catch (Exception ex)
            {
                LastError = ex.Message;
                Available = false;
                Dispose();
            }

            return Available;
        }

        private static WAVEFORMATEX Format()
        {
            return new WAVEFORMATEX
            {
                wFormatTag = 1,                       // PCM
                nChannels = 1,
                nSamplesPerSec = SampleRate,
                wBitsPerSample = 16,
                nBlockAlign = 2,
                nAvgBytesPerSec = SampleRate * 2,
                cbSize = 0,
            };
        }

        private IntPtr OpenDevice(bool capture, WAVEFORMATEX format)
        {
            var header = new WAVEHDR
            {
                lpData = Marshal.AllocHGlobal(BlockBytes),
                dwBufferLength = BlockBytes,
            };

            var handle = IntPtr.Zero;
            var result = capture
                ? waveInOpen(out handle, WAVE_MAPPER, ref format, _captureCallback, IntPtr.Zero, CALLBACK_FUNCTION)
                : waveOutOpen(out handle, WAVE_MAPPER, ref format, _playCallback, IntPtr.Zero, CALLBACK_FUNCTION);

            if (result != 0) throw new InvalidOperationException("audio device error " + result);

            if (capture)
            {
                header.dwFlags = 0;
                waveInPrepareHeader(handle, ref header, Marshal.SizeOf(typeof(WAVEHDR)));
                waveInHeader(handle, ref header);
            }

            return handle;
        }

        private void OnCapture(IntPtr device, uint message, IntPtr instance, IntPtr param1, IntPtr param2)
        {
            const uint WIM_DATA = 0x3C0;
            if (message != WIM_DATA || _capture == IntPtr.Zero) return;

            var header = (WAVEHDR)Marshal.PtrToStructure(param1, typeof(WAVEHDR));
            var block = new byte[BlockBytes];
            Marshal.Copy(header.lpData, block, 0, BlockBytes);

            var handler = PcmCaptured;
            if (handler != null)
            {
                try { handler(block); } catch (Exception) { }
            }

            // Requeue for the next 20 ms.
            waveInHeader(_capture, ref header);
        }

        /// <summary>Receives one 20 ms mu-law frame and plays it as PCM.</summary>
        public void PlayMulaw(byte[] mulaw)
        {
            if (!Available || _play == IntPtr.Zero || mulaw == null) return;

            var pcm = Core.G711.DecodeToPcm(mulaw);
            var size = Math.Min(pcm.Length, BlockBytes * 8);
            if (size <= 0) return;
            var data = Marshal.AllocHGlobal(size);
            Marshal.Copy(pcm, 0, data, size);

            var header = new WAVEHDR
            {
                lpData = data,
                dwBufferLength = (uint)size,
            };

            waveOutPrepareHeader(_play, ref header, Marshal.SizeOf(typeof(WAVEHDR)));
            waveOutWrite(_play, ref header, Marshal.SizeOf(typeof(WAVEHDR)));
        }

        private void OnPlay(IntPtr device, uint message, IntPtr instance, IntPtr param1, IntPtr param2)
        {
            const uint WOM_DONE = 0x3BD;
            if (message != WOM_DONE) return;
            try
            {
                var header = (WAVEHDR)Marshal.PtrToStructure(param1, typeof(WAVEHDR));
                waveOutUnprepareHeader(device, ref header, Marshal.SizeOf(typeof(WAVEHDR)));
                Marshal.FreeHGlobal(header.lpData);
            }
            catch (Exception)
            {
            }
        }

        public void Dispose()
        {
            if (Interlocked.Exchange(ref _disposed, 1) != 0) return;

            if (_capture != IntPtr.Zero)
            {
                try { waveInStop(_capture); waveInClose(_capture); } catch (Exception) { }
                _capture = IntPtr.Zero;
            }
            if (_play != IntPtr.Zero)
            {
                try { waveOutReset(_play); waveOutClose(_play); } catch (Exception) { }
                _play = IntPtr.Zero;
            }
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct WAVEFORMATEX
        {
            public ushort wFormatTag;
            public ushort nChannels;
            public uint nSamplesPerSec;
            public uint nAvgBytesPerSec;
            public ushort nBlockAlign;
            public ushort wBitsPerSample;
            public ushort cbSize;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct WAVEHDR
        {
            public IntPtr lpData;
            public uint dwBufferLength;
            public uint dwBytesRecorded;
            public IntPtr dwUser;
            public uint dwFlags;
            public uint dwLoops;
            public IntPtr lpNext;
            public IntPtr reserved;
        }

        private delegate void WaveDelegate(IntPtr device, uint message, IntPtr instance, IntPtr param1, IntPtr param2);

        [DllImport("winmm.dll")]
        private static extern int waveInOpen(out IntPtr handle, int device, ref WAVEFORMATEX format,
            WaveDelegate callback, IntPtr instance, int flags);

        [DllImport("winmm.dll")]
        private static extern int waveInPrepareHeader(IntPtr handle, ref WAVEHDR header, int size);

        [DllImport("winmm.dll")]
        private static extern int waveInHeader(IntPtr handle, ref WAVEHDR header);

        [DllImport("winmm.dll")]
        private static extern int waveInStop(IntPtr handle);

        [DllImport("winmm.dll")]
        private static extern int waveInClose(IntPtr handle);

        [DllImport("winmm.dll")]
        private static extern int waveOutOpen(out IntPtr handle, int device, ref WAVEFORMATEX format,
            WaveDelegate callback, IntPtr instance, int flags);

        [DllImport("winmm.dll")]
        private static extern int waveOutPrepareHeader(IntPtr handle, ref WAVEHDR header, int size);

        [DllImport("winmm.dll")]
        private static extern int waveOutWrite(IntPtr handle, ref WAVEHDR header, int size);

        [DllImport("winmm.dll")]
        private static extern int waveOutUnprepareHeader(IntPtr handle, ref WAVEHDR header, int size);

        [DllImport("winmm.dll")]
        private static extern int waveOutReset(IntPtr handle);

        [DllImport("winmm.dll")]
        private static extern int waveOutClose(IntPtr handle);
    }
}
