package org.hearth.messenger.call

import org.hearth.messenger.call.HeldCameras.Shown
import org.junit.Assert.assertEquals
import org.junit.Test

class HeldCameraTest {
    private val held = HeldCameras<String>().apply { look("a", 0, CameraNow.On("old")) }

    @Test fun theOldPictureStaysUntilTheNewOneIsThere() {
        assertEquals(Shown("old", 2_000), held.look("a", 1_000, CameraNow.None))
        assertEquals(Shown("old", 3_500), held.look("a", 2_500, CameraNow.Coming))
        assertEquals(Shown("new"), held.look("a", 3_000, CameraNow.On("new")))
        assertEquals(Shown("new", 2_000), held.look("a", 9_000, CameraNow.None))
    }

    @Test fun aCameraThatWasTurnedOffGoes() {
        held.look("a", 1_000, CameraNow.None)
        assertEquals(Shown<String>(null), held.look("a", 3_000, CameraNow.None))
        assertEquals(Shown<String>(null), held.look("a", 3_100, CameraNow.Coming))
    }

    @Test fun switchedOffOnATrackThatStaysGoesAtOnce() {
        assertEquals(Shown<String>(null), held.look("a", 10, CameraNow.Muted))
        assertEquals(Shown<String>(null), held.look("a", 20, CameraNow.None))
    }

    @Test fun whoLeftIsForgotten() {
        held.keepOnly(setOf("b"))
        assertEquals(Shown<String>(null), held.look("a", 10, CameraNow.None))
    }

    @Test fun whileMyLineIsGoneNothingRunsOut() {
        held.look("a", 1_000, CameraNow.None)
        held.renew()
        assertEquals(Shown("old", 5_000), held.look("a", 20_000, CameraNow.Coming))
    }

    @Test fun whoComesStraightBackKeepsTheirPlace() {
        val people = HeldPeople<String> { it }
        assertEquals(listOf("a", "b"), people.look(0, listOf("a", "b")).people)
        assertEquals(HeldPeople.Shown(listOf("a", "b"), 2_000), people.look(100, listOf("b")))
        assertEquals(HeldPeople.Shown(listOf("a", "b")), people.look(900, listOf("b", "a")))
        people.look(1_000, listOf("b"))
        assertEquals(HeldPeople.Shown(listOf("b")), people.look(3_000, listOf("b")))
    }
}
