package com.projectgraphite.slate

import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Refused
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.apply
import com.projectgraphite.slate.board.encodeBoard
import com.projectgraphite.slate.board.importedBoard
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class DeskEditsTest {
    private val clock = Tile(id = "c", kind = Kind.CLOCK, x = 0, y = 0)
    private val media = Tile(id = "m", kind = Kind.MEDIA, x = 4, y = 0)
    private val board = Board(listOf(Page(id = "a", name = "Home", tiles = listOf(clock, media))))

    private fun Board.after(op: String) = apply(Json.parseToJsonElement(op).jsonObject)

    private fun Board.tile(id: String) = pages.flatMap { it.tiles }.first { it.id == id }

    @Test
    fun anEditFollowsTheEditorsRules() {
        assertEquals(6, board.after("""{"op":"move","page":"a","tile":"c","x":0,"y":4}""").tile("c").y + 2)
        assertThrows(Refused::class.java) { board.after("""{"op":"move","page":"a","tile":"c","x":11,"y":0}""") }
        assertThrows(Refused::class.java) { board.after("""{"op":"resize","page":"a","tile":"c","w":5,"h":3}""") }
        assertThrows(Refused::class.java) { board.after("""{"op":"page.delete","page":"a"}""") }
        assertThrows(Refused::class.java) { board.after("""{"op":"option","tile":"c","key":"seconds","value":"maybe"}""") }
        assertThrows(Refused::class.java) { board.after("""{"op":"setting","key":"nothing","value":"true"}""") }
    }

    @Test
    fun choicesAndKeysAreKept() {
        assertEquals("yes", board.after("""{"op":"option","tile":"c","key":"seconds","value":"yes"}""").tile("c").options["seconds"])
        assertEquals(false, board.after("""{"op":"setting","key":"black","value":"false"}""").preferences.black)
        val locked = board.copy(preferences = board.preferences.copy(kiosk = true))
        assertEquals(false, locked.after("""{"op":"setting","key":"kiosk","value":"false"}""").preferences.kiosk)
        val keys = board.after("""{"op":"add","page":"a","kind":"KEYS"}""")
        val tile = keys.pages.first().tiles.first { it.kind == Kind.KEYS }
        val added = keys.after("""{"op":"key.put","tile":"${tile.id}","key":{"label":"Mic","action":{"type":"keys","keys":"f9"}}}""")
        assertEquals("Mic", added.tile(tile.id).keys.single().label)
    }

    @Test
    fun aDuplicatedPageSharesNoIds() {
        val pages = board.after("""{"op":"page.duplicate","page":"a"}""").pages
        assertEquals("Home copy", pages[1].name)
        assertEquals(6, (pages.map { it.id } + pages.flatMap { page -> page.tiles.map { it.id } }).toSet().size)
    }

    @Test
    fun aLayoutComesBackOnlyWhenItFits() {
        assertEquals(board, importedBoard(encodeBoard(board)))
        assertThrows(Refused::class.java) { importedBoard("nonsense") }
        assertThrows(Refused::class.java) { importedBoard(encodeBoard(board.copy(pages = listOf(Page(id = "a", name = "Home", tiles = listOf(clock, media.copy(x = 0))))))) }
    }
}
