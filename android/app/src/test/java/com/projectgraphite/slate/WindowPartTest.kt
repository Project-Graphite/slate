package com.projectgraphite.slate

import com.projectgraphite.slate.board.Cut
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.WindowPin
import com.projectgraphite.slate.board.cellsFor
import com.projectgraphite.slate.board.drawnCut
import com.projectgraphite.slate.board.pin
import com.projectgraphite.slate.board.pinning
import com.projectgraphite.slate.library.PartSeen
import com.projectgraphite.slate.library.PartState
import com.projectgraphite.slate.library.packet
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test
import java.io.DataInputStream
import java.io.IOException

class WindowPartTest {
    private fun Cut.near(left: Float, top: Float, right: Float, bottom: Float) =
        assertArrayEquals(floatArrayOf(left, top, right, bottom), floatArrayOf(this.left, this.top, this.right, this.bottom), 0.0001f)

    private fun Cut.dragged(x: Float, y: Float, byX: Float, byY: Float) = grip(x, y, 0.05f, 0.05f)!!.let { pulled(it, byX, byY, 0.1f, 0.1f) }

    @Test
    fun aPinIsKeptInTheWidget() {
        val tile = Tile(kind = Kind.WINDOW_PART, x = 0, y = 0)
        assertNull(tile.pin)
        val pin = WindowPin("Terminal", "build “main”", 4_294_967_299, true, Cut(0.5f, 0f, 1f, 0.25f).part(1_280f, 720f))
        assertEquals(listOf(640f, 0f, 1_280f, 180f, 1_280f, 720f), pin.part)
        assertEquals(pin, tile.pinning(pin).pin)
    }

    @Test
    fun theFrameOfTheWholeWindowIsDrawnAnewFromInsideAndPulledInAtItsEdges() {
        assertNull(Cut().grip(0.5f, 0.5f, 0.05f, 0.05f))
        Cut().dragged(1f, 1f, -0.4f, -0.3f).near(0f, 0f, 0.6f, 0.7f)
        Cut().dragged(0f, 0.5f, 0.2f, 0.4f).near(0.2f, 0f, 1f, 1f)
    }

    @Test
    fun aFrameIsMovedFromInsideAndStaysOnTheWindow() {
        val cut = Cut(0.2f, 0.2f, 0.6f, 0.6f)
        cut.dragged(0.4f, 0.4f, 0.1f, -0.1f).near(0.3f, 0.1f, 0.7f, 0.5f)
        cut.dragged(0.4f, 0.4f, 0.9f, -0.9f).near(0.6f, 0f, 1f, 0.4f)
        assertNull(cut.grip(0.8f, 0.4f, 0.05f, 0.05f))
    }

    @Test
    fun aFrameNeverGetsTooSmallToHold() {
        val cut = Cut(0.2f, 0.2f, 0.6f, 0.6f)
        cut.dragged(0.6f, 0.6f, -0.9f, -0.9f).near(0.2f, 0.2f, 0.3f, 0.3f)
        cut.dragged(0.2f, 0.4f, 0.9f, 0f).near(0.5f, 0.2f, 0.6f, 0.6f)
        Cut(0.2f, 0.2f, 0.3f, 0.3f).dragged(0.25f, 0.25f, 0.1f, 0.1f).near(0.3f, 0.3f, 0.4f, 0.4f)
    }

    @Test
    fun aNewFrameGoesFromTheFirstTouchToTheLast() {
        drawnCut(0.7f, 0.8f, 0.3f, 0.2f, 0.1f, 0.1f).near(0.3f, 0.2f, 0.7f, 0.8f)
        drawnCut(0.98f, 0.5f, 1.4f, 0.52f, 0.1f, 0.1f).near(0.9f, 0.5f, 1f, 0.6f)
        drawnCut(-0.02f, 0.5f, 0.4f, 1.2f, 0.1f, 0.1f).near(0f, 0.5f, 0.4f, 1f)
    }

    @Test
    fun aNewWidgetTakesTheShapeOfItsPart() {
        assertEquals(6 to 4, cellsFor(16 / 9f, 1.2f))
        val (barWide, barHigh) = cellsFor(12f, 1.2f)
        assertEquals(1, barHigh)
        assertEquals(true, barWide >= 8)
        val (chatWide, chatHigh) = cellsFor(0.5f, 1.2f)
        assertEquals(true, chatHigh > chatWide * 2)
    }

    @Test
    fun whatThePcSaysTakesThePictureAway() {
        val note = { text: String -> PartSeen(PartState.LIVE, 7).after(text.toByteArray()) }
        assertEquals(PartSeen(PartState.GONE), note("""{"state":"gone","window":null}"""))
        assertEquals(PartSeen(PartState.MINIMISED, 9), note("""{"state":"minimised","window":9}"""))
        assertEquals(PartSeen(PartState.PROTECTED, 9), note("""{"state":"protected","window":9}"""))
        assertEquals(PartSeen(PartState.FAILED, 9), note("""{"state":"failed","window":9}"""))
        assertEquals(PartSeen(PartState.LIVE, 7), note(""))
    }

    @Test
    fun packetsComeOneAfterTheOther() {
        val input = DataInputStream(byteArrayOf(0, 0, 0, 2, 5, 6, 0, 0, 0, 0, 0, 0, 0, 1, 7, -1, 0, 0, 0).inputStream())
        assertArrayEquals(byteArrayOf(5, 6), input.packet())
        assertArrayEquals(byteArrayOf(), input.packet())
        assertArrayEquals(byteArrayOf(7), input.packet())
        assertThrows(IOException::class.java) { input.packet() }
    }
}
