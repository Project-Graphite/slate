package com.projectgraphite.slate

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.unit.IntSize
import com.projectgraphite.slate.board.Side
import com.projectgraphite.slate.ui.Called
import com.projectgraphite.slate.ui.dockTurns
import com.projectgraphite.slate.ui.edgeHolds
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DockRestTest {
    private fun turns(after: Int = 5, shown: Boolean = true, kept: Boolean = false, held: Boolean = false, called: Called = Called.NO) = dockTurns(after, shown, kept, held, called)

    @Test
    fun theDockStaysUnlessItIsToldToLeave() {
        assertNull(turns(after = 0))
        assertEquals(0L, turns(after = 0, shown = false))
        assertEquals(5_000L, turns())
        assertEquals(10_000L, turns(after = 10))
    }

    @Test
    fun itNeverMovesUnderAFinger() {
        listOf(true, false).forEach { shown -> Called.entries.forEach { assertNull(turns(shown = shown, held = true, called = it)) } }
    }

    @Test
    fun itStaysWhileAPageIsArranged() {
        assertNull(turns(kept = true))
        assertEquals(0L, turns(shown = false, kept = true, held = true))
    }

    @Test
    fun aTouchBringsItBackOnceTheFingerIsAway() {
        assertNull(turns(shown = false))
        assertTrue(turns(shown = false, called = Called.SOON)!! > 0)
        assertEquals(0L, turns(shown = false, called = Called.NOW))
    }

    @Test
    fun everyDockHasItsOwnEdge() {
        val size = IntSize(1_000, 600)
        fun at(x: Float, y: Float) = Side.entries.filter { it.edgeHolds(Offset(x, y), size, 40f) }.toSet()
        assertEquals(emptySet<Side>(), at(500f, 300f))
        assertEquals(setOf(Side.TOP), at(500f, 10f))
        assertEquals(setOf(Side.LEFT), at(10f, 300f))
        assertEquals(setOf(Side.RIGHT), at(990f, 300f))
        assertEquals(setOf(Side.BOTTOM, Side.FLOATING, Side.HIDDEN), at(500f, 590f))
    }
}
