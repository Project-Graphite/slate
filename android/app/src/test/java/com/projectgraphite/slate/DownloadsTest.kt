package com.projectgraphite.slate

import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Sign
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.Use
import com.projectgraphite.slate.board.candidates
import com.projectgraphite.slate.board.deciding
import com.projectgraphite.slate.board.signals
import com.projectgraphite.slate.link.Download
import com.projectgraphite.slate.link.Downloads
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.widgets.amount
import com.projectgraphite.slate.widgets.icon
import com.projectgraphite.slate.widgets.left
import com.projectgraphite.slate.widgets.title
import com.projectgraphite.slate.widgets.total
import com.projectgraphite.slate.widgets.words
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DownloadsTest {
    private val topics = Topics()

    private fun said(value: String) = topics.accept("downloads", Json.parseToJsonElement(value))

    private fun game(stage: String = "downloading", have: Long = 12_700_000_000, full: Long = 21_700_000_000, left: Long? = 600) =
        Download("steam:1", "Rose Garden", "Steam", stage, game = true, have = have, full = full, speed = 40_000_000, left = left)

    private fun file(name: String = "film.mkv", stage: String = "downloading") = Download("file:1", name, "Google Chrome", stage, have = 312_000_000, speed = 9_000_000)

    @Test
    fun everyStageHasItsOwnWords() {
        val stages = listOf("downloading", "installing", "verifying", "preparing", "still", "waiting", "paused", "failed", "done")
        assertEquals(stages.size, stages.map { game(it).words() }.toSet().size)
        assertEquals(listOf("Paused in Steam", "Paused"), listOf(game("paused").words(), game("paused").words(brief = true)))
        assertEquals("Paused", Download("store:1", from = "Microsoft Store", stage = "paused", pauses = false).words())
        assertEquals("Stopped in Google Chrome", file(stage = "failed").words())
        assertEquals("The disk is full", game("failed").copy(why = "The disk is full").words())
        assertEquals(listOf("Ready to play", "Downloaded", "Installed"), listOf(game("done"), file(stage = "done"), Download("store:1", stage = "done")).map { it.words() })
    }

    @Test
    fun aFileOfUnknownSizeShowsOnlyWhatHasCome() {
        assertNull(file().fraction)
        assertEquals("312 MB", file().amount())
        assertEquals("12.7 of 21.7 GB", game().amount())
        assertEquals("900 MB of 21.7 GB", game(have = 900_000_000).amount())
        assertEquals("21.7 GB", game("done").amount())
        assertNull(game("verifying", 0, 0).amount())
        assertEquals("Unnamed file", file("").title)
    }

    @Test
    fun theTotalCountsOnlyWhatMovesAndNeverGuesses() {
        val two = Downloads(items = listOf(game(), game(have = 0, left = 1_200), game("paused"), game("done"))).total()
        assertEquals("2 downloads", two.name)
        assertEquals(listOf(12_700_000_000L, 43_400_000_000L, 80_000_000L, 1_200L), listOf(two.have, two.full, two.speed, two.left))
        val mixed = Downloads(items = listOf(game(), file())).total()
        assertNull(mixed.fraction)
        assertNull(mixed.left)
        assertEquals("13.0 GB", mixed.amount())
    }

    @Test
    fun timeLeftIsCalm() {
        assertEquals(listOf("Under a minute", "1 min", "4 min", "1 h 20 min"), listOf(20L, 60L, 225L, 4_800L).map(::left))
    }

    @Test
    fun aFileIsKnownByItsKind() {
        assertEquals(listOf("windows", "folder", "play", "note", "download", "game"), listOf(file("setup.exe"), file("a.ZIP"), file(), file("bill.pdf"), file("bill"), game()).map { it.icon() })
    }

    @Test
    fun itIsInUseOnlyWhileSomethingComesIn() {
        val board = Board(listOf(Page(name = "Home", tiles = listOf(Tile(id = "mine", kind = Kind.DOWNLOADS, x = 0, y = 0)))))
        fun shown() = topics.candidates(board).firstOrNull { it.tile.kind == Kind.DOWNLOADS }
        assertTrue(topics.downloads in topics.deciding(board))
        assertNull(shown())
        said("""{"pause":null,"items":[{"id":"steam:1","stage":"paused"},{"id":"file:2","stage":"done"}]}""")
        assertNull(shown())
        assertNull(topics.signals(Kind.DOWNLOADS).single().sign)
        said("""{"items":[{"id":"steam:1","name":"Rose Garden","from":"Steam","stage":"installing","game":true,"have":1,"full":2,"speed":null,"left":null,"why":"","opens":false}]}""")
        assertEquals("mine" to Use.BUSY, shown()?.let { it.tile.id to it.use })
        assertEquals(Sign.WORKS, topics.signals(Kind.DOWNLOADS).single().sign)
    }
}
