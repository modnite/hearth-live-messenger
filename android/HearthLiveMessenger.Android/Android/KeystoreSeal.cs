using System;
using System.Text;
using Android.Security.Keystore;
using Java.Security;
using Javax.Crypto;
using Javax.Crypto.Spec;

namespace HearthLiveMessenger.App.Droid
{
    /// <summary>Seals small secrets (the end-to-end private key) with an AES-GCM key that never leaves the Android Keystore.</summary>
    internal static class KeystoreSeal
    {
        private const string Alias = "hearth-e2ee-wrap";

        private static IKey GetKey()
        {
            var store = KeyStore.GetInstance("AndroidKeyStore");
            store.Load(null);
            if (!store.ContainsAlias(Alias))
            {
                var gen = KeyGenerator.GetInstance(KeyProperties.KeyAlgorithmAes, "AndroidKeyStore");
                gen.Init(new KeyGenParameterSpec.Builder(Alias, KeyStorePurpose.Encrypt | KeyStorePurpose.Decrypt)
                    .SetBlockModes(KeyProperties.BlockModeGcm)
                    .SetEncryptionPaddings(KeyProperties.EncryptionPaddingNone)
                    .SetKeySize(256).Build());
                gen.GenerateKey();
            }
            return store.GetKey(Alias, null);
        }

        public static string Seal(string secret)
        {
            var cipher = Cipher.GetInstance("AES/GCM/NoPadding");
            cipher.Init(CipherMode.EncryptMode, GetKey());
            var iv = cipher.GetIV();
            var data = cipher.DoFinal(Encoding.UTF8.GetBytes(secret));
            var all = new byte[iv.Length + data.Length];
            Buffer.BlockCopy(iv, 0, all, 0, iv.Length);
            Buffer.BlockCopy(data, 0, all, iv.Length, data.Length);
            return Convert.ToBase64String(all);
        }

        public static string Open(string sealedSecret)
        {
            var all = Convert.FromBase64String(sealedSecret);
            var cipher = Cipher.GetInstance("AES/GCM/NoPadding");
            cipher.Init(CipherMode.DecryptMode, GetKey(), new GCMParameterSpec(128, all, 0, 12));
            return Encoding.UTF8.GetString(cipher.DoFinal(all, 12, all.Length - 12));
        }
    }
}
