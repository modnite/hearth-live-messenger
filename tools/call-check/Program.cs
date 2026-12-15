using System;
using System.Threading;
using System.Threading.Tasks;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.CallCheck
{
    /// <summary>
    /// Checks the server's legacy call bridge from a Windows client's point of view:
    /// signs in, opens a DM with the peer account, connects /legacycall, and reports
    /// whether the bridge is enabled and audio flows.
    /// </summary>
    internal static class Program
    {
        private static int Main(string[] args)
        {
            try
            {
                return RunAsync().GetAwaiter().GetResult();
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine("fatal: " + ex);
                return 2;
            }
        }

        private static async Task<int> RunAsync()
        {
            var url = Environment.GetEnvironmentVariable("HEARTH_URL") ?? "https://call.cdsrv.com";
            var user = Environment.GetEnvironmentVariable("HEARTH_USER");
            var pass = Environment.GetEnvironmentVariable("HEARTH_PASS");
            var peer = Environment.GetEnvironmentVariable("HEARTH_PEER") ?? "hlmcheck42";
            if (string.IsNullOrEmpty(user) || string.IsNullOrEmpty(pass))
            {
                Console.Error.WriteLine("set HEARTH_USER and HEARTH_PASS");
                return 2;
            }

            using (var api = new HearthApiClient(url))
            {
                var me = await api.LoginAsync(user, pass);
                Console.WriteLine("signed in as " + me.Username);

                var card = await api.LookupAsync(peer);
                if (card == null || card.User == null)
                {
                    Console.Error.WriteLine("peer not found: " + peer);
                    return 2;
                }

                var room = await api.OpenDirectMessageAsync(card.User.Id);
                Console.WriteLine("room " + room.Id + " with " + card.User.Username);

                using (var call = new LegacyCallClient(api.BaseUri, () => api.SessionCookieValue, "hlm-check"))
                {
                    int frames = 0;
                    var first = new TaskCompletionSource<byte[]>();
                    call.AudioReceived += data =>
                    {
                        Interlocked.Increment(ref frames);
                        first.TrySetResult(data);
                    };
                    call.Closed += reason => Console.WriteLine("closed: " + reason);

                    var hello = await call.ConnectAsync(room.Id);
                    Console.WriteLine("HELLO ok=" + hello.Ok + " bridge=" + hello.Bridge +
                                      " identity=" + hello.Identity + " error=" + hello.Error);
                    if (!hello.Ok)
                    {
                        Console.WriteLine("bridge unavailable: " + hello.Error);
                        return 1;
                    }

                    // 2 s of 20 ms silence frames, 320 mu-law bytes each.
                    var silence = new byte[LegacyCallClient.FrameSamples];
                    for (var i = 0; i < 100; i++)
                    {
                        await call.SendAudioAsync(silence);
                        await Task.Delay(20);
                    }

                    try
                    {
                        var audio = await Task.WhenAny(first.Task, Task.Delay(3000)) == first.Task
                            ? await first.Task
                            : null;
                        Console.WriteLine(audio == null
                            ? "no audio came back (nobody else is in the call)"
                            : "received a " + audio.Length + "-byte audio frame; total " + frames);
                    }
                    catch (Exception ex)
                    {
                        Console.WriteLine("audio receive failed: " + ex.Message);
                    }
                }
            }

            Console.WriteLine("call bridge check done");
            return 0;
        }
    }
}
