# Backups

Settings, Backup and encryption.

## What a backup contains

Each run writes two files to every place you added:

| File | Contents |
|---|---|
| `ember-backup-<date>.embkup` | Your encryption key, settings and stickers |
| `ember-archive-<date>.zip` | A readable archive of your chats and their files. Included unless you switch it off under Included |

The newest five runs are kept per place.

## Places

- Your Hearth server (kept per person, with a quota the server owner sets)
- A folder Android can reach, which includes Google Drive, OneDrive, Proton Drive and Dropbox through their apps
- WebDAV or Nextcloud
- S3-compatible storage such as MinIO, Backblaze B2 or Wasabi (SigV4)
- FTP or FTPS
- SFTP

Any number of places can be active at once.

## Schedule

Daily, weekly or monthly, at a time of day you pick. A run that could not start on time (phone off, no Wi-Fi) starts when Hearth Live Messenger is opened or the phone allows it. Back up now makes a complete backup at any time. A running backup or restore shows a strip on every screen, including the sign-in screen, and only Cancel stops it.

## Sealing and keys

- Every file is sealed with AES-256-GCM.
- The key belongs to your account. The Hearth server makes it the first time and hands it only to you after sign-in (`GET /api/backup/key`).
- From 0.6 the key is also stored inside each backup, wrapped with your account password (Argon2id). A backup then opens with the password alone, in Hearth Live Messenger or in the Backup Reader.
- The key is shown under Backup key, for reading a backup on a computer.
- Backups made before 0.4 were sealed with a passphrase and still open.

## Staying in sync across devices

Android, Windows and Linux share one backup on the Hearth server (Keep in sync with my other devices, on by default).

- Signing in with your password on any client puts it back by itself: the keys that open encrypted chats, files and voice notes, and on a new install the settings, stickers and GIFs. Messages and shared media live on the server and need no restore.
- Each client saves its own part at most once a day, when the password changes and on Back up now, and passes the other clients' parts on untouched. Nothing is sent when nothing changed.
- It is an ordinary `ember-backup-<date>.embkup` file, version 3: the server cannot open it.
- A device keeps its own private key. The backup holds the group keys (`e2eeKeys`), which are then wrapped to the new device.
- If your password was reset since the backup was made, the client asks for the earlier one, or starts fresh. Until then it writes nothing, so the old backup stays the newest.

## Restoring

- A new device: see above.
- Later: Settings, Backup and encryption, Restore. Restores keep running when you leave the page.

## Reading a backup on a computer

- [Backup Reader](../tools/backup-reader): Windows, macOS and Linux. It asks your server for your key after you sign in, or takes the key from Hearth Live Messenger. It lists chats, searches, shows pictures and saves files. It cannot open anyone else's backup.
- `tools/open_archive.py` does the same on the command line.
- Release assets named `Hearth-Backup-Reader-<OS>.zip` come from the `backup-reader` workflow.
