package com.projectgraphite.slate

import com.projectgraphite.slate.tools.Finger
import com.projectgraphite.slate.tools.Pad
import com.projectgraphite.slate.tools.PadSetup
import com.projectgraphite.slate.tools.Stroke
import com.projectgraphite.slate.tools.Typed
import com.projectgraphite.slate.tools.merged
import com.projectgraphite.slate.tools.typed
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PadTest {
    private val pad = Pad(slop = 8f)

    private fun touch(time: Long, vararg at: Pair<Float, Float>) = pad.update(at.mapIndexed { index, (x, y) -> Finger(index.toLong(), x, y) }, time)

    @Test
    fun tapsAreClicksByTheNumberOfFingers() {
        listOf("left", "right", "middle").forEachIndexed { index, button ->
            val fingers = Array(index + 1) { 10f * it to 10f }
            assertEquals(emptyList<Stroke>(), touch(0, *fingers))
            assertEquals(listOf(Stroke.Click(button)), touch(90))
        }
    }

    @Test
    fun tapToClickCanBeOff() {
        pad.setup = PadSetup(taps = false)
        touch(0, 5f to 5f)
        assertEquals(emptyList<Stroke>(), touch(80))
    }

    @Test
    fun oneFingerMovesFasterWhenQuicker() {
        touch(0, 0f to 0f)
        val slow = touch(400, 20f to 0f).filterIsInstance<Stroke.Move>().single().dx
        touch(500)
        touch(1000, 0f to 0f)
        val fast = touch(1010, 20f to 0f).filterIsInstance<Stroke.Move>().single().dx
        assertTrue(slow in 20..22)
        assertTrue(fast > slow * 2)
        assertEquals(emptyList<Stroke>(), touch(1020))
    }

    @Test
    fun holdThenMoveDrags() {
        touch(0, 0f to 0f)
        assertTrue(pad.hold())
        val moved = touch(380, 30f to 0f)
        assertEquals(Stroke.Button("left", true), moved.first())
        assertTrue(moved[1] is Stroke.Move)
        assertEquals(listOf(Stroke.Button("left", false)), touch(500))
    }

    @Test
    fun twoFingersScrollEitherWay() {
        touch(0, 0f to 0f, 40f to 0f)
        val natural = touch(20, 0f to 20f, 40f to 20f).single() as Stroke.Scroll
        assertEquals(Stroke.Scroll(0, 60), natural)
        assertEquals(emptyList<Stroke>(), touch(40))
        pad.setup = PadSetup(natural = false)
        touch(100, 0f to 0f, 40f to 0f)
        assertEquals(Stroke.Scroll(0, -60), touch(120, 0f to 20f, 40f to 20f).single())
    }

    @Test
    fun spreadingZooms() {
        touch(0, 100f to 0f, 200f to 0f)
        assertEquals(listOf(Stroke.Zoom(120)), touch(20, 70f to 0f, 230f to 0f))
        assertEquals(emptyList<Stroke>(), touch(40))
    }

    @Test
    fun threeFingersSwipeOnce() {
        val at = { dx: Float, dy: Float -> arrayOf(0f + dx to dy, 30f + dx to dy, 60f + dx to dy) }
        touch(0, *at(0f, 0f))
        assertEquals(listOf(Stroke.Press("win+tab")), touch(50, *at(0f, -100f)))
        assertEquals(emptyList<Stroke>(), touch(60, *at(0f, -200f)))
        touch(70)
        touch(100, *at(0f, 0f))
        assertEquals(listOf(Stroke.Press("ctrl+win+right")), touch(150, *at(-100f, 0f)))
    }

    @Test
    fun liftingOneFingerAfterAScrollDoesNotMoveThePointer() {
        touch(0, 0f to 0f, 40f to 0f)
        touch(20, 0f to 20f, 40f to 20f)
        assertEquals(emptyList<Stroke>(), touch(40, 0f to 60f))
        assertEquals(emptyList<Stroke>(), touch(60, 0f to 90f))
    }

    @Test
    fun waitingMovesAddUpWithoutJumpingAClick() {
        val click = Stroke.Click("left")
        assertEquals(
            listOf(Stroke.Move(3, 1), click, Stroke.Move(1, 1)),
            merged(listOf(Stroke.Move(1, 0), Stroke.Move(2, 1), click, Stroke.Move(1, 1))),
        )
    }

    @Test
    fun typingSendsOnlyWhatChanged() {
        assertEquals(Typed(0, "c"), typed("  ab", "  abc"))
        assertEquals(Typed(1, ""), typed("  ab", "  a"))
        assertEquals(Typed(2, "he"), typed("  teh", "  the"))
        assertEquals(Typed(1, "😁"), typed("  😀", "  😁"))
    }
}
