#!/usr/bin/env python3
"""Open a Hearth Live Messenger history archive (ember-archive-*.zip) on a computer.

    python open_archive.py ember-archive-20261026-164045.zip OUTPUT_FOLDER [backup key or passphrase]

Writes chats.json (every chat with its messages) and the files from media/ into OUTPUT_FOLDER. From Hearth Live Messenger 1.19 the files are kept once next to
the archives (an ember-media folder, or ember-media-<id> files on a Hearth server) and are read from there. Archives made by Hearth Live Messenger 0.4 and later are sealed with
AES-256-GCM under your account's backup key (Settings, Backup and encryption, Backup key in Hearth Live Messenger): give that key as the last argument. Older ones
used a passphrase: PBKDF2-SHA256 over it (rounds and salt are in archive.json). Every file inside is its 12 byte nonce followed by the sealed data.
Needs the `cryptography` package for a sealed archive (pip install cryptography). The Hearth Live Messenger Backup Reader (tools/backup-reader) does the same
with windows and can sign in to your server for the key.
"""
import base64
import getpass
import gzip
import hashlib
import json
import os
import sys
import zipfile


def main() -> None:
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    archive, out = sys.argv[1], sys.argv[2]
    z = zipfile.ZipFile(archive)
    header = json.loads(z.read("archive.json"))
    opener = lambda b: b
    if header.get("encrypted"):
        from cryptography.hazmat.primitives.ciphers.aead import AESGCM

        if header.get("keyed"):
            text = (sys.argv[3] if len(sys.argv) > 3 else getpass.getpass("Backup key: ")).strip().replace(" ", "")
            key = base64.b64decode(text + "=" * (-len(text) % 4))
            if len(key) != 32:
                sys.exit("That is not a backup key (it is 43 letters and numbers).")
        else:
            passphrase = sys.argv[3] if len(sys.argv) > 3 else getpass.getpass("Passphrase: ")
            key = hashlib.pbkdf2_hmac("sha256", passphrase.encode(), base64.b64decode(header["salt"]), header["rounds"], 32)
        aes = AESGCM(key)
        opener = lambda b: aes.decrypt(b[:12], b[12:], None)
    os.makedirs(os.path.join(out, "media"), exist_ok=True)
    compressed = bool(header.get("compressed"))
    for name in z.namelist():
        if name == "chats.json" or name.startswith("media/"):
            try:
                data = opener(z.read(name))
                # chats.json and media/<id>.gz were compressed before they were sealed
                if (name == "chats.json" and compressed) or name.endswith(".gz"):
                    data = gzip.decompress(data)
                    name = name[:-3] if name.endswith(".gz") else name
            except Exception:
                sys.exit("Wrong key or passphrase, or the file is damaged.")
            with open(os.path.join(out, name), "wb") as f:
                f.write(data)
    # From Hearth Live Messenger 1.19 the pictures and files sit next to the archive, kept once for every archive.
    beside = os.path.dirname(os.path.abspath(archive))
    candidates = []
    folder = os.path.join(beside, "ember-media")
    if os.path.isdir(folder):
        candidates += [(os.path.join(folder, n), n) for n in os.listdir(folder)]
    candidates += [(os.path.join(beside, n), n[len("ember-media-"):]) for n in os.listdir(beside) if n.startswith("ember-media-")]
    for path, name in candidates:
        try:
            data = opener(open(path, "rb").read())
            if name.endswith(".gz"):
                data, name = gzip.decompress(data), name[:-3]
        except Exception:
            print("could not open", path)
            continue
        with open(os.path.join(out, "media", name), "wb") as f:
            f.write(data)
    index = json.load(open(os.path.join(out, "chats.json"), encoding="utf8"))
    chats = index["chats"]
    print(f"{len(chats)} chats, {sum(len(c['messages']) for c in chats)} messages, {len(os.listdir(os.path.join(out, 'media')))} files")
    for s in index.get("skipped", []):
        print("skipped:", s)


if __name__ == "__main__":
    main()
