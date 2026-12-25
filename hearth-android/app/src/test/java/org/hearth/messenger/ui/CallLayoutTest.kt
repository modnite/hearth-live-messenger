package org.hearth.messenger.ui

import org.hearth.messenger.ui.hearth.call.gridColumns
import org.hearth.messenger.ui.hearth.call.showsGrid
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CallLayoutTest {
    @Test fun focusNeverShowsTheGrid() {
        for (pinned in listOf(true, false)) for (sharing in listOf(true, false)) for (left in listOf(true, false))
            assertFalse(showsGrid(gridChosen = false, pinned = pinned, sharing = sharing, shareLeft = left))
    }

    @Test fun gridGivesWayToAPickedTileAndToANewShare() {
        assertTrue(showsGrid(gridChosen = true, pinned = false, sharing = false, shareLeft = false))
        assertFalse(showsGrid(gridChosen = true, pinned = true, sharing = false, shareLeft = false))
        assertFalse(showsGrid(gridChosen = true, pinned = false, sharing = true, shareLeft = false))
        assertTrue(showsGrid(gridChosen = true, pinned = false, sharing = true, shareLeft = true))
    }

    @Test fun columnsFollowTheShapeOfTheScreen() {
        assertEquals(1, gridColumns(1, 366f, 640f))
        assertEquals(1, gridColumns(2, 366f, 640f))
        assertEquals(2, gridColumns(2, 700f, 300f))
        assertEquals(1, gridColumns(3, 366f, 640f))
        assertEquals(2, gridColumns(4, 366f, 640f))
        assertEquals(2, gridColumns(6, 366f, 640f))
        assertEquals(3, gridColumns(5, 700f, 300f))
    }
}
