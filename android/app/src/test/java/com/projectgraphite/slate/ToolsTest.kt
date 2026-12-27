package com.projectgraphite.slate

import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Step
import com.projectgraphite.slate.board.decodeBoard
import com.projectgraphite.slate.board.defaultBoard
import com.projectgraphite.slate.board.encodeBoard
import com.projectgraphite.slate.tools.ANY_FULL_SCREEN
import com.projectgraphite.slate.tools.Countdown
import com.projectgraphite.slate.tools.padAdopted
import com.projectgraphite.slate.tools.padOffer
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import com.projectgraphite.slate.tools.Rule
import com.projectgraphite.slate.tools.Shown
import com.projectgraphite.slate.tools.Stopwatch
import com.projectgraphite.slate.tools.Turn
import com.projectgraphite.slate.tools.span
import com.projectgraphite.slate.tools.turn
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ToolsTest {
    @Test
    fun whatIsLeftOrGoneByIsWorkedOutFromThePcTimes() {
        assertEquals(40_000, Countdown("t", millis = 60_000, endsAt = 61_000).remaining(21_000))
        assertEquals(30_000, Countdown("t", millis = 60_000, left = 30_000).remaining(90_000))
        assertEquals(2_500, Stopwatch(since = 10_000, before = 2_000).total(10_500))
        assertEquals("1:05", span(65_900))
        assertEquals("1:00:01", span(3_601_000))
    }

    @Test
    fun whatTheDeviceKeptIsOfferedToThePcOnce() {
        val prayer = Tile(id = "p", kind = Kind.PRAYER, x = 0, y = 0, options = mapOf("method" to "egypt"))
        val timer = Countdown("t", "Tea", then = KeyAction.Steps(listOf(Step(KeyAction.System("lock"), 500))))
        val kept = buildJsonObject {
            put("timers", wire.encodeToJsonElement(ListSerializer(Countdown.serializer()), listOf(timer)))
            put("comeBack", false)
            putJsonArray("rules") { add(wire.encodeToJsonElement(Rule.serializer(), Rule("code.exe", "Code", "p"))) }
        }
        val board = Board(listOf(Page(name = "Home", tiles = listOf(prayer))), tools = kept)
        val offer = board.padOffer(5)!!
        assertEquals(setOf("timers"), offer.getValue("tools").jsonObject.keys)
        assertEquals("""{"t":[{"act":"system","with":{"what":"lock"},"wait":500}]}""", offer.getValue("runs").toString())
        assertEquals("""{"method":"egypt"}""", offer.getValue("prayer").toString())
        val after = board.padAdopted()
        assertEquals(setOf("comeBack", "rules"), after.tools!!.keys)
        assertEquals(emptyMap<String, String>(), after.tiles.single().options)
        assertNull(after.padOffer(5))
    }

    @Test
    fun aRuleShowsItsPageAndGoesBack() {
        val rules = listOf(Rule("code.exe", "VS Code", "deck"), Rule(ANY_FULL_SCREEN, "Games", "game"))
        val shown = turn(rules, "code.exe", false, "home", null, true)
        assertEquals(Turn("deck", Shown("home", "deck")), shown)
        assertEquals(Turn("game", Shown("home", "game")), turn(rules, "doom.exe", true, "deck", shown.shown, true))
        assertEquals(Turn("home", null), turn(rules, "chrome.exe", false, "deck", shown.shown, true))
        assertEquals(Turn(null, null), turn(rules, "chrome.exe", false, "mixer", shown.shown, true))
        assertEquals(Turn(null, null), turn(rules, "chrome.exe", false, "deck", shown.shown, false))
    }

    @Test
    fun everyNewKeyAndToolSurvivesSaving() {
        val folder = KeyAction.Folder(
            listOf(
                DeckKey("k", "Steps", action = KeyAction.Steps(listOf(Step(KeyAction.Text("hi"), 500), Step(KeyAction.Tool("power"))))),
                DeckKey("t", "Toggle", action = KeyAction.Toggle(KeyAction.Hold("ctrl+m"), KeyAction.System("lock"))),
            ),
        )
        val board = defaultBoard().copy(
            tools = buildJsonObject {
                put("timers", wire.encodeToJsonElement(ListSerializer(Countdown.serializer()), listOf(Countdown("t", then = folder))))
                put("on", wire.encodeToJsonElement(ListSerializer(KeyAction.serializer()), listOf(KeyAction.Toggle(KeyAction.Hotkey("a"), KeyAction.Hotkey("b")))))
            },
        )
        assertEquals(board, decodeBoard(encodeBoard(board)))
    }
}
