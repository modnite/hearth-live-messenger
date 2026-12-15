using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.LiveSmoke
{
    /// <summary>
    /// Read-only acceptance run against a live Hearth server.
    ///
    ///   set HEARTH_URL=https://call.cdsrv.com
    ///   set HEARTH_USER=...
    ///   set HEARTH_PASS=...
    ///   dotnet run --project tools\live-smoke
    ///
    /// It signs in, opens the socket, waits for ready, loads a direct message transcript,
    /// exercises the read-only endpoints, and restores presence. It never posts a message,
    /// never deletes anything, and never changes the profile.
    /// </summary>
    internal static class Program
    {
        private static readonly List<string> SeenKinds = new List<string>();
        private static int _failures;

        private static async Task<int> Main()
        {
            var url = Environment.GetEnvironmentVariable("HEARTH_URL") ?? "https://call.cdsrv.com";
            var username = Environment.GetEnvironmentVariable("HEARTH_USER");
            var password = Environment.GetEnvironmentVariable("HEARTH_PASS");

            if (string.IsNullOrEmpty(username) || string.IsNullOrEmpty(password))
            {
                Console.Error.WriteLine("set HEARTH_USER and HEARTH_PASS (HEARTH_URL defaults to https://call.cdsrv.com)");
                return 2;
            }

            using (var api = new HearthApiClient(url))
            using (var session = new HearthSession(api, "live-smoke"))
            {
                var ready = new TaskCompletionSource<bool>();
                HearthUser original = null;

                Action<string> mark = kind =>
                {
                    lock (SeenKinds)
                    {
                        if (!SeenKinds.Contains(kind)) SeenKinds.Add(kind);
                    }
                };

                session.Ready += (me, online, calls) =>
                {
                    original = me;
                    mark("ready");
                    Console.WriteLine("ready: me=" + me.Username + " status=" + me.Status +
                                      " online=" + online.Count + " calls=" + calls.Count);
                    ready.TrySetResult(true);
                };

                session.MessageAdded += m => mark("message");
                session.MessageUpdated += m => mark("message.updated");
                session.MessageRemoved += (r, i) => mark("message.deleted");
                session.RoomChanged += r => mark("room.updated");
                session.RoomRemoved += r => mark("room.removed");
                session.RoomEventLine += (r, t) => mark("room.event");
                session.PresenceChanged += u => mark("presence");
                session.TypingChanged += (r, u, t) => mark("typing");
                session.Nudged += (r, u) => mark("nudge");
                session.PinsChanged += (r, p) => mark("pins");
                session.ReadChanged += (r, u, a) => mark("read");
                session.CallStateChanged += c => mark("call.active");
                session.Faulted += ex => Console.WriteLine("fault: " + ex.Message);
                session.Demoted += reason => Console.WriteLine("demoted: " + reason);

                Console.WriteLine("server: " + url);
                try
                {
                    await session.SignInAsync(username, password);
                }
                catch (HearthException ex)
                {
                    Console.Error.WriteLine("sign-in failed: " + (int)ex.StatusCode + " " + ex.Message);
                    return 1;
                }

                if (!await Within(ready.Task, TimeSpan.FromSeconds(20)))
                {
                    Console.Error.WriteLine("no ready frame within 20 s");
                    return 1;
                }

                await session.RefreshRoomsAsync();
                var rooms = session.Rooms;
                var visible = session.VisibleRooms.ToList();
                Console.WriteLine("rooms: " + rooms.Count + " (visible " + visible.Count +
                                  ", archived " + rooms.Count(r => r.Archived) + ")");
                Check(rooms.Count > 0, "expected at least one room");

                var direct = visible.FirstOrDefault(r => r.IsDirect);
                if (direct != null)
                {
                    var title = direct.Title(session.Me.Id);
                    var store = await session.OpenRoomAsync(direct.Id);
                    Console.WriteLine("dm: '" + title + "' messages=" + store.Count +
                                      " newest=" + (store.NewestAt.HasValue ? store.NewestAt.Value.ToString() : "-"));
                    Check(store.Count > 0, "expected an existing direct message transcript");

                    var older = await session.LoadOlderAsync(direct.Id, 20);
                    Console.WriteLine("older page: " + older.Count);
                    Check(store.Count >= older.Count, "scroll-up must not lose messages");
                }
                else
                {
                    Console.WriteLine("dm: none visible (skipping transcript check)");
                }

                var contacts = await api.GetContactsAsync();
                Console.WriteLine("contacts: " + contacts.Contacts.Count + " incoming=" + contacts.Incoming.Count +
                                  " outgoing=" + contacts.Outgoing.Count);

                var users = await api.GetUsersAsync();
                Console.WriteLine("visible users: " + users.Count);
                Check(users.Count > 0, "expected the visible user set");

                var code = await api.GetFriendCodeAsync();
                Console.WriteLine("friend code: " + code.Display);
                Check(!string.IsNullOrEmpty(code.Code), "friend code must be present");

                var hits = await api.SearchAsync("the");
                Console.WriteLine("search 'the': " + hits.Count + " hits");

                var media = visible.Count > 0
                    ? await api.GetMediaAsync(visible[0].Id, null, 5)
                    : new List<MediaItem>();
                Console.WriteLine("media in first visible room: " + media.Count);

                if (original != null && original.Status == PresenceStatus.Online)
                {
                    await session.SetPresenceAsync(PresenceStatus.Away, original.StatusMessage ?? string.Empty);
                    await Task.Delay(600);
                    await session.SetPresenceAsync(PresenceStatus.Online, original.StatusMessage ?? string.Empty);
                    Console.WriteLine("presence: away then restored to online");
                }
                else
                {
                    Console.WriteLine("presence: left untouched (account was not online)");
                }

                Console.WriteLine("frames: " + string.Join(",", SeenKinds.ToArray()));
                Check(SeenKinds.Contains("ready"), "ready frame must be observed");

                if (Environment.GetEnvironmentVariable("HEARTH_SMOKE_WRITE") == "1")
                {
                    // Reversible: mint a device token, rotate it once, prove the old secret is dead,
                    // then forget the device. Leaves no residue on the account.
                    var device = await api.RememberDeviceAsync("live-smoke " + DateTime.UtcNow.ToString("s"));
                    Check(!string.IsNullOrEmpty(device.Id) && !string.IsNullOrEmpty(device.Token), "remember returns id and token");

                    var rotated = await session.RememberSignInAsync(device.Id, device.Token);
                    Check(rotated.Token != device.Token, "remember-login must rotate the secret");

                    bool oldSecretRejected = false;
                    try
                    {
                        await api.RememberLoginAsync(device.Id, device.Token);
                    }
                    catch (HearthException ex)
                    {
                        oldSecretRejected = ex.StatusCode == System.Net.HttpStatusCode.Unauthorized;
                    }
                    Check(oldSecretRejected, "the previous device secret must stop working");

                    await api.ForgetDeviceAsync(device.Id, rotated.Token);
                    Console.WriteLine("remember-device: mint -> rotate -> old secret rejected -> forgotten");
                }

                Console.WriteLine(_failures == 0 ? "OK" : "FAILED: " + _failures + " check(s)");
                return _failures == 0 ? 0 : 1;
            }
        }

        private static void Check(bool condition, string what)
        {
            if (condition) return;
            _failures++;
            Console.Error.WriteLine("check failed: " + what);
        }

        private static async Task<bool> Within(Task task, TimeSpan timeout)
        {
            var completed = await Task.WhenAny(task, Task.Delay(timeout));
            return completed == task;
        }
    }
}
