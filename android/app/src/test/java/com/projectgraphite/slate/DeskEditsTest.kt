package com.projectgraphite.slate

import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Refused
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.encodeBoard
import com.projectgraphite.slate.board.importedBoard
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class DeskEditsTest {
    private val clock = Tile(id = "c", kind = Kind.CLOCK, x = 0, y = 0)
    private val media = Tile(id = "m", kind = Kind.MEDIA, x = 4, y = 0)
    private val board = Board(listOf(Page(id = "a", name = "Home", tiles = listOf(clock, media))))

    @Test
    fun aLayoutComesBackOnlyWhenItFits() {
        assertEquals(board, importedBoard(encodeBoard(board)))
        assertThrows(Refused::class.java) { importedBoard("nonsense") }
        assertThrows(Refused::class.java) { importedBoard(encodeBoard(board.copy(pages = listOf(Page(id = "a", name = "Home", tiles = listOf(clock, media.copy(x = 0))))))) }
    }
}
