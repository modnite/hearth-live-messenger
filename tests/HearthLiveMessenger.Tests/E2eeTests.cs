using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using HearthLiveMessenger.Core;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace HearthLiveMessenger.Tests
{
    [TestClass]
    public class E2eeTests
    {
        /// <summary>A tiny server: it keeps each device's public key and the wraps it has been given, like the real one.</summary>
        private sealed class FakeServer : IE2eeApi
        {
            public readonly Dictionary<string, string> Keys = new Dictionary<string, string>();
            public readonly List<Tuple<string, WrapDto>> Wraps = new List<Tuple<string, WrapDto>>();

            public Task<DeviceRegistration> E2eeRegisterDeviceAsync(string deviceId, string publicKey, CancellationToken ct)
            {
                Keys[deviceId] = publicKey;
                var mine = Wraps.Where(w => w.Item1 == deviceId).Select(w => w.Item2).ToList();
                return Task.FromResult(new DeviceRegistration { Wraps = mine, HasGroupKey = Wraps.Count > 0 });
            }

            public Task<List<E2eeDevice>> GetE2eeDevicesAsync(CancellationToken ct)
            {
                return Task.FromResult(Keys.Select(k => new E2eeDevice
                {
                    Id = k.Key, PublicKey = k.Value,
                    KeyIds = Wraps.Where(w => w.Item1 == k.Key).Select(w => w.Item2.KeyId).ToList(),
                }).ToList());
            }

            public Task E2eeWrapAsync(string senderDevice, string recipientDevice, string keyId, WrapDto wrapped, CancellationToken ct)
            {
                Wraps.Add(Tuple.Create(recipientDevice, new WrapDto { SenderDevice = senderDevice, KeyId = keyId, Eph = wrapped.Eph, N = wrapped.N, Ct = wrapped.Ct }));
                return Task.FromResult(0);
            }
        }

        private sealed class Store : IE2eeKeyStore
        {
            public string DeviceId { get; set; }
            public string Secret { get; set; }
        }

        private static byte[] Hex(string h) { return Enumerable.Range(0, h.Length / 2).Select(i => Convert.ToByte(h.Substring(i * 2, 2), 16)).ToArray(); }
        private static string ToHex(byte[] b) { return BitConverter.ToString(b).Replace("-", "").ToLowerInvariant(); }

        [TestMethod]
        public void HChaCha20MatchesTheDraftTestVector()
        {
            // draft-irtf-cfrg-xchacha, section 2.2.1.
            var key = Enumerable.Range(0, 32).Select(i => (byte)i).ToArray();
            var nonce = Hex("000000090000004a0000000031415927");
            Assert.AreEqual("82413b4227b27bfed30e42508a877d73a0f9e4d58a74a853c12ec41326d3ecdc", ToHex(Primitives.HChaCha20(key, nonce)));
        }

        [TestMethod]
        public void XChaCha20Poly1305MatchesLibsodium()
        {
            // Produced with libsodium (PyNaCl): key 00..1f, nonce 00..17, no associated data.
            var key = Enumerable.Range(0, 32).Select(i => (byte)i).ToArray();
            var nonce = Enumerable.Range(0, 24).Select(i => (byte)i).ToArray();
            var plain = System.Text.Encoding.UTF8.GetBytes("hello hearth end to end");
            var sealedBytes = Primitives.XChaCha20Poly1305Encrypt(key, nonce, plain, new byte[0]);
            Assert.AreEqual("f6a76313fff2e5cb523652a6eb37c68c6b33478598b879ce0c795209f7693bb6f2902481e35263", ToHex(sealedBytes));
            CollectionAssert.AreEqual(plain, Primitives.XChaCha20Poly1305Decrypt(key, nonce, sealedBytes, new byte[0]));
        }

        [TestMethod]
        public void X25519MatchesLibsodium()
        {
            var sk = Enumerable.Range(1, 32).Select(i => (byte)i).ToArray();
            var pk = Primitives.PublicFromPrivate(sk);
            Assert.AreEqual("07a37cbc142093c8b755dc1b10e86cb426374ad16aa853ed0bdfc0b2b86d1c7c", ToHex(pk));
            var sk2 = Enumerable.Range(40, 32).Select(i => (byte)i).ToArray();
            Assert.AreEqual("504c7dc3cb4da16c4b626acf9034118fd680783e54a70a4e8650320d894b8115", ToHex(Primitives.SharedSecret(sk2, pk)));
        }

        [TestMethod]
        public void ATamperedMessageIsRefused()
        {
            var key = Enumerable.Range(0, 32).Select(i => (byte)i).ToArray();
            var nonce = Primitives.RandomBytes(24);
            var sealedBytes = Primitives.XChaCha20Poly1305Encrypt(key, nonce, new byte[] { 1, 2, 3, 4 }, new byte[0]);
            sealedBytes[0] ^= 1;
            try { Primitives.XChaCha20Poly1305Decrypt(key, nonce, sealedBytes, new byte[0]); Assert.Fail("A changed message must not open."); }
            catch (Org.BouncyCastle.Crypto.InvalidCipherTextException) { }
        }

        [TestMethod]
        public void HkdfMatchesTheReferenceValue()
        {
            // Computed independently with Python's hmac module: HKDF-SHA256, salt "hearth-e2ee-v1", ikm 00..1f, info "hearth:chat:room1".
            var ikm = Enumerable.Range(0, 32).Select(i => (byte)i).ToArray();
            var okm = E2ee.Hkdf(ikm, "hearth:chat:room1");
            Assert.AreEqual("15c4af02dd26cfcc2d32de20e380c0be2165313a49e4bd1dc758b06d97e57d45", BitConverter.ToString(okm).Replace("-", "").ToLowerInvariant());
        }

        [TestMethod]
        public async Task AFirstDeviceMakesTheKeyAndSealsAMessageItCanOpen()
        {
            var server = new FakeServer();
            var a = new E2ee(server, new Store { DeviceId = "phone" });
            await a.InitAsync(createIfMissing: true);
            Assert.AreEqual(E2eeStatus.Ready, a.Status);
            var sealedText = a.EncryptText("room1", "hello there");
            Assert.IsTrue(E2ee.IsEncrypted(sealedText));
            Assert.AreEqual("hello there", a.DecryptText("room1", sealedText));
            Assert.IsNull(a.DecryptText("room2", sealedText), "A message belongs to its room: another room's key must not open it.");
        }

        [TestMethod]
        public async Task ANewDeviceWaitsUntilAnApprovedOneLetsItIn()
        {
            var server = new FakeServer();
            var phone = new E2ee(server, new Store { DeviceId = "phone" });
            await phone.InitAsync(createIfMissing: true);
            var sealedText = phone.EncryptText("room1", "see you at nine");

            var desktop = new E2ee(server, new Store { DeviceId = "desktop" });
            await desktop.InitAsync();
            Assert.AreEqual(E2eeStatus.Waiting, desktop.Status);
            Assert.IsNull(desktop.DecryptText("room1", sealedText));

            await phone.InitAsync(); // the phone sees the new device and wraps the group key to it
            await desktop.InitAsync();
            Assert.AreEqual(E2eeStatus.Ready, desktop.Status);
            Assert.AreEqual("see you at nine", desktop.DecryptText("room1", sealedText));
            Assert.AreEqual(phone.LatestKeyId, desktop.LatestKeyId);
        }

        [TestMethod]
        public async Task FilesAreSealedWithTheirOwnKeyAndOpenWithTheirEnvelope()
        {
            var server = new FakeServer();
            var a = new E2ee(server, new Store { DeviceId = "phone" });
            await a.InitAsync(createIfMissing: true);
            var data = Enumerable.Range(0, 1000).Select(i => (byte)(i * 7)).ToArray();
            string envelope;
            var sealedFile = a.SealFile("room1", data, "image/png", out envelope);
            CollectionAssert.AreNotEqual(data, sealedFile);
            Assert.AreEqual("image/png", E2ee.MimeOf(envelope));
            CollectionAssert.AreEqual(data, a.OpenFile("room1", envelope, sealedFile));
            Assert.IsNull(a.OpenFile("room2", envelope, sealedFile));
        }
    }
}
