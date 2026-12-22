package com.projectgraphite.slate

import com.projectgraphite.slate.link.Lattice
import com.projectgraphite.slate.link.LimitWindow
import com.projectgraphite.slate.link.Plan
import com.projectgraphite.slate.widgets.allPlans
import com.projectgraphite.slate.widgets.elapsed
import com.projectgraphite.slate.widgets.page
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Test

class LimitsTest {
    private val week = LimitWindow("Week", 10.0, JsonPrimitive(600_000_000L), 10_080)

    @Test
    fun providersAreChosenByIdAndLatticeAddsNothingTwice() {
        val own = listOf(Plan("Z.ai", id = "zai"), Plan("Claude", listOf(week), id = "claude"), Plan("Claude, Work", id = "claude@ab"))
        val lattice = Lattice(running = true, limits = listOf(Plan("Claude Code, Work"), Plan("Claude Code, Home", listOf(week)), Plan("Claude Code, Other")))
        assertEquals(listOf("Z.ai"), allPlans(own, lattice, "zai")?.map { it.name })
        assertEquals(listOf("Claude", "Claude, Work", "Claude, Other"), allPlans(own, lattice, "claude")?.map { it.name })
        assertEquals(listOf("Z.ai"), allPlans(own, null, "claude", "zai")?.map { it.name })
    }

    @Test
    fun cardsTurnAroundAndThePaceMarkerFollowsTheClock() {
        assertEquals(listOf(3, 1), page(listOf(1, 2, 3), 2, 5))
        assertEquals(listOf(1, 2, 3), page(listOf(1, 2, 3), 0, 5))
        assertEquals(0.5f, week.elapsed(600_000_000L - 10_080 * 30_000L))
        assertEquals(null, week.elapsed(700_000_000L))
    }
}
