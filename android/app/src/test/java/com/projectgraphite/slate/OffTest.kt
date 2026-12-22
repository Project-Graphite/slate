package com.projectgraphite.slate

import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.offers
import com.projectgraphite.slate.link.Off
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.widgets.catalogue
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class OffTest {
    private val topics = Topics()

    private fun missingKinds(off: Off) = Kind.entries.filterNot { topics.offers(it, off) }

    private fun missingKeys(off: Off) = catalogue.filterNot { topics.offers(it, off) }.map { it.label }

    @Test
    fun nothingIsMissingWhileEverythingIsOn() {
        assertTrue(missingKinds(Off()).isEmpty() && missingKeys(Off()).isEmpty())
    }

    @Test
    fun aWidgetLeavesOnlyWithItsOwnFeature() {
        assertEquals(listOf(Kind.LYRICS), missingKinds(Off(topics = setOf("lyrics"), actions = emptySet())))
        assertEquals(emptyList<Kind>(), missingKinds(Off(topics = setOf("spotify"), actions = setOf("spotify"))))
        assertEquals(listOf(Kind.TRACKPAD, Kind.TYPING, Kind.DICTATION, Kind.APP_KEYS), missingKinds(Off(actions = setOf("input", "keys"))))
    }

    @Test
    fun keysLeaveWithTheirFeature() {
        assertEquals(listOf("Like this song"), missingKeys(Off(topics = setOf("spotify"), actions = setOf("spotify"))))
        assertEquals(listOf("Lights", "Screens", "Everything off"), missingKeys(Off(topics = setOf("stagehand"), actions = setOf("stagehand"))))
        val withoutInput = missingKeys(Off(actions = setOf("input", "keys")))
        assertTrue(withoutInput.containsAll(listOf("Trackpad", "Keyboard", "Number pad")))
        assertFalse("CPU" in withoutInput)
    }
}
