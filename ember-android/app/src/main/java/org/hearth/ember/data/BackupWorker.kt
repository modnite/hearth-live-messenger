package org.hearth.ember.data

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.Build
import androidx.core.content.ContextCompat
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.ForegroundInfo
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.flow.collect
import kotlinx.coroutines.launch
import org.hearth.ember.ember

/**
 * A scheduled backup that found no suitable network when its alarm went off (no connection, or only mobile data with "Wi-Fi only" on). It waits
 * here for the network and then runs. It asks to run as a foreground job, so Android does not stop it after ten minutes as it does plain jobs.
 */
class BackupWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun getForegroundInfo(): ForegroundInfo {
        val n = BackupNotice.build(applicationContext, BackupActivity(false, "Starting\u2026", true))
        return if (Build.VERSION.SDK_INT >= 29) ForegroundInfo(BackupKeepAliveService.ID + 1, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC) else ForegroundInfo(BackupKeepAliveService.ID + 1, n)
    }

    override suspend fun doWork(): Result {
        // Android may refuse a foreground start from the background; the backup then runs as a plain job (an incremental one is short).
        runCatching { setForeground(getForegroundInfo()) }
        val app = applicationContext.ember
        val watcher = kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Dispatchers.Default).launch {
            app.backup.activity.collect { a -> if (a != null) BackupNotice.show(applicationContext, a) else BackupNotice.clear(applicationContext) }
        }
        try { BackupScheduler.runScheduled(applicationContext) } finally { watcher.cancel(); BackupNotice.clear(applicationContext) }
        return Result.success()
    }
}

/** The alarm that starts a scheduled backup at its time, and the system events after which the alarm has to be set again. */
class BackupAlarmReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            BackupScheduler.ACTION_ALARM -> BackupScheduler.onAlarm(context)
            else -> BackupScheduler.apply(context, context.ember.backup.settings)
        }
    }
}

object BackupScheduler {
    /** The WorkManager job of versions before 1.19, which Android ran hours late. Cancelled wherever it is still around. */
    private const val OLD_PERIODIC = "ember-backup"
    private const val WAIT_FOR_NETWORK = "ember-backup-network"
    const val ACTION_ALARM = "org.hearth.ember.BACKUP_ALARM"

