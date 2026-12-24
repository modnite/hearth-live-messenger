package org.hearth.messenger.data

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.collect
import kotlinx.coroutines.launch
import org.hearth.messenger.R
import org.hearth.messenger.hearth

/**
 * A backup started in the app belongs to the app: it runs in the app's scope and shows in the strip on every screen. This service exists only
 * for the time the app is left: it keeps the process alive with a notification (what the backup is doing, and Cancel), and it is stopped the
 * moment the app comes back to the front, where the strip takes over again. Nothing here runs the backup.
 */
class BackupKeepAliveService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val app = applicationContext.hearth
        latestStart = startId
        if (intent?.action == ACTION_CANCEL) { app.backup.cancel(); stopSelf(startId); return START_NOT_STICKY }
        // Android ends the app when a service it was asked to start in the foreground stops before it got there, so that comes first,
        // even when the backup is already over or the app is back in front.
        val back = BackupKeepAlive.arrived()
        if (intent?.action == ACTION_SCHEDULED) { runScheduled(); if (back) leave(); return START_NOT_STICKY }
        val now = app.backup.activity.value
        startAs(notification(now ?: BackupActivity(false, "Finishing\u2026", false)))
        if (now == null || back) { leave(); return START_NOT_STICKY }
        watching?.cancel()
        watching = scope.launch {
            app.backup.activity.collect { a ->
                if (a == null) leave()
                else getSystemService(NotificationManager::class.java).notify(ID, notification(a))
            }
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() { scope.cancel(); runCatching { if (lock?.isHeld == true) lock?.release() } }

    @Volatile private var latestStart = 0
    private var watching: kotlinx.coroutines.Job? = null

    /** Stops, unless Android has another start waiting: that one has to reach the foreground first, and stops by itself if there is nothing to do. */
    private fun leave() { stopForeground(STOP_FOREGROUND_REMOVE); stopSelf(latestStart) }

    private var lock: android.os.PowerManager.WakeLock? = null
    private var scheduled: kotlinx.coroutines.Job? = null

    /**
     * The alarm's backup: this service is in the foreground from the first moment (Android allows that from an exact alarm), holds the CPU
     * awake while the phone is otherwise asleep, runs the backup in the app's scope and goes away when it is done.
     */
    private fun runScheduled() {
        val app = applicationContext.hearth
        startAs(notification(app.backup.activity.value ?: BackupActivity(false, "Starting\u2026", true)))
        if (scheduled?.isActive == true) return
        lock = getSystemService(android.os.PowerManager::class.java).newWakeLock(android.os.PowerManager.PARTIAL_WAKE_LOCK, "hearth:backup").apply { setReferenceCounted(false); acquire(3 * 60 * 60 * 1000L) }
        val watch = scope.launch { app.backup.activity.collect { a -> if (a != null) getSystemService(NotificationManager::class.java).notify(ID, notification(a)) } }
        scheduled = app.scope.launch {
            try { BackupScheduler.runScheduled(applicationContext) } finally {
                watch.cancel()
                runCatching { if (lock?.isHeld == true) lock?.release() }
                leave()
            }
        }
    }

    private fun startAs(n: Notification) {
        if (Build.VERSION.SDK_INT >= 29) startForeground(ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC) else startForeground(ID, n)
    }

    private fun notification(activity: BackupActivity): Notification {
        val nm = getSystemService(NotificationManager::class.java)
        if (nm.getNotificationChannel(CHANNEL) == null) {
            nm.createNotificationChannel(NotificationChannel(CHANNEL, "Backups", NotificationManager.IMPORTANCE_LOW).apply { description = "Shown while a backup runs and the app is closed"; setShowBadge(false) })
        }
        val open = packageManager.getLaunchIntentForPackage(packageName)?.let { PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT) }
        val cancel = PendingIntent.getService(this, 1, Intent(this, BackupKeepAliveService::class.java).setAction(ACTION_CANCEL), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        return NotificationCompat.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_stat_hearth).setContentTitle(if (activity.fraction != null) "Backing up Hearth, ${(activity.fraction!! * 100).toInt()}%" else "Backing up Hearth").setContentText(activity.text)
            .setStyle(NotificationCompat.BigTextStyle().bigText(activity.text))
            .setOngoing(true).setOnlyAlertOnce(true).setProgress(if (activity.total > 0) activity.total else 0, activity.done, activity.total == 0).setContentIntent(open)
            .addAction(0, "Cancel", cancel).build()
    }

    companion object {
        const val CHANNEL = "backup"
        const val ID = 7031
        const val ACTION_CANCEL = "org.hearth.messenger.BACKUP_CANCEL"
        const val ACTION_SCHEDULED = "org.hearth.messenger.BACKUP_SCHEDULED"
    }
}

/**
 * The notification of a scheduled backup that runs while the app is closed. Android does not let a background job start a foreground service,
 * so this is an ordinary ongoing notification with progress and Cancel; it is posted while the backup runs and removed when it ends.
 */
