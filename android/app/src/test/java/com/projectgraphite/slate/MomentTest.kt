package com.projectgraphite.slate

import com.projectgraphite.slate.board.Around
import com.projectgraphite.slate.board.GameView
import com.projectgraphite.slate.board.Matter
import com.projectgraphite.slate.board.Moment
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Side
import com.projectgraphite.slate.board.defaultBoard
import com.projectgraphite.slate.board.following
import com.projectgraphite.slate.board.moments
import com.projectgraphite.slate.board.needs
import com.projectgraphite.slate.board.sameNameAs
import com.projectgraphite.slate.board.sooner
import com.projectgraphite.slate.link.PcStep
import com.projectgraphite.slate.link.RulesState
import com.projectgraphite.slate.link.RunningGame
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.ui.GameStage
import com.projectgraphite.slate.ui.besideDock
import com.projectgraphite.slate.ui.gamePageFor
import com.projectgraphite.slate.ui.mayCome
import androidx.compose.ui.unit.dp
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.ZonedDateTime

class MomentTest {
    private val topics = Topics()
    private val now = ZonedDateTime.parse("2026-12-22T10:00:00Z")
    private val instant = now.toInstant().toEpochMilli()
    private val portal = RunningGame("steam:620", "Portal 2", 5, listOf("portal2.exe"), listOf("Portal 2"))

    private fun said(topic: String, value: String) = topics.accept(topic, Json.parseToJsonElement(value))

    private fun needs(aside: Set<String> = emptySet()) = topics.needs(defaultBoard(), emptyList(), 0, Around(now, aside = aside))

    private fun shown(page: GameView = GameView.NONE, aside: Set<String> = emptySet(), opened: Set<String> = emptySet()) = topics.moments(needs(aside), page, opened)

    @Test
    fun nothingShowsWhenNothingGoesOn() {
        said("discord", """{"state":"ready","favourites":[{"id":"1","name":"General"}]}""")
        said("privacy", """{"mic":[]}""")
        said("games", """{"games":[{"id":"steam:620","name":"Portal 2","played":3}]}""")
        said("capture", """{"running":true,"replay":true}""")
        said("downloads", """{"items":[{"id":"file:a","stage":"downloading"},{"id":"file:b","stage":"done"}]}""")
        said("media", """{"app":"Spotify","title":"Song","duration":200000,"playing":true}""")
        said("plugged", "[]")
        assertEquals(emptyList<Moment>(), shown())
    }

    @Test
    fun aGameOffersItsGuideAndAClipAndThePageItMayHave() {
        said("games", """{"running":{"id":"steam:620","name":"Portal 2","since":5}}""")
        assertEquals(listOf(Moment.GUIDE), shown())
        said("capture", """{"running":true,"replay":true,"seconds":30}""")
        assertEquals(listOf(Moment.CLIP, Moment.GUIDE), shown())
        assertEquals(listOf(Moment.CLIP, Moment.GAME_PAGE, Moment.GUIDE), shown(GameView.WAITING))
        assertEquals(listOf(Moment.GUIDE), shown(GameView.SHOWN))
        said("capture", """{"running":true,"replay":false}""")
        assertEquals(listOf(Moment.GUIDE), shown())
    }

    @Test
    fun aCallIsMutedAndLeftInAnyApp() {
        said("privacy", """{"mic":["Edge"]}""")
        assertEquals(emptyList<Moment>(), shown())
        said("call", """[{"id":"1","name":"Google Meet","sure":false}]""")
        assertEquals(emptyList<Moment>(), shown())
        said("call", """[{"id":"1","name":"Google Meet"}]""")
        assertEquals(listOf(Moment.MUTE, Moment.LEAVE), shown())
        said("privacy", """{"mic":[]}""")
        assertEquals(emptyList<Moment>(), shown())
        said("discord", """{"state":"ready","call":{"id":"1","name":"General","people":[{"id":"1","name":"You","me":true}]}}""")
        assertEquals(listOf(Moment.MUTE, Moment.LEAVE), shown())
    }

    @Test
    fun aFilmHasToFillTheScreen() {
        said("film", """{"app":"YouTube","title":"A film","playing":true,"full":false}""")
        assertEquals(emptyList<Moment>(), shown())
        said("film", """{"app":"YouTube","title":"A film","playing":true,"full":true}""")
        assertEquals(listOf(Moment.FILM, Moment.COUCH), shown())
        said("film", """{"app":"Spotify","title":"A song","playing":true,"full":false}""")
        assertEquals(emptyList<Moment>(), shown())
    }

    @Test
    fun whatJustArrivedIsOfferedUntilItIsUsedOrOld() {
        said("downloads", """{"items":[{"id":"file:a","stage":"done","opens":true}]}""")
        said("plugged", """[{"id":"E:","name":"Stick","at":${instant - 60_000}}]""")
        assertEquals(listOf(Moment.DRIVE, Moment.DOWNLOAD), shown())
        assertEquals(listOf(Moment.DRIVE), shown(opened = setOf("file:a")))
        assertTrue(needs().map { it.matter }.containsAll(listOf(Matter.DRIVE, Matter.DOWNLOADS)))
        said("plugged", """[{"id":"E:","name":"Stick","at":${instant - 2 * 3_600_000}}]""")
        assertEquals(listOf(Moment.DOWNLOAD), shown())
    }

