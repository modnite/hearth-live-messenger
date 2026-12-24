package org.hearth.messenger.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Error
import androidx.compose.material.icons.filled.HelpOutline
import androidx.compose.material.icons.filled.Sync
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import java.util.Calendar
import java.util.TimeZone
import org.hearth.messenger.data.BackupActivity
import org.hearth.messenger.data.BackupRun
import org.hearth.messenger.data.Destination

/** How backups stand, in words: what the status block at the top of the backup page says. Pure, so it is tested and rendered without a phone. */
@Immutable
data class BackupStatus(
    val kind: Kind,
    /** The headline: "Backed up today at 4:00 AM", "Last backup failed …", "Backing up now". */
    val title: String,
    /** What happened, in a line or two (each place that failed and why; how long the good one took). */
    val detail: String,
    /** When the next automatic one starts, or null when they are off. */
    val next: String?,
    /** Android does not let the alarm ring at the exact minute: the block says so, with a button to allow it. */
    val inexact: Boolean,
) {
    enum class Kind { Ok, Failed, Running, None }

    companion object {
        fun of(
            places: List<Destination>, runs: Map<String, BackupRun>, activity: BackupActivity?, nextAt: Long, scheduleOn: Boolean,
            exactAllowed: Boolean, now: Long = System.currentTimeMillis(), zone: TimeZone = TimeZone.getDefault(),
        ): BackupStatus {
            val next = if (scheduleOn && nextAt > now) "Next automatic backup ${moment(nextAt, now, zone)}" else null
            val inexact = scheduleOn && !exactAllowed
            if (activity != null && !activity.restore) return BackupStatus(Kind.Running, "Backing up now", activity.text, next, inexact)
            val mine = places.mapNotNull { d -> runs[d.id]?.let { d to it } }
            if (places.isEmpty() || mine.isEmpty()) return BackupStatus(Kind.None, "No backup yet", if (places.isEmpty()) "" else "The first one runs at the next scheduled time, or tap Back up now.", next, inexact)
            val latest = mine.maxOf { it.second.at }
            val lastRound = mine.filter { it.second.at == latest }
            val failed = lastRound.filter { !it.second.ok }
            return if (failed.isEmpty()) {
                val took = lastRound.sumOf { it.second.tookMs }
                val where = when (lastRound.size) { 1 -> "to ${lastRound[0].first.label}"; 2 -> "to both places"; else -> "to all ${lastRound.size} places" }
                BackupStatus(Kind.Ok, "Backed up ${moment(latest, now, zone)}", "Sent $where" + (if (took > 0) " in ${duration(took)}" else "") + ".", next, inexact)
            } else {
                val lastGood = mine.filter { it.second.ok }.maxOfOrNull { it.second.at }
                val why = failed.joinToString("\n") { (d, r) -> if (places.size == 1) r.message else "${d.label}: ${r.message}" }
                BackupStatus(
                    Kind.Failed, "Last backup failed, ${moment(latest, now, zone)}",
                    why + "\n" + when {
                        failed.size < lastRound.size -> lastRound.filter { it.second.ok }.joinToString(", ") { it.first.label } + " backed up fine."
                        lastGood != null -> "Last good backup ${moment(lastGood, now, zone)}."
                        else -> "No backup has finished yet."
                    }, next, inexact,
                )
            }
        }

        /** "today at 4:00 AM", "yesterday at 4:00 AM", "tomorrow at 4:00 AM", "on Tue, Dec 22 at 4:00 AM". */
        fun moment(at: Long, now: Long, zone: TimeZone = TimeZone.getDefault()): String {
            val c = Calendar.getInstance(zone).apply { timeInMillis = at }
            fun dayNo(ms: Long) = Math.floorDiv(ms + zone.getOffset(ms), 86_400_000L)
            val h = c.get(Calendar.HOUR_OF_DAY); val m = c.get(Calendar.MINUTE)
            val time = "${if (h % 12 == 0) 12 else h % 12}:${m.toString().padStart(2, '0')} ${if (h < 12) "AM" else "PM"}"
            val days = dayNo(at) - dayNo(now)
            return when (days) {
                0L -> "today at $time"
                -1L -> "yesterday at $time"
                1L -> "tomorrow at $time"
                else -> "on " + java.text.SimpleDateFormat("EEE, MMM d", java.util.Locale.US).apply { timeZone = zone }.format(java.util.Date(at)) + " at $time"
            }
        }

        fun duration(ms: Long): String {
            val s = ms / 1000
            return when {
                s < 60 -> "${s.coerceAtLeast(1)} s"
                s < 3600 -> "${s / 60} min"
                else -> "${s / 3600} h ${(s % 3600) / 60} min"
            }
        }
    }
}

/** The status block at the top of the backup page: did the last backup finish, when, and when the next one starts. */
@Composable
fun BackupStatusCard(status: BackupStatus, onAllowExact: () -> Unit, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val (icon, tint, fill) = when (status.kind) {
        BackupStatus.Kind.Ok -> Triple(Icons.Filled.CheckCircle, Color(0xFF2E7D32), Color(0xFFE8F5E9))
        BackupStatus.Kind.Failed -> Triple(Icons.Filled.Error, scheme.error, scheme.errorContainer)
        BackupStatus.Kind.Running -> Triple(Icons.Filled.Sync, scheme.primary, scheme.primaryContainer)
        BackupStatus.Kind.None -> Triple(Icons.Filled.HelpOutline, scheme.onSurfaceVariant, scheme.surfaceVariant)
    }
    Column(
        modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).clip(RoundedCornerShape(14.dp)).background(fill).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, null, tint = tint, modifier = Modifier.size(22.dp))
            Spacer(Modifier.width(10.dp))
            Text(status.title, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold, color = if (status.kind == BackupStatus.Kind.Failed) scheme.onErrorContainer else scheme.onSurface)
        }
        Column(Modifier.padding(start = 32.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(status.detail, style = MaterialTheme.typography.bodySmall, color = if (status.kind == BackupStatus.Kind.Failed) scheme.onErrorContainer else scheme.onSurfaceVariant)
            status.next?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant) }
            if (status.inexact) {
                Text("Android may start it late: alarms for Hearth are not allowed.", style = MaterialTheme.typography.bodySmall, color = scheme.error)
                TextButton(onClick = onAllowExact, contentPadding = androidx.compose.foundation.layout.PaddingValues(0.dp)) { Text("Allow alarms") }
            }
        }
    }
}