object BackupNotice {
    private fun channel(context: Context) {
        val nm = context.getSystemService(NotificationManager::class.java)
        if (nm.getNotificationChannel(BackupKeepAliveService.CHANNEL) == null) {
            nm.createNotificationChannel(NotificationChannel(BackupKeepAliveService.CHANNEL, "Backups", NotificationManager.IMPORTANCE_LOW).apply { description = "Shown while a backup runs and the app is closed"; setShowBadge(false) })
        }
    }

    fun show(context: Context, activity: BackupActivity) {
        runCatching { context.getSystemService(NotificationManager::class.java).notify(BackupKeepAliveService.ID + 1, build(context, activity)) }
    }

    fun build(context: Context, activity: BackupActivity): Notification {
        channel(context)
        val open = context.packageManager.getLaunchIntentForPackage(context.packageName)?.let { PendingIntent.getActivity(context, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT) }
        val cancel = PendingIntent.getService(context, 1, Intent(context, BackupKeepAliveService::class.java).setAction(BackupKeepAliveService.ACTION_CANCEL), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val n = NotificationCompat.Builder(context, BackupKeepAliveService.CHANNEL)
            .setSmallIcon(R.drawable.ic_stat_hearth)
            .setContentTitle((if (activity.restore) "Restoring Hearth" else "Backing up Hearth") + (activity.fraction?.let { ", ${(it * 100).toInt()}%" } ?: "")).setContentText(activity.text)
            .setStyle(NotificationCompat.BigTextStyle().bigText(activity.text))
            .setOngoing(true).setOnlyAlertOnce(true).setProgress(if (activity.total > 0) activity.total else 0, activity.done, activity.total == 0).setContentIntent(open)
            .apply { if (activity.canCancel) addAction(0, "Cancel", cancel) }.build()
        return n
    }

    fun clear(context: Context) { runCatching { context.getSystemService(NotificationManager::class.java).cancel(BackupKeepAliveService.ID + 1) } }
}

object BackupKeepAlive {
    // Starts Android has not delivered yet, and whether the app came back to the front meanwhile. Stopping the service before such a start
    // is delivered makes Android end the app, so the service is left to stop itself once it has arrived.
    private var waiting = 0
    private var stopOnArrival = false

    /** Asks for the service in the foreground. Throws when Android refuses. */
    @Synchronized fun start(context: Context, intent: Intent) {
        ContextCompat.startForegroundService(context, intent)
        waiting++
        stopOnArrival = false
    }

    /** A start reached the service. True when the app is back in front and the service should go again. */
    @Synchronized internal fun arrived(): Boolean {
        if (waiting > 0) waiting--
        if (waiting > 0 || !stopOnArrival) return false
        stopOnArrival = false
        return true
    }

    /** The app was left while a backup runs: keep it going with a notification. (Android may refuse a start from the background; the backup then simply goes on while the process lives.) */
    fun onLeft(context: Context) {
        if (context.hearth.backup.activity.value?.restore == false) {
            runCatching { start(context, Intent(context, BackupKeepAliveService::class.java)) }
        }
    }

    /** The app is back in front: the strip shows the backup again and the notification goes. */
    @Synchronized fun onReturned(context: Context) {
        if (waiting > 0) { stopOnArrival = true; return }
        runCatching { context.stopService(Intent(context, BackupKeepAliveService::class.java)) }
    }
}

/**
 * A backup that did not finish, said where it cannot be missed: a notification that stays until the next good backup (or until swiped), with
 * the reason, a tap that opens the app, and Try again.
 */
object BackupProblem {
    private const val CHANNEL = "backup-problems"
    private const val ID = 7033

    fun show(context: Context, reason: String) {
        val nm = context.getSystemService(NotificationManager::class.java)
        if (nm.getNotificationChannel(CHANNEL) == null) {
            nm.createNotificationChannel(NotificationChannel(CHANNEL, "Backup problems", NotificationManager.IMPORTANCE_DEFAULT).apply { description = "When a backup could not be finished" })
        }
        val open = context.packageManager.getLaunchIntentForPackage(context.packageName)?.let { PendingIntent.getActivity(context, 2, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT) }
        val retry = PendingIntent.getForegroundService(context, 3, Intent(context, BackupKeepAliveService::class.java).setAction(BackupKeepAliveService.ACTION_SCHEDULED), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val n = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_stat_hearth).setContentTitle("Backup failed").setContentText(reason)
            .setStyle(NotificationCompat.BigTextStyle().bigText(reason)).setContentIntent(open).setAutoCancel(true)
            .addAction(0, "Try again", retry).build()
        runCatching { nm.notify(ID, n) }
    }

    fun clear(context: Context) { runCatching { context.getSystemService(NotificationManager::class.java).cancel(ID) } }
}
