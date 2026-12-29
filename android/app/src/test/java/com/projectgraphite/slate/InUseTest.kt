package com.projectgraphite.slate

import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.COMPACT
import com.projectgraphite.slate.board.Candidate
import com.projectgraphite.slate.board.InUseRow
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.MOD_WIDGET
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.Use
import com.projectgraphite.slate.board.candidates
import com.projectgraphite.slate.board.controlPage
import com.projectgraphite.slate.board.decides
import com.projectgraphite.slate.board.seat
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.Topics
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class InUseTest {
    private val topics = Topics()
    private val sessions = Tile(id = "agents", kind = Kind.MOD, x = 0, y = 0, options = mapOf(MOD_WIDGET.key to "coding-agents/sessions"))
    private val board = Board(listOf(Page(name = "Home", tiles = listOf(Tile(id = "mine", kind = Kind.DISCORD, x = 0, y = 0), sessions))))

    private fun said(topic: String, value: String) = topics.accept(topic, Json.parseToJsonElement(value))

    private fun found(use: Use) = topics.candidates(board).filter { it.use == use }.map { it.tile.kind }

    private fun card(name: String, use: Use) = Candidate(Tile(id = name, kind = Kind.NOTE, x = 0, y = 0), use)

    private fun InUseRow.names(vararg found: Candidate, room: Int = 4, kept: Boolean = true, touched: Boolean = false) = show(found.toList(), 2, room, kept, touched).map { it.id }

    @Test
    fun onlyWhatIsOnThePcIsOffered() {
        assertEquals(emptyList<Kind>(), found(Use.BUSY) + found(Use.OPEN))
        assertEquals(listOf(Kind.MIXER, Kind.WINDOWS), found(Use.SPARE))
        said("discord", """{"state":"login","app":true}""")
        said("obs", """{"connected":false}""")
        said("capture", """{"running":true}""")
        said("media", """{"title":""}""")
        said("front", """{"program":"cod.exe"}""")
        assertEquals(emptyList<Kind>(), found(Use.BUSY) + found(Use.OPEN))
        said("discord", """{"state":"ready"}""")
        said("obs", """{"connected":true}""")
        said("media", """{"title":"Song"}""")
        said("front", """{"program":"Code.exe"}""")
        said("audio", """{"apps":[{"name":"Cod","volume":100,"muted":false},{"name":"Discord","volume":60,"muted":false}]}""")
        assertEquals(listOf(Kind.DISCORD, Kind.OBS, Kind.MEDIA, Kind.APP_KEYS, Kind.MIXER), found(Use.OPEN))
        assertEquals("mine", topics.candidates(board).first().tile.id)
        assertTrue(topics.candidates(board).first { it.tile.kind == Kind.MIXER }.tile.shows(COMPACT))
    }

    @Test
    fun whatIsGoingOnComesFirst() {
        said("discord", """{"state":"ready","call":{"id":"1","name":"General"}}""")
        said("obs", """{"connected":true,"record":{"on":true}}""")
        said("capture", """{"running":true}""")
        said("games", """{"running":{"name":"Cod"}}""")
        said("privacy", """{"mic":["Discord"]}""")
        said("media", """{"title":"Song","playing":true}""")
        said("mod.coding-agents.sessions", """{"rows":[],"now":true}""")
        assertEquals(listOf(Kind.DISCORD, Kind.OBS, Kind.KEYS, Kind.MOD, Kind.MEDIA), found(Use.BUSY))
        said("discord", """{"state":"ready"}""")
        said("privacy", """{"mic":["Zoom"]}""")
        assertTrue(Kind.VOICE in found(Use.BUSY))
        said("mod.coding-agents.sessions", """{"rows":[{"title":"Earlier"}],"now":false}""")
        assertFalse(Kind.MOD in found(Use.BUSY) + found(Use.OPEN))
    }

    @Test
    fun theChatIsOfferedOnlyInACallWhoseMessagesCanBeRead() {
        said("discord", """{"state":"ready","canChat":true}""")
        assertFalse(topics.candidates(board).any { it.tile.kind == Kind.CHAT })
        said("discord", """{"state":"ready","canChat":true,"call":{"id":"1","name":"General"}}""")
        assertEquals(listOf(Kind.DISCORD, Kind.CHAT), found(Use.BUSY))
    }

    @Test
    fun aRunningTimerIsTheOneThatIsShown() {
        said("timers", """{"timers":[{"id":"tea","endsAt":5}]}""")
        assertEquals("tea", topics.candidates(board).first().tile.id)
        said("timers", """{"timers":[{"id":"tea"}]}""")
        assertFalse(topics.candidates(board).any { it.tile.kind == Kind.TIMER })
    }

    @Test
    fun whatIsSwitchedOffOnThePcIsNotOffered() {
        said("off", """{"topics":["windows","audio"]}""")
        assertEquals(emptyList<Kind>(), found(Use.SPARE))
    }

    @Test
    fun nothingJumpsWhileThePageIsOpen() {
        val row = InUseRow()
        val music = card("music", Use.BUSY)
        val chat = card("chat", Use.OPEN)
        val spare = card("mixer", Use.SPARE)
        assertEquals(listOf("music", "chat"), row.names(chat, music, spare, kept = false))
        assertEquals(listOf("music", "chat", "call"), row.names(card("call", Use.BUSY), chat, music, spare))
        assertEquals(listOf("music", "chat", "call"), row.names(card("call", Use.BUSY), chat, card("music", Use.OPEN), spare))
        assertEquals(listOf("music", "chat", "call"), row.names(chat, touched = true))
        assertEquals(listOf("call", "music", "chat"), row.names(card("call", Use.BUSY), chat, music, spare, kept = false))
    }

    @Test
    fun aPausedPlayerKeepsItsPlaceUntilSomethingBusyNeedsIt() {
        val row = InUseRow()
        val others = arrayOf(card("chat", Use.OPEN), card("keys", Use.OPEN))
        assertEquals(listOf("music", "chat"), row.names(card("music", Use.BUSY), *others, room = 2, kept = false))
        assertEquals(listOf("music", "chat"), row.names(*others, card("music", Use.OPEN), room = 2))
        assertEquals(listOf("chat", "call"), row.names(*others, card("call", Use.BUSY), card("music", Use.OPEN), room = 2))
    }

    @Test
    fun anotherCardOnlySplitsOneColumn() {
        fun seats(count: Int) = (0..<count).map { seat(it, count, 2).run { Triple(column, row, rows) } }
        assertEquals(listOf(Triple(0, 0, 1), Triple(1, 0, 1)), seats(2))
        assertEquals(listOf(Triple(0, 0, 1), Triple(1, 0, 2), Triple(1, 1, 2)), seats(3))
        assertEquals(listOf(Triple(0, 0, 2), Triple(1, 0, 2), Triple(1, 1, 2), Triple(0, 1, 2)), seats(4))
    }

    @Test
    fun theControlCentreReadsLittleWhileItIsClosed() {
        val centre = controlPage(phone = false)
        assertEquals(setOf("discord", "obs"), topics.decides(board, emptyList(), centre, slow = false).keys)
        assertTrue(topics.decides(board, centre.tiles, centre, slow = false).keys.containsAll(setOf("games", "front", "mod.coding-agents.sessions")))
        assertEquals(emptyMap<String, Int>(), topics.decides(board, emptyList(), board.pages.first(), slow = false))
    }
}
