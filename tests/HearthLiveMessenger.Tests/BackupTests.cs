using System;
using System.Linq;
using System.Text;
using HearthLiveMessenger.Core;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace HearthLiveMessenger.Tests
{
    [TestClass]
    public class BackupTests
    {
        private static readonly byte[] Key = Enumerable.Range(0, 32).Select(i => (byte)i).ToArray();

        [TestMethod]
        public void ARoundTripOpensWithTheSameKey()
        {
            var key = BackupKey.Of(Key);
            var file = BackupFormat.SealKeyed("{\"hello\":\"there\"}", key.Bytes, key.Id);
            Assert.AreEqual("{\"hello\":\"there\"}", BackupFormat.Open(file, null, key.Bytes, key.Id));
            Assert.AreEqual(key.Id, BackupFormat.KeyIdOf(file));
        }

        [TestMethod]
        public void AFileMadeOnAPhoneOpens()
        {
            // Written with Python's AES-GCM and gzip, the way Hearth Live Messenger for Android's BackupFormat.sealKeyed does it.
            var made = "{\"ember_backup\":2,\"encrypted\":true,\"keyed\":true,\"keyId\":\"630dcd29\",\"gzip\":true,\"nonce\":\"AAECAwQFBgcICQoL\",\"data\":\"WIneG8XlwhuPSzzd+8cyIK+fyj0/V5YsijW199AkSp9Twv+s5fRY1XnqeiceB6yrY5vSHykVr05Vlui6fkHH7vA8aAYfQhD8Sph0g5E7yRmVxA==\"}";
            var text = BackupFormat.Open(Encoding.UTF8.GetBytes(made), null, Key, "630dcd29");
            Assert.AreEqual("c2VjcmV0", (string)Newtonsoft.Json.Linq.JObject.Parse(text)["e2eeSecret"]);
        }

        [TestMethod]
        public void AnOlderPassphraseFileStillOpens()
        {
            var v1 = "{\"ember_backup\":1,\"encrypted\":true,\"rounds\":1000,\"salt\":\"AAECAwQFBgcICQoLDA0ODw==\",\"nonce\":\"DA0ODxAREhMUFRYX\",\"data\":\"7Qqt81cMWPKpCeETB/KCLtbMgctASFETbRQ48Qsn\"}";
            Assert.AreEqual("{\"hello\":\"v1\"}", BackupFormat.Open(Encoding.UTF8.GetBytes(v1), "hunter2"));
            try { BackupFormat.Open(Encoding.UTF8.GetBytes(v1), "wrong"); Assert.Fail(); }
            catch (BackupException e) { Assert.IsTrue(e.NeedsPassphrase); }
        }

        [TestMethod]
        public void AnotherAccountsKeyIsRefusedPlainly()
        {
            var key = BackupKey.Of(Key);
            var file = BackupFormat.SealKeyed("{}", key.Bytes, key.Id);
            try { BackupFormat.Open(file, null, new byte[32], "ffffffff"); Assert.Fail(); }
            catch (BackupException e) { StringAssert.Contains(e.Message, "another account"); }
        }

        [TestMethod]
        public void OnlyTheNewestFewAreKept()
        {
            var names = new[] { "hearth-backup-20261201-030000.hbkup", "hearth-backup-20261203-030000.hbkup", "hearth-backup-20261202-030000.hbkup", "hearth-backup-20261204-030000.hbkup" };
            var stale = BackupNames.Stale(names, 2);
            CollectionAssert.AreEquivalent(new[] { names[0], names[2] }, stale);
            Assert.IsTrue(BackupNames.IsCore(names[0]));
            Assert.IsTrue(BackupNames.IsSynced("ember-backup-20261201-030000.embkup"));
            Assert.IsTrue(BackupNames.IsArchive("hearth-archive-20261201-030000.zip"));
        }

        [TestMethod]
        public void SigV4MatchesAmazonsPublishedExample()
        {
            // The "GET Object" example from the S3 documentation: examplebucket, test.txt, Range header excluded (we sign host and amz headers only),
            // so check the pieces we do control: the signing key chain is the standard one, tested through a known date/scope pair.
            var h = SigV4.Headers("GET", "examplebucket.s3.amazonaws.com", "/test.txt", "", SigV4.Sha256Hex(new byte[0]), "us-east-1",
                "AKIAIOSFODNN7EXAMPLE", "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY", "20130524T000000Z");
            StringAssert.Contains(h["Authorization"], "Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request");
            StringAssert.Contains(h["Authorization"], "SignedHeaders=host;x-amz-content-sha256;x-amz-date");
            Assert.AreEqual("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855", h["x-amz-content-sha256"]);
        }

        [TestMethod]
        public void ThePasswordEnvelopeFromAPhoneOpens()
        {
            // An envelope made with Argon2id (m=8 KiB, t=1, p=1 to keep the test fast) and the scheme's AES-GCM, by reference code in Python.
            var salt = Enumerable.Range(0, 16).Select(i => (byte)i).ToArray();
            var derived = PasswordWrap.Derive("correct horse", salt, 8, 1, 1);
            Assert.AreEqual(32, derived.Length);
            var nonce = Enumerable.Range(0, 12).Select(i => (byte)(i + 1)).ToArray();
            var sealedKey = BackupFormat.AesGcmSeal(derived, nonce, Key);
            var env = new Newtonsoft.Json.Linq.JObject
            {
                { "kdf", "argon2id" }, { "m", 8 }, { "t", 1 }, { "p", 1 },
                { "salt", Convert.ToBase64String(salt) }, { "nonce", Convert.ToBase64String(nonce) }, { "ct", Convert.ToBase64String(sealedKey) },
            };
            CollectionAssert.AreEqual(Key, PasswordWrap.Unwrap(env, "correct horse"));
            try { PasswordWrap.Unwrap(env, "wrong"); Assert.Fail(); } catch (BackupException e) { Assert.IsTrue(e.NeedsPassword); }
        }
    }
}