    private fun alarmIntent(context: Context): PendingIntent = PendingIntent.getBroadcast(
        context, 0, Intent(context, BackupAlarmReceiver::class.java).setAction(ACTION_ALARM), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    /** Can this phone ring the backup alarm at the exact minute? (Always, unless someone took the permission away in Android's settings.) */
    fun exactAllowed(context: Context): Boolean =
        Build.VERSION.SDK_INT < 31 || context.getSystemService(AlarmManager::class.java).canScheduleExactAlarms()

    /**
     * Make the schedule match the settings: no alarm when it is off, otherwise one alarm at the next time a backup is due. It is an exact alarm
     * that also rings in Doze (the phone asleep on the nightstand), so a backup set for 04:00 starts at 04:00, not when the phone is next picked up.
     */
    fun apply(context: Context, settings: BackupSettings) {
        val alarms = context.getSystemService(AlarmManager::class.java)
        runCatching { WorkManager.getInstance(context).cancelUniqueWork(OLD_PERIODIC) }
        if (settings.schedule == Schedule.Off) {
            alarms.cancel(alarmIntent(context))
            settings.nextAt = 0L
            return
        }
        val at = nextDue(settings.schedule, settings.atMinute, lastGood(settings.lastRuns.values), System.currentTimeMillis())
        settings.nextAt = at
        if (exactAllowed(context)) alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, alarmIntent(context))
        else alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, alarmIntent(context))
    }

    /** The alarm went off: back up now, in a foreground service (an exact alarm may start one), or wait for the network first. */
    fun onAlarm(context: Context) {
        val app = context.ember
        val settings = app.backup.settings
        apply(context, settings)
        if (!app.store.signedIn || settings.schedule == Schedule.Off || settings.destinations.isEmpty()) return
        if (!networkOk(context, settings.wifiOnly)) { waitForNetwork(context, settings.wifiOnly); return }
        startScheduledService(context)
    }

    /** Start a scheduled-style backup in the foreground service. Allowed from an exact alarm and from a tap on a notification. */
    fun startScheduledService(context: Context) {
        runCatching { ContextCompat.startForegroundService(context, Intent(context, BackupKeepAliveService::class.java).setAction(BackupKeepAliveService.ACTION_SCHEDULED)) }
            .onFailure { waitForNetwork(context, context.ember.backup.settings.wifiOnly) }
    }

    private fun waitForNetwork(context: Context, wifiOnly: Boolean) {
        val request = OneTimeWorkRequestBuilder<BackupWorker>()
            .setConstraints(Constraints.Builder().setRequiredNetworkType(if (wifiOnly) NetworkType.UNMETERED else NetworkType.CONNECTED).build())
            .build()
        WorkManager.getInstance(context).enqueueUniqueWork(WAIT_FOR_NETWORK, ExistingWorkPolicy.KEEP, request)
    }

    private fun networkOk(context: Context, wifiOnly: Boolean): Boolean {
        val cm = context.getSystemService(ConnectivityManager::class.java)
        val caps = cm.getNetworkCapabilities(cm.activeNetwork) ?: return false
        if (!caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)) return false
        return !wifiOnly || caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
    }

    /**
     * The scheduled backup itself, wherever it runs (the alarm's service or the network-waiting job). Every outcome is recorded for the backup
     * page, a failure also gets a notification, and the alarm is set for the next time.
     */
    suspend fun runScheduled(context: Context) {
        val app = context.ember
        val settings = app.backup.settings
        try {
            if (!app.store.signedIn || settings.schedule == Schedule.Off || settings.destinations.isEmpty()) return
            if (app.backup.activity.value != null) return
            val results = app.backup.runNow()
            val failed = results.filter { !it.second.ok }
            if (failed.isEmpty()) BackupProblem.clear(context)
            else BackupProblem.show(context, failed.joinToString("\n") { "${it.first.label}: ${it.second.message}" })
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            BackupProblem.show(context, e.message ?: "The backup failed.")
        } finally {
            apply(context, settings)
        }
    }

    /**
     * "Back up now": a backup that belongs to the app. It runs in the app's own scope, so it carries on through every screen, with its
     * progress in the strip across the top; when the app is left a notification keeps it alive (see [BackupKeepAlive]) and it is back in the
     * strip when the app returns. Asking again while one is running does nothing. Only [cancel] stops it.
     */
    fun startManual(context: Context) {
        val app = context.ember
        if (app.backup.activity.value != null) return
        app.scope.launch {
            val message = try {
                val results = app.backup.runNow(force = true)
                val failed = results.filter { !it.second.ok }
                if (failed.isEmpty()) BackupProblem.clear(app)
                if (failed.isEmpty()) "Backed up to ${results.size} ${if (results.size == 1) "place" else "places"}." else failed.joinToString("\n") { "${it.first.label}: ${it.second.message}" }
            } catch (e: kotlinx.coroutines.CancellationException) {
                "Backup cancelled."
            } catch (e: Exception) {
                e.message ?: "The backup failed."
            }
            apply(app, app.backup.settings)
            android.widget.Toast.makeText(app, message, android.widget.Toast.LENGTH_LONG).show()
        }
    }

    /** Stop the backup that is running. This is the only way one stops before it is done. */
    fun cancel(context: Context) = context.ember.backup.cancel()

    /**
     * Has a scheduled backup been missed? True when automatic backups are on and the last good one is older than the schedule allows (plus a
     * little grace), unless something was tried in the last half hour, so a place that keeps failing is not retried at every opening.
     * The alarm can still be missed (phone off at the time); this is the safety net.
     */
    fun overdue(settings: BackupSettings, nowMs: Long = System.currentTimeMillis()): Boolean =
        isOverdue(settings.schedule, settings.destinations.isNotEmpty(), settings.lastRuns.values, nowMs)

    /** The rule on its own, so it can be tested without a phone. */
    fun isOverdue(schedule: Schedule, hasPlaces: Boolean, runs: Collection<BackupRun>, nowMs: Long): Boolean {
        if (schedule == Schedule.Off || !hasPlaces) return false
        val lastGood = lastGood(runs)
        val lastTry = runs.maxOfOrNull { it.at } ?: 0L
        val allowed = TimeUnit.HOURS.toMillis(schedule.hours) + TimeUnit.MINUTES.toMillis(30)
        return nowMs - lastGood > allowed && nowMs - lastTry > TimeUnit.MINUTES.toMillis(30)
    }

    fun lastGood(runs: Collection<BackupRun>): Long = runs.filter { it.ok }.maxOfOrNull { it.at } ?: 0L

    /** Called whenever the app comes to the front: a missed backup starts now, in the app, instead of waiting for the next alarm. */
    fun catchUp(context: Context) {
        val app = context.ember
        if (app.store.signedIn && overdue(app.backup.settings)) startManual(context)
    }

    /**
     * When the next automatic backup is due: the first time the clock reads [atMinute] once the schedule's period since the last good backup
     * has nearly passed (two hours early is close enough, so a daily 04:00 backup that finished at 04:20 is due again at 04:00 the next day).
     */
    fun nextDue(schedule: Schedule, atMinute: Int, lastGoodMs: Long, nowMs: Long, zone: java.util.TimeZone = java.util.TimeZone.getDefault()): Long {
        val earliest = maxOf(nowMs, lastGoodMs + TimeUnit.HOURS.toMillis(schedule.hours) - TimeUnit.HOURS.toMillis(2))
        return earliest + delayUntil(atMinute, earliest, zone)
    }

    /** Milliseconds from [nowMs] to the next time the clock reads [atMinute] minutes after midnight. */
    fun delayUntil(atMinute: Int, nowMs: Long, zone: java.util.TimeZone = java.util.TimeZone.getDefault()): Long {
        val c = java.util.Calendar.getInstance(zone).apply { timeInMillis = nowMs; set(java.util.Calendar.HOUR_OF_DAY, atMinute / 60); set(java.util.Calendar.MINUTE, atMinute % 60); set(java.util.Calendar.SECOND, 0); set(java.util.Calendar.MILLISECOND, 0) }
        if (c.timeInMillis <= nowMs) c.add(java.util.Calendar.DAY_OF_MONTH, 1)
        return c.timeInMillis - nowMs
    }
}
