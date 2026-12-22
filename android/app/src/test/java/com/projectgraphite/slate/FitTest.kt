package com.projectgraphite.slate

import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.apply
import com.projectgraphite.slate.board.arrange
import com.projectgraphite.slate.board.columnsFor
import com.projectgraphite.slate.board.defaultBoard
import com.projectgraphite.slate.board.duplicate
import com.projectgraphite.slate.board.fitted
import com.projectgraphite.slate.board.keep
import com.projectgraphite.slate.board.rowHeight
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class FitTest {
    private val pages = defaultBoard().pages + defaultBoard(phone = true).pages
    private val areas = listOf(292 to 552, 364 to 762, 822 to 304, 334 to 316, 572 to 600, 854 to 1016, 932 to 512, 1305 to 712, 772 to 1245, 2400 to 1000, 700 to 700)

    @Test
    fun everyPageFitsEveryWindow() {
        for ((width, height) in areas) for (page in pages) {
            val at = "${page.name} ${page.columns}x${page.rows} in ${width}x$height"
            val arrangement = page.arrange(page.columnsFor(width.toFloat(), height.toFloat()))
            assertEquals(at, page.tiles.map { it.id }.toSet(), arrangement.tiles.map { it.tile.id }.toSet())
            val cells = arrangement.tiles.flatMap { placed -> (placed.x until placed.x + placed.w).flatMap { x -> (placed.y until placed.y + placed.h).map { x to it } } }
            assertEquals("$at overlaps", cells.size, cells.toSet().size)
            assertTrue("$at is outside", cells.all { it.first in 0 until arrangement.columns && it.second in 0 until arrangement.rows })
            assertTrue("$at is too small", arrangement.tiles.all { it.w >= it.tile.kind.minWidth.coerceAtMost(arrangement.columns) && it.h >= it.tile.kind.minHeight })
            assertTrue("$at has narrow cells", width.toFloat() / arrangement.columns >= 52f)
            assertTrue("$at has low cells", page.rowHeight(arrangement, height.toFloat(), 10f) >= 48f)
        }
    }

    @Test
    fun aLargeTabletShowsPagesAsBefore() {
        for (page in defaultBoard().pages) {
            assertEquals(12, page.columnsFor(1305f, 712f))
            assertEquals(6, page.columnsFor(772f, 1245f))
            assertEquals(90.25f, page.rowHeight(page.arrange(12), 712f, 10f))
        }
    }

    @Test
    fun aPhoneLayoutIsItsOwnAndOpensWider() {
        for (page in defaultBoard(phone = true).pages) {
            assertEquals(4, page.columnsFor(332f, 700f))
            assertEquals(8, page.columnsFor(1305f, 712f))
        }
    }

    @Test
    fun editingAnotherSizeLeavesTheSavedPageAlone() {
        val page = defaultBoard().pages.first()
        val narrow = page.fitted(4)
        val first = narrow.tiles.first()
        val edited = page.keep(narrow.with(first.copy(y = narrow.rows, h = first.kind.minHeight)).copy(rows = narrow.rows + first.kind.minHeight))
        assertEquals(page.tiles, edited.tiles)
        assertEquals(narrow.rows, edited.fitted(4).tiles.first { it.id == first.id }.y)
        assertEquals(page.tiles.size, edited.duplicate("copy").fitted.getValue(4).size)
    }

    @Test
    fun theWindowResizesAWidgetOnAnotherSize() {
        val page = Page(id = "p", name = "p", tiles = defaultBoard().pages.first().tiles.take(2))
        val board = Board(listOf(page))
        val a = page.fitted(4).tiles.first()
        val moved = board.apply(Json.parseToJsonElement("""{"op":"resize","page":"p","tile":"${a.id}","columns":4,"w":2,"h":${a.h}}""").jsonObject)
        assertEquals(page.tiles, moved.pages.single().tiles)
        assertEquals(2, moved.pages.single().fitted.getValue(4).first { it.id == a.id }.w)
    }
}
