package org.hearth.messenger

import java.io.File
import java.util.Calendar
import java.util.TimeZone
import org.hearth.messenger.data.BackupActivity
import org.hearth.messenger.data.BackupRun
import org.hearth.messenger.data.BackupScheduler
import org.hearth.messenger.data.BackupTarget
import org.hearth.messenger.data.Destination
import org.hearth.messenger.data.PrefixTarget
import org.hearth.messenger.data.RemoteEntry
import org.hearth.messenger.data.Schedule
import org.hearth.messenger.ui.settings.BackupStatus
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class BackupScheduleStatusTest {
    private val utc = TimeZone.getTimeZone("UTC")
    private val hour = 3_600_000L
    private fun at(day: Int, h: Int, m: Int = 0) = Calendar.getInstance(utc).apply { clear(); set(2026, 11, day, h, m, 0) }.timeInMillis

    // ---- the alarm is set for the chosen clock time, not "about a period after the last run"

    @Test fun dailyBackupIsDueAtTheChosenTimeTheNextDay() {
        // Set for 04:00; the last one finished at 04:20 on the 18th; it is now 16:51 on the 18th: next is 04:00 on the 19th.
        assertEquals(at(19, 4), BackupScheduler.nextDue(Schedule.Daily, 4 * 60, at(18, 4, 20), at(18, 16, 51), utc))
    }

    @Test fun whenTheAlarmRingsTheNextOneIsTomorrow() {
        assertEquals(at(20, 4), BackupScheduler.nextDue(Schedule.Daily, 4 * 60, at(18, 4, 1), at(19, 4), utc))
    }

    @Test fun aMissedOrFirstBackupIsDueAtTheNextChosenTime() {
        assertEquals(at(19, 4), BackupScheduler.nextDue(Schedule.Daily, 4 * 60, 0L, at(18, 23), utc))
        assertEquals(at(18, 23, 30), BackupScheduler.nextDue(Schedule.Daily, 23 * 60 + 30, at(10, 4), at(18, 23), utc))
    }

    @Test fun weeklyBackupWaitsAWeek() {
        assertEquals(at(25, 4), BackupScheduler.nextDue(Schedule.Weekly, 4 * 60, at(18, 4, 5), at(18, 9), utc))
    }

    // ---- what the status block says

    private val place = Destination("a", Destination.KIND_SERVER, "This server", "")
    private val nas = Destination("b", Destination.KIND_DAV, "NAS", "https://nas")
    private val now = at(19, 9)

    @Test fun goodBackupSaysWhenAndHowLongAndWhatIsNext() {
        val s = BackupStatus.of(listOf(place), mapOf("a" to BackupRun(at(19, 4), true, "Backed up", 10, 95_000)), null, at(20, 4), true, true, now, utc)
        assertEquals(BackupStatus.Kind.Ok, s.kind)
        assertEquals("Backed up today at 4:00 AM", s.title)
        assertEquals("Sent to This server in 1 min.", s.detail)
        assertEquals("Next automatic backup tomorrow at 4:00 AM", s.next)
        assertFalse(s.inexact)
    }

    @Test fun failureSaysWhyAndWhenTheLastGoodOneWas() {
        val runs = mapOf("a" to BackupRun(at(19, 4), true, "ok"), "b" to BackupRun(at(19, 4), false, "The server answered 507."))
        val s = BackupStatus.of(listOf(place, nas), runs + ("a" to BackupRun(at(19, 4), true, "ok")), null, 0L, false, true, now, utc)
        assertEquals(BackupStatus.Kind.Failed, s.kind)
        assertEquals("Last backup failed, today at 4:00 AM", s.title)
        assertTrue(s.detail.startsWith("NAS: The server answered 507."))
        assertNull(s.next)
    }

    @Test fun neverAndRunningAndInexact() {
        assertEquals(BackupStatus.Kind.None, BackupStatus.of(listOf(place), emptyMap(), null, 0L, true, true, now, utc).kind)
        assertEquals(BackupStatus.Kind.Running, BackupStatus.of(listOf(place), emptyMap(), BackupActivity(false, "Reading chats (3 of 9)…", true), 0L, true, true, now, utc).kind)
        assertTrue(BackupStatus.of(listOf(place), emptyMap(), null, 0L, true, false, now, utc).inexact)
    }

    @Test fun momentsAcrossTheYear() {
        assertEquals("yesterday at 11:30 PM", BackupStatus.moment(at(31, 23, 30) - 365L * 24 * hour + 0, at(31, 23, 30) - 364L * 24 * hour, utc).let { it })
        assertEquals("on Tue, Dec 22 at 4:00 AM", BackupStatus.moment(at(22, 4), now, utc))
    }

    // ---- media kept once on the Hearth server, as ember-media-<id>

    @Test fun prefixTargetSeesOnlyItsOwnFiles() {
        val files = mutableMapOf("ember-backup-1.embkup" to 1L, "ember-media-abc.gz" to 2L)
        val flat = object : BackupTarget {
            override val label = "flat"
            override fun put(name: String, file: File) { files[name] = file.length() }
            override fun list() = files.map { RemoteEntry(it.key, 0, it.value) }
            override fun get(name: String, to: File) {}
            override fun delete(name: String) { files.remove(name) }
            override fun media() = PrefixTarget(this, BackupTarget.MEDIA + "-")
        }
        val media = flat.media()
        assertEquals(listOf("abc.gz"), media.list().map { it.name })
        media.delete("abc.gz")
        assertEquals(setOf("ember-backup-1.embkup"), files.keys)
    }
}
