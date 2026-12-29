package com.projectgraphite.slate

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import com.projectgraphite.slate.board.Side
import com.projectgraphite.slate.board.decodeBoard
import com.projectgraphite.slate.board.placed
import com.projectgraphite.slate.ui.Order
import com.projectgraphite.slate.ui.keptApart
import com.projectgraphite.slate.ui.landing
import com.projectgraphite.slate.ui.nearestOf
import com.projectgraphite.slate.ui.nightMinutes
import com.projectgraphite.slate.ui.nightStep
import com.projectgraphite.slate.ui.shifted
import com.projectgraphite.slate.ui.sideAt
import com.projectgraphite.slate.ui.slotAt
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class OrderTest {
    @Test
    fun `a dragged row lands once its middle is past the middle of the next`() {
        val rows = listOf(100, 100, 40)
        assertEquals(0, landing(rows, 10f, 0, 100f))
        assertEquals(1, landing(rows, 10f, 0, 120f))
        assertEquals(2, landing(rows, 10f, 0, 900f))
        assertEquals(1, landing(rows, 10f, 2, -90f))
        assertEquals(0, landing(rows, 10f, 2, -900f))
    }

    @Test
    fun `the others make room for a dragged row and it lets go where they did`() {
        val order = Order(3, 10f)
        listOf(100, 100, 40).forEachIndexed(order::measured)
        order.take(0)
        order.pull(900f)
        assertEquals(listOf(900f, -110f, -110f), List(3, order::shift))
        assertEquals(2, order.drop())
        assertEquals(listOf(160f, -110f, -110f), List(3, order::shift))
        order.reset()
        assertEquals(listOf(0f, 0f, 0f), List(3, order::shift))
        order.take(1)
        order.pull(5f)
        assertEquals(1, order.drop())
        assertNull(order.from)
    }

    @Test
    fun `a page takes its place among those in the dock`() {
        val board = decodeBoard("""{"pages":[{"id":"a","name":"A"},{"id":"b","name":"B"},{"id":"c","name":"C"},{"id":"d","name":"D"}],"preferences":{"homePage":"a","dropPage":"b"}}""")
        fun order(id: String, at: Int) = board.placed(id, at).pages.filter { it.id != "b" }.joinToString("") { it.id }
        assertEquals("dac", order("d", 0))
        assertEquals("cad", order("a", 1))
        assertEquals("cda", order("a", 2))
        assertEquals("acd", order("a", 0))
    }

    @Test
    fun `a page in the grid goes to the slot under it`() {
        val step = Offset(100f, 80f)
        assertEquals(0, slotAt(-30f, -30f, 3, step, 6))
        assertEquals(2, slotAt(500f, 10f, 3, step, 6))
        assertEquals(4, slotAt(150f, 90f, 3, step, 6))
        assertEquals(6, slotAt(290f, 900f, 3, step, 6))
        assertEquals(listOf("b", "c", "a"), listOf("a", "b", "c").shifted(0, 2))
        assertEquals(listOf("c", "a", "b"), listOf("a", "b", "c").shifted(2, 0))
    }

    @Test
    fun `the dock goes to the edge it is let go at, floats in the middle and hides off the page`() {
        assertEquals(Side.LEFT, sideAt(0.05f, 0.5f))
        assertEquals(Side.RIGHT, sideAt(0.95f, 0.5f))
        assertEquals(Side.TOP, sideAt(0.5f, 0.05f))
        assertEquals(Side.BOTTOM, sideAt(0.5f, 0.95f))
        assertEquals(Side.FLOATING, sideAt(0.5f, 0.5f))
        assertEquals(Side.HIDDEN, sideAt(0.5f, 1.3f))
        assertEquals(Side.HIDDEN, sideAt(-0.3f, 0.5f))
    }

    @Test
    fun `the night runs from noon to noon in quarters and its ends never cross`() {
        assertEquals(0, nightStep(12 * 60))
        assertEquals(95, nightStep(11 * 60 + 45))
        assertEquals(48, nightStep(0))
        (0 until 24 * 60 step 15).forEach { assertEquals(it, nightMinutes(nightStep(it))) }
        assertEquals(59, keptApart(80, 40, 60))
        assertEquals(41, keptApart(10, 60, 40))
        assertEquals(0, keptApart(-4, 40, 60))
        assertEquals(95, keptApart(120, 60, 40))
    }

    @Test
    fun `a touch means the nearest part within reach`() {
        val parts = mapOf("music" to Rect(0f, 0f, 100f, 50f), "clock" to Rect(200f, 0f, 400f, 200f))
        assertEquals("music", nearestOf(parts, Offset(120f, 20f), 40f))
        assertEquals("clock", nearestOf(parts, Offset(180f, 20f), 40f))
        assertEquals("clock", nearestOf(parts, Offset(300f, 100f), 40f))
        assertNull(nearestOf(parts, Offset(50f, 300f), 40f))
    }
}
