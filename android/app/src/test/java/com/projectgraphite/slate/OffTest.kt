package com.projectgraphite.slate

import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.offers
import com.projectgraphite.slate.board.templates
import com.projectgraphite.slate.link.Agents
import com.projectgraphite.slate.link.Lattice
import com.projectgraphite.slate.link.Off
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.widgets.agentKeys
import com.projectgraphite.slate.widgets.appThere
import com.projectgraphite.slate.widgets.catalogue
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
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
    fun agentKeysAreOfferedOnlyWhileTheAppThatRunsThemIsThere() {
        fun offered(agents: Agents?, lattice: Lattice?) = agentKeys.filter { appThere(it.action, agents, lattice) }.map { it.label }
        val own = listOf("Approve next request", "Agents waiting")
        assertEquals(own, offered(null, null))
        assertEquals(own, offered(Agents(running = false), Lattice(running = false)))
        assertEquals(own + listOf("Snooze agents", "Clear finished agents"), offered(Agents(running = true), null))
        assertEquals(own + "Start agent session", offered(null, Lattice(running = true)))
    }

    @Test
    fun theAgentPagesAreThereForAnyCodingAgent() {
        listOf("sessions", "quotas", "deepwork").forEach { id ->
            val template = templates.first { it.id == id }
            assertNull(id, template.page(emptySet()))
            val page = template.page(setOf("agents"))!!
            assertTrue(id, page.tiles.any { it.kind == Kind.AGENTS || it.kind == Kind.LIMITS })
        }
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
