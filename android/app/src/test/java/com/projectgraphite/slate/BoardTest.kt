package com.projectgraphite.slate

import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.COLUMNS
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.METERS
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.ROWS
import com.projectgraphite.slate.board.Reading
import com.projectgraphite.slate.board.Step
import com.projectgraphite.slate.board.TIMER_SHOWS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.Tone
import com.projectgraphite.slate.board.arrange
import com.projectgraphite.slate.board.decodeBoard
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.controlPage
import com.projectgraphite.slate.board.homeIndex
import com.projectgraphite.slate.board.defaultBoard
import com.projectgraphite.slate.board.encodeBoard
import com.projectgraphite.slate.board.fitted
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.glance
import com.projectgraphite.slate.board.nearestTo
import com.projectgraphite.slate.board.plan
import com.projectgraphite.slate.board.playerBars
import com.projectgraphite.slate.board.with
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.link.wire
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
    fun aBoardWithARemovedWidgetOrKeyLoadsWithoutThem() {
        val apps = """{"type":"tool","what":"apps"}"""
        val computers = """{"type":"tool","what":"computers"}"""
        val keys = """[
            {"label":"Apps","action":$apps},
            {"label":"Both","action":{"type":"toggle","on":$apps,"off":$computers}},
            {"label":"Steps","action":{"type":"steps","steps":[{"action":$apps},{"action":$computers}]}},
            {"label":"Computers","action":$computers,"held":$apps}
        ]"""
        val pages = """[{"name":"Home","tiles":[
            {"kind":"TABLET_APPS","x":0,"y":0},
            {"kind":"STACK","x":5,"y":0,"stack":[{"kind":"TABLET_APPS","x":0,"y":0},{"kind":"CLOCK","x":0,"y":0}]},
            {"kind":"KEYS","x":0,"y":4,"keys":$keys}
        ]}]"""
        val board = decodeBoard("""{"pages":$pages,"saved":[{"name":"Old","pages":$pages}]}""")
        (board.pages + board.saved.single().pages).forEach { page ->
            assertEquals(listOf(Kind.STACK, Kind.KEYS), page.tiles.map { it.kind })
            assertEquals(listOf(Kind.CLOCK), page.tiles[0].stack.map { it.kind })
            assertEquals(listOf("Steps", "Computers"), page.tiles[1].keys.map { it.label })
            assertEquals(KeyAction.Steps(listOf(Step(KeyAction.Tool("computers")))), page.tiles[1].keys[0].action)
            assertNull(page.tiles[1].keys[1].held)
        }
    }

    @Test
    fun whatIsLeftEmptyByRemovedWidgetsGoesAway() {
        val pages = """[
            {"id":"a","name":"Markets","tiles":[{"kind":"STOCKS","x":0,"y":0},{"kind":"STACK","x":4,"y":0,"stack":[{"kind":"CRYPTO","x":0,"y":0}]}]},
            {"id":"b","name":"Web","tiles":[{"kind":"WEB_PAGE","x":0,"y":0,"options":{"widget":"mine"}},{"kind":"WEB_PAGE","x":6,"y":0,"options":{"widget":"mine","url":"https://example.com"}}]},
            {"id":"c","name":"Blank","tiles":[]}
        ]"""
        val board = decodeBoard("""{"pages":$pages}""")
        assertEquals(listOf("b", "c"), board.pages.map(Page::id))
        assertEquals(listOf(6), board.pages.first().tiles.map(Tile::x))
        val only = decodeBoard("""{"pages":[{"id":"a","name":"Markets","tiles":[{"kind":"STOCKS","x":0,"y":0}]},{"id":"b","name":"More","tiles":[{"kind":"CRYPTO","x":0,"y":0}]}]}""")
        assertEquals(listOf("a"), only.pages.map(Page::id))
        assertTrue(only.pages.single().tiles.isEmpty())
    }

    @Test
    fun aBoardFromBeforeAPartWasRemovedKeepsEverythingElse() {
        val gone = listOf("DIAL", "WORLD_CLOCK", "COMPUTERS", "PC_NOTICES", "STARTUP", "SCREEN_TIME", "RADIO", "LISTEN", "ON_AIR", "HABITS", "WATER", "NEWS", "HOME_ASSISTANT", "HOME_DASHBOARD", "SPECTRUM")
        fun act(name: String, with: String = "{}") = """{"type":"do","act":"$name","with":$with}"""
        val lock = """{"type":"system","what":"lock"}"""
        val removed = listOf(
            act("keys", """{"keys":"right"}"""), act("ha.toggle", """{"entity":"light.desk","held":true}"""), act("bridge.notices"), act("news.refresh"), act("radio.stop"),
            act("routine.sheet", """{"sheet":"present"}"""), act("routine.sheet", """{"sheet":"time"}"""), act("device.dark", """{"from":"onair"}"""),
            """{"type":"tool","what":"water.add"}""", """{"type":"tool","what":"listen"}""", """{"type":"steps","steps":[{"action":${act("radio.play")}}]}""",
        )
        val kept = listOf(
            "Lock" to lock, "Copy" to act("keys", """{"keys":"ctrl+c"}"""), "Right" to """{"type":"keys","keys":"right"}""", "Dark" to act("device.dark"),
            "Computers" to """{"type":"tool","what":"computers"}""", "Rules" to act("routine.sheet", """{"sheet":"rules"}"""),
        )
        val keys = removed.mapIndexed { index, action -> """{"label":"$index","action":$action}""" } + kept.map { (label, action) -> """{"label":"$label","action":$action}""" } +
            """{"label":"Both","action":{"type":"steps","steps":[{"action":${act("ha.toggle")}},{"action":$lock}]},"held":${act("radio.stop")}}"""
        val all = gone.joinToString { """{"kind":"$it","x":0,"y":0,"options":{"names":"Oslo=Mum","kind":"feed"}}""" }
        val pages = """[
            {"id":"a","name":"Gone","tiles":[$all]},
            {"id":"b","name":"Home","tiles":[$all,
                {"kind":"TIMER","x":0,"y":0,"options":{"shows":"meeting"}},
                {"kind":"STACK","x":4,"y":0,"stack":[$all,{"kind":"CLOCK","x":0,"y":0}]},
                {"kind":"STACK","x":8,"y":0,"stack":[$all]},
                {"kind":"KEYS","x":0,"y":4,"keys":[${keys.joinToString()}]}
            ]}
        ]"""
        val board = decodeBoard("""{"pages":$pages,"saved":[{"name":"Mine","pages":$pages}],"preferences":{"corners":4,"turnEvery":30,"turnPause":15,"noticeAlert":"SOUND","chargeCare":true,"chargeLow":30,"chargeHigh":90}}""")
        assertEquals(Preferences(corners = 4), board.preferences)
        listOf(board.pages, board.saved.single().pages).forEach {
            val page = it.single()
            assertEquals(listOf(Kind.TIMER, Kind.STACK, Kind.KEYS), page.tiles.map(Tile::kind))
            assertEquals("timer", page.tiles[0][TIMER_SHOWS])
            assertEquals(listOf(Kind.CLOCK), page.tiles[1].stack.map(Tile::kind))
            assertEquals(kept.map(Pair<String, String>::first) + "Both", page.tiles[2].keys.map { key -> key.label })
            assertEquals(KeyAction.Steps(listOf(Step(KeyAction.System("lock")))), page.tiles[2].keys.last().action)
            assertNull(page.tiles[2].keys.last().held)
        }
        assertEquals(board, decodeBoard(encodeBoard(board)))
        val only = decodeBoard("""{"pages":[{"id":"a","name":"Gone","tiles":[$all]}]}""")
        assertEquals(listOf("a"), only.pages.map(Page::id))
        assertTrue(only.pages.single().tiles.isEmpty())
    }

    @Test
    fun theSoundForApprovalsIsNowTheOneForMods() {
        assertEquals(Tone.OFF, Preferences().toneAsking)
        assertEquals(Tone.RISING, decodeBoard("""{"pages":[],"preferences":{"toneApproval":"RISING"}}""").preferences.toneAsking)
    }

    @Test
    fun aBoardWithRemovedSettingsStillLoads() {
        val saved = """{"pages":[{"id":"p","name":"Home","tiles":[{"id":"t","kind":"MEDIA","x":0,"y":0,"options":{"bars":"48","speed":"slow","peaks":"false"}}]}],"preferences":{"corners":4,"sleepWithPc":true,"switchCountdown":5,"switchGap":10,"ruleHold":15,"volumeTurns":true,"wallpaperPlace":"top","wallpaperZoom":160,"toneDone":"BELL","toneFailed":"BEEPS","nightInk":"GREY","nightNear":false,"aodSize":130}}"""
        val board = decodeBoard(saved)
        assertEquals(Kind.MEDIA, board.pages.single().tiles.single().kind)
        assertEquals(Preferences(corners = 4), board.preferences)
    }

    @Test
    fun aSavedCtrlSlashKeyStaysWhatItWas() {
        val saved = """{"pages":[{"id":"p","name":"Home","tiles":[{"id":"t","kind":"KEYS","x":0,"y":0,"keys":[{"label":"Comment","action":{"type":"keys","keys":"ctrl+/"}}]}]}]}"""
        assertEquals(KeyAction.Hotkey("ctrl+/"), decodeBoard(saved).pages.single().tiles.single().keys.single().action)
    }

    @Test
    fun theShownPageIsFollowedWhenPagesComeGoOrMove() {
        fun nearest(shown: String, before: String, now: String) = Board(now.map { Page(id = "$it", name = "") }).nearestTo(shown, before.map(Char::toString))
        assertEquals(1, nearest("b", "", "abc"))
        assertEquals(2, nearest("b", "abc", "acb"))
        assertEquals(0, nearest("b", "abc", "ac"))
        assertEquals(1, nearest("c", "abcd", "abd"))
        assertEquals(0, nearest("a", "abc", "bc"))
        assertEquals(0, nearest("b", "abc", "xyz"))
    }

    @Test
    fun aPageThatDropsFromTheTopLeavesTheDock() {
        val board = Board("abc".map { Page(id = "$it", name = "") }, Preferences(dropPage = "a"))
        assertEquals("a", board.dropped?.id)
        assertEquals(listOf("b", "c"), board.turning.pages.map(Page::id))
        assertEquals(1, board.homeIndex())
        assertEquals(0, board.turning.homeIndex())
        assertNull(board.copy(pages = board.pages.take(1)).dropped)
        assertEquals(3, board.copy(preferences = Preferences(dropPage = "gone")).turning.pages.size)
        assertEquals("a", decodeBoard(encodeBoard(board)).dropped?.id)
    }

    @Test
    fun theControlCentreFitsItsPage() = listOf(controlPage(phone = false), controlPage(phone = true)).forEach { page ->
        page.tiles.forEach { assertTrue("${it.kind}", page.accepts(it)) }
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
    fun aDroppedWidgetGetsItsPlaceAndTheOthersMakeRoom() {
        fun Page.dropped(x: Int, y: Int, w: Int, h: Int) = makeRoom(tiles.first().copy(x = x, y = y, w = w, h = h))?.let { next ->
            listOf("a", "b").map { id -> next.tiles.first { it.id == id }.let { listOf(it.x, it.y, it.w, it.h) } }
        }
        val free = Page(name = "Free", tiles = listOf(Tile(id = "a", kind = Kind.CLOCK, x = 0, y = 0, w = 4, h = 3), Tile(id = "b", kind = Kind.MEDIA, x = 4, y = 0, w = 5, h = 4)))
        assertEquals(listOf(listOf(5, 0, 4, 3), listOf(4, 3, 5, 4)), free.dropped(5, 0, 4, 3))
        assertEquals(listOf(listOf(0, 0, 5, 3), listOf(5, 0, 4, 4)), free.dropped(0, 0, 5, 3))
        assertEquals(listOf(listOf(0, 0, 7, 3), listOf(7, 0, 5, 4)), free.dropped(0, 0, 7, 3))
        assertNull(free.dropped(0, 0, 12, 8))
        assertNull(free.dropped(11, 0, 4, 3))
        val full = Page(name = "Full", tiles = listOf(Tile(id = "a", kind = Kind.CLOCK, x = 8, y = 0, w = 4, h = 8), Tile(id = "b", kind = Kind.WEATHER, x = 0, y = 0, w = 8, h = 8)))
        assertEquals(listOf(listOf(0, 0, 8, 8), listOf(8, 0, 4, 8)), full.dropped(2, 0, 4, 8))
    }

    @Test
    fun aWidgetPutBackInItsPlaceChangesNothing() = defaultBoard().pages.flatMap { listOf(it, it.fitted(it.columns / 2)) }.forEach { page ->
        page.tiles.forEach { assertTrue("${page.name}: ${it.kind}", page.tiles.containsAll(page.makeRoom(it)!!.tiles)) }
    }

    @Test
    fun makingRoomNeverLosesOrCoversAWidget() = defaultBoard().pages.forEach { page ->
        page.tiles.forEach { tile ->
            for (x in 0..<page.columns) for (y in 0..<page.rows) listOf(tile.copy(x = x, y = y), tile.copy(w = x + 1, h = y + 1)).mapNotNull(page::makeRoom).forEach { next ->
                assertEquals(page.tiles.size, next.tiles.size)
                assertTrue(next.tiles.all(next::accepts))
            }
        }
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
        assertEquals(setOf("pc", "batteries", "audio", "media"), topics.plan(deck, slow = false).keys)
    }

    @Test
    fun sonarAsksForLevelsOnlyWhenItShowsThem() {
        val sonar = Tile(kind = Kind.SONAR, x = 0, y = 0)
        assertEquals(setOf("pc", "batteries", "sonar", "audio", "peaks"), Topics().plan(listOf(sonar), slow = false).keys)
        assertEquals(setOf("pc", "batteries", "sonar"), Topics().plan(listOf(sonar.with(METERS, "no")), slow = false).keys)
    }

    @Test
    fun theSoundIsAskedForOnlyWhileItPlaysAndBarsShow() {
        val player = Tile(kind = Kind.MEDIA, x = 0, y = 0)
        val topics = Topics()
        val heard = { tile: Tile, slow: Boolean -> "spectrum" in topics.plan(listOf(tile), slow) }
        assertFalse(heard(player, false))
        assertFalse("spectrum" in topics.glance(cover = true, bars = true))
        topics.accept("media", wire.parseToJsonElement("""{"title":"Song","playing":true}"""))
        assertTrue(heard(player, false))
        assertFalse(heard(player, true))
        assertFalse(heard(player.with(playerBars, "no"), false))
        assertTrue(topics.glance(bars = true).keys.containsAll(listOf("spectrum", "art")))
        assertFalse("spectrum" in topics.glance(cover = true))
        topics.accept("media", wire.parseToJsonElement("""{"title":"Song","playing":false}"""))
        assertFalse(heard(player, false))
        assertFalse("spectrum" in topics.glance(bars = true))
    }

    @Test
    fun theAlwaysOnDisplayAsksForLessThanAnyPage() {
        val glance = Topics().glance()
        assertEquals(setOf("pc", "media", "batteries", "weather", "calendar"), glance.keys)
        assertTrue(glance.values.all { it >= 3_000 })
    }

    @Test
    fun keysFillWideAndTallTiles() {
        assertEquals(6, columnsFor(24, 1240f, 700f))
        assertEquals(1, columnsFor(4, 100f, 600f))
    }
}
