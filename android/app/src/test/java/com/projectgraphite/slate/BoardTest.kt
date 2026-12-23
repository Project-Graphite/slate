package com.projectgraphite.slate

import com.projectgraphite.slate.board.COLUMNS
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.ROWS
import com.projectgraphite.slate.board.Reading
import com.projectgraphite.slate.board.ScreenOff
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.arrange
import com.projectgraphite.slate.board.decodeBoard
import com.projectgraphite.slate.board.defaultBoard
import com.projectgraphite.slate.board.encodeBoard
import com.projectgraphite.slate.board.glance
import com.projectgraphite.slate.board.plan
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.widgets.columnsFor
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class BoardTest {
    private val left = Tile(id = "left", kind = Kind.CLOCK, x = 0, y = 0, w = 4, h = 3)
    private val right = Tile(id = "right", kind = Kind.WEATHER, x = 4, y = 0, w = 4, h = 3)
    private val page = Page(name = "Test", tiles = listOf(left, right))

    @Test
    fun everyDefaultTileFitsItsPage() = defaultBoard().pages.forEach { page ->
        page.tiles.forEach { assertTrue("${page.name}: ${it.kind}", page.accepts(it)) }
    }

    @Test
    fun aBoardSurvivesBeingSaved() = defaultBoard().let { assertEquals(it, decodeBoard(encodeBoard(it))) }

    @Test
    fun aSavedDownloadTileIsNowTheNetworkOne() {
        val saved = """{"pages":[{"id":"p","name":"Home","tiles":[{"id":"t","kind":"STAT","x":0,"y":0,"reading":"DOWN"}]}]}"""
        assertEquals(Reading.NETWORK, decodeBoard(saved).pages.single().tiles.single().reading)
    }

    @Test
    fun aDeviceThatSleptWithThePcStillDoes() {
        val preferences = decodeBoard("""{"pages":[],"preferences":{"sleepWithPc":true}}""").preferences
        assertEquals(ScreenOff.LOCKS, preferences.screenOff)
        assertFalse(preferences.sleepWithPc)
    }

    @Test
    fun aTileDroppedOnAnotherTradesPlaces() {
        val swapped = page.move(left, 4, 0)!!
        assertEquals(4, swapped.tiles.first { it.id == "left" }.x)
        assertEquals(0, swapped.tiles.first { it.id == "right" }.x)
    }

    @Test
    fun aTileCannotLeaveThePageOrCoverHalfOfAnother() {
        assertNull(page.move(left, -1, 0))
        assertNull(page.move(left, COLUMNS - 2, 0))
        assertNull(page.move(left, 2, 0))
    }

    @Test
    fun aNewWidgetTakesFreeRoomAndShrinksToFit() {
        assertEquals(8, page.roomFor(Kind.CLOCK)!!.x)
        val full = Page(name = "Full", tiles = listOf(Tile(kind = Kind.KEYS, x = 0, y = 0, w = COLUMNS - 3, h = ROWS)))
        assertEquals(3, full.roomFor(Kind.PROCESSES)!!.w)
        assertNull(full.roomFor(Kind.SONAR))
    }

    @Test
    fun portraitFillsThePageWithEveryTile() = defaultBoard().pages.forEach { page ->
        val arrangement = page.arrange(page.columns / 2)
        assertEquals(page.tiles.size, arrangement.tiles.size)
        val cells = arrangement.tiles.flatMap { placed -> (placed.x until placed.x + placed.w).flatMap { x -> (placed.y until placed.y + placed.h).map { x to it } } }
        assertEquals(cells.size, cells.toSet().size)
        assertTrue(cells.all { it.first < arrangement.columns })
        assertEquals("${page.name} has gaps", arrangement.columns * arrangement.rows, cells.size)
    }

    @Test
    fun onlyTheVisiblePageIsWatchedAndMetersStopWhenSlow() {
        val topics = Topics()
        val mixer = listOf(Tile(kind = Kind.MIXER, x = 0, y = 0))
        assertEquals(setOf("pc", "batteries", "audio", "peaks"), topics.plan(mixer, slow = false).keys)
        assertFalse("peaks" in topics.plan(mixer, slow = true))
        assertEquals(setOf("pc", "batteries"), topics.plan(listOf(left), slow = false).keys)
        val deck = defaultBoard().pages.first { it.name == "Deck" }.tiles
        assertEquals(setOf("pc", "batteries", "audio", "sonar", "media", "capture"), topics.plan(deck, slow = false).keys)
    }

    @Test
    fun theAlwaysOnDisplayAsksForLessThanAnyPage() {
        val glance = Topics().glance()
        assertEquals(setOf("pc", "media", "agents", "batteries", "weather", "calendar"), glance.keys)
        assertTrue(glance.values.all { it >= 3_000 })
    }

    @Test
    fun keysFillWideAndTallTiles() {
        assertEquals(6, columnsFor(24, 1240f, 700f))
        assertEquals(1, columnsFor(4, 100f, 600f))
    }
}
