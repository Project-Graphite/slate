package com.projectgraphite.slate

import com.projectgraphite.slate.link.AgentSession
import com.projectgraphite.slate.link.Agents
import com.projectgraphite.slate.link.Lattice
import com.projectgraphite.slate.link.LatticeSession
import com.projectgraphite.slate.link.LimitWindow
import com.projectgraphite.slate.link.OwnSession
import com.projectgraphite.slate.link.OwnSessions
import com.projectgraphite.slate.link.Plan
import com.projectgraphite.slate.widgets.Standing
import com.projectgraphite.slate.widgets.agentRows
import com.projectgraphite.slate.widgets.allPlans
import com.projectgraphite.slate.widgets.runsOut
import com.projectgraphite.slate.widgets.spanMinutes
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Test

class AgentFeatureTest {
    @Test
    fun sessionsAreGroupedByWhatNeedsYouAndOldOnesDropOut() {
        val hour = 3_600_000L
        val agents = Agents(
            running = true,
            sessions = listOf(
                AgentSession("a", provider = "claude", state = "working", at = 0),
                AgentSession("b", provider = "claude", state = "needs_permission", at = 0),
                AgentSession("c", provider = "codex", state = "done", at = 30 * hour),
                AgentSession("d", provider = "claude", state = "idle", at = 0),
            ),
            hidden = listOf(AgentSession("e")),
        )
        val lattice = Lattice(running = true, sessions = listOf("a", "e", "past").map { LatticeSession(it, agent = "claude", at = 30 * hour) })
        val groups = agentRows(agents, lattice, "all", 24, 31 * hour)
        assertEquals(listOf(Standing.NEEDS, Standing.WORKING, Standing.FINISHED, Standing.EARLIER), groups.keys.toList())
        assertEquals(listOf("past"), groups.getValue(Standing.EARLIER).map { it.id })
        assertEquals(listOf("c"), agentRows(agents, null, "codex", 24, 31 * hour).values.flatten().map { it.id })
    }

    @Test
    fun aSessionSlateReadsItselfIsNeverShownBesideBeaconOrALiveLatticeOne() {
        val agents = Agents(sessions = listOf(AgentSession("a", state = "working", at = 9)))
        val lattice = Lattice(running = true, sessions = listOf(LatticeSession("b", state = "Working", at = 9), LatticeSession("c", at = 9)))
        val own = OwnSessions(listOf("a", "b", "c", "d").map { OwnSession("claude:$it", "claude", state = "waiting", at = 9) })
        val rows = agentRows(agents, lattice, "all", 24, 10, own).values.flatten().map { it.id }
        assertEquals(listOf("a", "b", "claude:c", "claude:d"), rows.sorted())
        assertEquals(listOf("claude:c", "claude:d"), agentRows(agents, lattice, "claude", 24, 10, own).getValue(Standing.NEEDS).map { it.id }.sorted())
    }

    @Test
    fun aPlanRunsOutOnlyWhenThePaceOutrunsTheReset() {
        val window = { used: Double -> LimitWindow("5 hours", used, JsonPrimitive(18_000_000L), 300) }
        assertEquals(12_000_000L, window(75.0).runsOut(9_000_000L))
        assertEquals(null, window(40.0).runsOut(9_000_000L))
        assertEquals(null, window(0.0).runsOut(9_000_000L))
        assertEquals(10_080L, LimitWindow("Week", 1.0).spanMinutes())
        assertEquals(300L, LimitWindow("5 hours, Gemini", 1.0).spanMinutes())
    }

    @Test
    fun otherClaudeAccountsComeFromLattice() {
        val lattice = Lattice(limits = listOf(Plan("Claude Code"), Plan("Claude Code, Work"), Plan("Codex")))
        assertEquals(listOf("Claude", "Claude, Work", "Codex"), allPlans(listOf(Plan("Codex"), Plan("Claude")), lattice, "all")?.map { it.name })
        assertEquals(listOf("Codex"), allPlans(listOf(Plan("Codex"), Plan("Claude")), lattice, "codex")?.map { it.name })
    }
}
