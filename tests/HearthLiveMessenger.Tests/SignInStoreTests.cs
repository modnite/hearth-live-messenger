using System;
using System.IO;
using System.Security.Cryptography;
using HearthLiveMessenger.Core;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace HearthLiveMessenger.Tests
{
    /// <summary>
    /// The sign-in panel's persistence. The password is never stored: the remembered
    /// device secret is DPAPI-protected and the file has to survive a corrupt write.
    /// </summary>
    [TestClass]
    public class SignInStoreTests
    {
        private string _directory;

        [TestInitialize]
        public void Setup()
        {
            _directory = Path.Combine(Path.GetTempPath(), "hlm-signin-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(_directory);
        }

        [TestCleanup]
        public void Cleanup()
        {
            try { if (Directory.Exists(_directory)) Directory.Delete(_directory, true); }
            catch (IOException) { }
        }

        private string StatePath { get { return Path.Combine(_directory, "signin.json"); } }

        [TestMethod]
        public void Load_missing_file_returns_empty_state()
        {
            var state = SignInStore.Load(StatePath);
            Assert.IsNull(state.Username);
            Assert.IsFalse(state.HasRememberedDevice);
            Assert.IsFalse(state.SignInAutomatically);
        }

        [TestMethod]
        public void Save_then_load_round_trips_every_field()
        {
            var original = new SavedSignIn
            {
                ServerUrl = "https://hearth.example",
                Username = "alice",
                RememberUsername = true,
                RememberPassword = true,
                SignInAutomatically = true,
                DeviceId = "dev_1",
                ProtectedToken = SignInStore.Protect("secret-token"),
            };

            SignInStore.Save(StatePath, original);
            var loaded = SignInStore.Load(StatePath);

            Assert.AreEqual(original.ServerUrl, loaded.ServerUrl);
            Assert.AreEqual("alice", loaded.Username);
            Assert.IsTrue(loaded.RememberUsername);
            Assert.IsTrue(loaded.RememberPassword);
            Assert.IsTrue(loaded.SignInAutomatically);
            Assert.IsTrue(loaded.HasRememberedDevice);
            Assert.AreEqual("secret-token", SignInStore.Unprotect(loaded.ProtectedToken));
        }

        [TestMethod]
        public void Save_leaves_no_temporary_file()
        {
            SignInStore.Save(StatePath, new SavedSignIn { Username = "alice" });
            SignInStore.Save(StatePath, new SavedSignIn { Username = "bob" });

            Assert.IsFalse(File.Exists(StatePath + ".tmp"));
            Assert.AreEqual("bob", SignInStore.Load(StatePath).Username);
        }

        [TestMethod]
        public void Corrupt_file_loads_as_empty_state()
        {
            File.WriteAllText(StatePath, "{ this is not json");
            var state = SignInStore.Load(StatePath);
            Assert.IsNull(state.Username);
            Assert.IsFalse(state.HasRememberedDevice);
        }

        [TestMethod]
        public void Protected_secret_is_not_plaintext_on_disk()
        {
            var state = new SavedSignIn
            {
                Username = "alice",
                DeviceId = "dev_1",
                ProtectedToken = SignInStore.Protect("super-secret-token"),
            };
            SignInStore.Save(StatePath, state);

            var text = File.ReadAllText(StatePath);
            Assert.IsFalse(text.Contains("super-secret-token"), "the token must never be stored in the clear");
            Assert.IsTrue(text.Contains("alice"), "the username is not a secret");
        }

        [TestMethod]
        public void Unprotect_rejects_a_tampered_blob()
        {
            var blob = SignInStore.Protect("super-secret-token");
            var bytes = Convert.FromBase64String(blob);
            bytes[bytes.Length - 1] ^= 0x5A;

            Assert.ThrowsException<CryptographicException>(
                () => SignInStore.Unprotect(Convert.ToBase64String(bytes)));
        }

        [TestMethod]
        public void Account_normalizes_the_server_url()
        {
            using (var account = new HearthAccount("https://hearth.example:8443/base/", StatePath))
            {
                Assert.AreEqual("https://hearth.example:8443/base", account.ServerUrl);
                Assert.IsFalse(account.IsAuthenticated);
                Assert.IsNotNull(account.Settings);
            }
        }

        [TestMethod]
        public void Account_drops_a_trailing_slash_on_a_bare_host()
        {
            using (var account = new HearthAccount("http://192.168.1.20:3000/", StatePath))
            {
                Assert.AreEqual("http://192.168.1.20:3000", account.ServerUrl);
            }
        }

        [TestMethod]
        public void Account_without_a_saved_device_skips_auto_sign_in()
        {
            using (var account = new HearthAccount("https://hearth.example", StatePath))
            {
                var result = account.TryAutoSignInAsync().GetAwaiter().GetResult();
                Assert.AreEqual(AutoSignInStatus.Skipped, result.Status);
                Assert.IsFalse(result.Succeeded);
            }
        }
    }
}
