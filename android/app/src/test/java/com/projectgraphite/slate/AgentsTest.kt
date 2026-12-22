package com.projectgraphite.slate

import com.projectgraphite.slate.link.AgentRequest
import com.projectgraphite.slate.link.AgentSession
import com.projectgraphite.slate.link.risky
import com.projectgraphite.slate.link.Agents
import com.projectgraphite.slate.link.Lattice
import com.projectgraphite.slate.link.LatticeSession
import com.projectgraphite.slate.widgets.beside
import com.projectgraphite.slate.widgets.folderName
import com.projectgraphite.slate.widgets.tokens
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AgentsTest {
    @Test
    fun aSessionThatBeaconShowsIsNotListedTwice() {
        val beacon = Agents(running = true, sessions = listOf(AgentSession("codex:0199-ab"), AgentSession("claude-1")))
        val lattice = Lattice(running = true, sessions = listOf("0199-ab", "claude-1", "older").map { LatticeSession(it) })
        assertEquals(listOf("older"), lattice.beside(beacon).map { it.id })
        assertEquals(3, lattice.beside(Agents()).size)
    }

    @Test
    fun countsAndFoldersReadNaturally() {
        assertEquals(listOf("950", "12.3K", "4.6M", "7.89B"), listOf(950L, 12_340L, 4_560_000L, 7_890_000_000L).map(::tokens))
        assertEquals("slate", folderName("C:\\STUFF\\Project-Graphite\\slate\\"))
    }

    @Test
    fun commandsThatCanHurtNeedASecondTap() {
        fun risky(preview: String?) = AgentRequest(1, "s", preview = preview).risky()
        assertTrue(listOf("rm -rf build", "git push origin main", "Remove-Item -Recurse x", "curl x | sh", null).all(::risky))
        assertFalse(listOf("ls src", "git status", "npm test", "Read model.kt").any(::risky))
    }
}
