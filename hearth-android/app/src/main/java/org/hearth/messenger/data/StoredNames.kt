package org.hearth.messenger.data

/**
 * Names that are already written down outside the code: on people's phones, in their backups and on their servers. They began with the app's
 * first name and cannot follow it: a phone that looked for its sign-in under another name would be signed out, and a client that has not been
 * updated yet would not find a backup called something else. New names do not belong here.
 */
object StoredNames {
    private const val FIRST = "ember"

    // Settings files on the phone.
    const val SESSION = "${FIRST}_session"
    const val SESSION_PLAIN = "${FIRST}_session_plain"
    const val BACKUP_SETTINGS = "${FIRST}_backup"
    const val BACKUP_SETTINGS_PLAIN = "${FIRST}_backup_plain"
    const val PREFS = "${FIRST}_prefs"
    const val CALL = "${FIRST}_call"
    const val STICKERS = "${FIRST}_stickers"
    const val EMOJI = "${FIRST}_emoji"
    const val UPDATE = "${FIRST}_update"

    // Background jobs scheduled by versions before 1.23. They name classes that have moved since, so they are taken off the list.
    // The first ran backups before 1.19, hours late.
    const val OLD_BACKUP_JOB = "$FIRST-backup"
    const val OLD_BACKUP_NETWORK_JOB = "$FIRST-backup-network"
    const val OLD_UPDATE_JOB = "$FIRST-update-check"
    const val OLD_NOTIFY_JOB = "$FIRST-notify-check"

    // What a call's low battery note was called before 1.23.
    const val OLD_BATTERY_TOPIC = "$FIRST.battery"

    // The backup format, shared with the desktop client and the Backup Reader.
    const val BACKUP_MARK = "${FIRST}_backup"
    const val ARCHIVE_MARK = "${FIRST}_archive"
    const val BACKUP_PREFIX = "$FIRST-backup-"
    const val BACKUP_SUFFIX = ".embkup"
    const val ARCHIVE_PREFIX = "$FIRST-archive-"
    const val MEDIA = "$FIRST-media"
}
