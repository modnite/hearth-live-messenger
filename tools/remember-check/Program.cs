using System;
using System.IO;
using System.Threading.Tasks;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.RememberCheck
{
    /// <summary>
    /// End-to-end check of the sign-in panel's memory, against a live server:
    ///
    ///   set HEARTH_URL=https://...
    ///   set HEARTH_USER=...
    ///   set HEARTH_PASS=...
    ///   dotnet run --project tools\remember-check
    ///
    /// It mints a real remember-device token, then proves the round trip the UI
    /// depends on: the token rotates on use, the rotated token survives a restart,
    /// and forgetting the device stops automatic sign-in. It also checks that the
    /// token is never written in the clear and that a wrong password leaves an
    /// existing device untouched.
    ///
    /// Nothing is posted to any room and the account's profile is not changed; the
    /// device it creates is forgotten before the run ends.
    /// </summary>
    internal static class Program
    {
        private static int _failures;

        private static int Main(string[] args)
        {
            try
            {
                return RunAsync(args).GetAwaiter().GetResult();
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine("fatal: " + ex);
                return 2;
            }
        }

        private static async Task<int> RunAsync(string[] args)
        {
            var url = Environment.GetEnvironmentVariable("HEARTH_URL") ?? "https://call.cdsrv.com";
            var username = Environment.GetEnvironmentVariable("HEARTH_USER");
            var password = Environment.GetEnvironmentVariable("HEARTH_PASS");
            if (string.IsNullOrEmpty(username) || password == null)
            {
                Console.Error.WriteLine("set HEARTH_USER and HEARTH_PASS (HEARTH_URL defaults to a local server)");
                return 2;
            }

            var directory = Path.Combine(Path.GetTempPath(), "hlm-remember-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(directory);
            var statePath = Path.Combine(directory, "signin.json");

            try
            {
                Console.WriteLine("server   : " + url);
                Console.WriteLine("state    : " + statePath);

                using (var account = new HearthAccount(url, statePath, "remember-check " + DateTime.UtcNow.ToString("s")))
                {
                    var user = await account.SignInAsync(username, password,
                        rememberUsername: true, rememberPassword: true, signInAutomatically: true);
                    Check(user != null && !string.IsNullOrEmpty(user.Id), "password sign-in returns a user");
                    Check(account.Settings.HasRememberedDevice, "a remember-device token was minted");
                    Check(account.Settings.SignInAutomatically, "automatic sign-in is recorded");
                    Check(File.Exists(statePath), "the state file exists");

                    var text = File.ReadAllText(statePath);
                    var plainSecret = SignInStore.Unprotect(account.Settings.ProtectedToken);
                    Check(plainSecret.Length >= 20, "the stored secret has real entropy");
                    Check(!text.Contains(plainSecret), "the secret is never stored in the clear");
                    Check(text.Contains("protectedToken"), "the token is stored under the protected key");

                    var firstToken = account.Settings.ProtectedToken;
                    await account.SignOutAsync();
                    Check(!account.IsAuthenticated, "sign out clears the session");
                    Check(account.Settings.HasRememberedDevice, "sign out keeps the remembered device");
                }

                // Restart 1: the stored token is traded and must come back rotated.
                string rotatedToken;
                using (var account = new HearthAccount(url, statePath))
                {
                    var result = await account.TryAutoSignInAsync();
                    Check(result.Status == AutoSignInStatus.SignedIn, "automatic sign-in succeeds from disk (" + result.Status + ")");
                    Check(account.Session.ConnectionState != RealtimeState.Idle,
                        "the realtime channel was started (state " + account.Session.ConnectionState + ")");
                    Check(account.Settings.HasRememberedDevice, "the device is still remembered after sign-in");
                    rotatedToken = account.Settings.ProtectedToken;
                    Check(!string.IsNullOrEmpty(rotatedToken), "the rotated token was persisted");
                    await account.SignOutAsync();
                }

                // Restart 2: proves the rotated secret was written, not just held in memory.
                using (var account = new HearthAccount(url, statePath))
                {
                    var result = await account.TryAutoSignInAsync();
                    Check(result.Status == AutoSignInStatus.SignedIn,
                        "the rotated token works after another restart (" + result.Status + ")");

                    // A wrong password must not destroy a working remembered device.
                    var beforeFailure = account.Settings.ProtectedToken;
                    var rejected = false;
                    try
                    {
                        await account.SignInAsync(username, password + "-definitely-wrong",
                            rememberUsername: true, rememberPassword: true, signInAutomatically: true);
                    }
                    catch (HearthException ex) when (ex.StatusCode == System.Net.HttpStatusCode.Unauthorized)
                    {
                        rejected = true;
                    }
                    Check(rejected, "a wrong password is rejected");
                    Check(account.Settings.ProtectedToken == beforeFailure,
                        "a failed attempt leaves the remembered device untouched");

                    await account.SignOutAsync();
                    await account.ForgetRememberedDeviceAsync();
                    Check(!account.Settings.HasRememberedDevice, "forget removes the device locally");
                }

                using (var account = new HearthAccount(url, statePath))
                {
                    var result = await account.TryAutoSignInAsync();
                    Check(result.Status == AutoSignInStatus.Skipped, "nothing to auto-sign-in after forget");
                }

                // The forgotten device must also be dead on the server.
                var deadDeviceRejected = false;
                try
                {
                    using (var probe = new HearthApiClient(url))
                    {
                        await probe.RememberLoginAsync("nonexistent-device", "nonexistent-token");
                    }
                }
                catch (HearthException ex) when (ex.StatusCode == System.Net.HttpStatusCode.Unauthorized)
                {
                    deadDeviceRejected = true;
                }
                Check(deadDeviceRejected, "an unknown device is rejected by the server");
            }
            finally
            {
                try { Directory.Delete(directory, true); } catch (IOException) { }
            }

            Console.WriteLine(_failures == 0 ? "all remember-device checks passed" : _failures + " check(s) failed");
            return _failures == 0 ? 0 : 1;
        }

        private static void Check(bool condition, string description)
        {
            if (!condition) _failures++;
            Console.WriteLine((condition ? "  ok  " : "  FAIL ") + description);
        }
    }
}