    @Test
    fun aQuestionThatWasPutAsideComesFirst() {
        said("asking", """{"asking":[{"id":7,"mod":"lamps","title":"Which lamp?"}]}""")
        said("games", """{"running":{"id":"steam:620","name":"Portal 2"}}""")
        val name = topics.asking.value.value!!.notices.single().name
        assertEquals(listOf(Moment.GUIDE), shown())
        assertEquals(listOf(Moment.ANSWER, Moment.GUIDE), shown(aside = setOf(name)))
    }

    @Test
    fun thePcReadsMoreOnlyWhileItIsNeeded() {
        assertEquals(emptyMap<String, Int>(), topics.following(dock = false, page = false, slow = false))
        assertEquals(setOf("games"), topics.following(dock = false, page = true, slow = false).keys)
        val idle = topics.following(dock = true, page = true, slow = false)
        assertEquals(setOf("games", "front", "privacy", "discord", "downloads", "plugged"), idle.keys)
        said("games", """{"running":{"id":"steam:620","name":"Portal 2"}}""")
        val playing = topics.following(dock = true, page = true, slow = false)
        assertEquals(setOf("capture", "stats", "audio", "steam", "call"), playing.keys - idle.keys)
        assertEquals(playing.mapValues { it.value * 2 }, topics.following(dock = true, page = true, slow = true))
        assertEquals(mapOf("a" to 1, "b" to 2, "c" to 3), mapOf("a" to 1, "b" to 5).sooner(mapOf("a" to 4, "b" to 2, "c" to 3)))
    }

    private fun turns(condition: String, game: RunningGame = portal, full: Boolean = false, more: String = "", page: String = """{"kind":"page","page":"two"}""") =
        wire.decodeFromString<RulesState>("""{"rules":[{"id":"a","when":$condition,"then":[$page]$more}]}""").turnFor(game, full) { step: PcStep -> step.device != "phone" }

    @Test
    fun aRuleThatTurnsToAPageForTheGameWins() {
        assertTrue(turns("""{"kind":"game","name":""}"""))
        assertTrue(turns("""{"kind":"game","name":"portal"}"""))
        assertFalse(turns("""{"kind":"game","name":"Hades"}"""))
        assertTrue(turns("""{"kind":"app","name":"hades.exe|Portal2"}"""))
        assertTrue(turns("""{"kind":"all","of":[{"kind":"time"},{"kind":"game"}]}"""))
        assertFalse(turns("""{"kind":"fullscreen"}"""))
        assertTrue(turns("""{"kind":"fullscreen"}""", full = true))
        assertFalse(turns("""{"kind":"game","not":true}"""))
        assertFalse(turns("""{"kind":"game"}""", more = ""","on":false"""))
        assertFalse(turns("""{"kind":"game"}""", page = """{"kind":"dim"}"""))
        assertFalse(turns("""{"kind":"game"}""", page = """{"kind":"page","page":"two","device":"phone"}"""))
        assertFalse(turns("""{"kind":"battery"}"""))
    }

    @Test
    fun theGamePageIsSwitchedOffForAllGamesOrForOne() {
        assertEquals(portal, gamePageFor(portal, Preferences(), ruled = false))
        assertNull(gamePageFor(portal, Preferences(), ruled = true))
        assertNull(gamePageFor(portal, Preferences(gamePage = false), ruled = false))
        assertNull(gamePageFor(portal, Preferences(gamesWithoutPage = listOf("Portal 2")), ruled = false))
        assertEquals(portal, gamePageFor(portal, Preferences(gamesWithoutPage = listOf("Hades")), ruled = false))
    }

    @Test
    fun theSmallDockSitsBesideTheDockWhereThatLeavesRoom() {
        assertEquals(442.dp, besideDock(Side.FLOATING, 1300.dp, 400.dp, 5))
        assertEquals(192.dp, besideDock(Side.BOTTOM, 1300.dp, 900.dp, 3))
        assertNull(besideDock(Side.BOTTOM, 1300.dp, 900.dp, 4))
        assertEquals(192.dp, besideDock(Side.LEFT, 800.dp, 400.dp, 3))
        assertNull(besideDock(Side.FLOATING, 400.dp, 368.dp, 1))
        assertNull(besideDock(Side.HIDDEN, 1300.dp, 0.dp, 1))
    }

    @Test
    fun theGamePageWaitsForTheFinger() {
        assertTrue(mayCome(untouched = 1_500, fingers = false, dimmed = false, busy = false))
        assertFalse(mayCome(untouched = 1_499, fingers = false, dimmed = false, busy = false))
        assertTrue(mayCome(untouched = 0, fingers = false, dimmed = true, busy = false))
        assertFalse(mayCome(untouched = 60_000, fingers = true, dimmed = false, busy = false))
        assertFalse(mayCome(untouched = 60_000, fingers = false, dimmed = false, busy = true))
    }

    @Test
    fun aPagePutAsideStaysAwayForThatGameAndCanBeBroughtBack() {
        val stage = GameStage()
        assertEquals(GameView.NONE, stage.view)
        stage.offered = portal
        assertEquals(GameView.WAITING, stage.view)
        stage.show(portal)
        assertEquals(GameView.SHOWN, stage.view)
        stage.leave()
        assertEquals(portal.run to GameView.WAITING, stage.aside to stage.view)
        stage.bring()
        assertEquals("" to portal, stage.aside to stage.game)
        assertTrue("PORTAL\u2122 2".sameNameAs("Portal 2"))
        assertFalse("Portal".sameNameAs("Portal 2"))
    }
}
