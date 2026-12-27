package com.projectgraphite.slate

import com.projectgraphite.slate.board.About
import com.projectgraphite.slate.board.Around
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Matter
import com.projectgraphite.slate.board.Need
import com.projectgraphite.slate.board.Use
import com.projectgraphite.slate.board.Warning
import com.projectgraphite.slate.board.Zone
import com.projectgraphite.slate.board.ahead
import com.projectgraphite.slate.board.centre
import com.projectgraphite.slate.board.columned
import com.projectgraphite.slate.board.controlPage
import com.projectgraphite.slate.board.defaultBoard
import com.projectgraphite.slate.board.fitted
import com.projectgraphite.slate.board.needs
import com.projectgraphite.slate.board.switches
import com.projectgraphite.slate.board.warnings
import com.projectgraphite.slate.link.GpuStats
import com.projectgraphite.slate.link.Stats
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.widgets.does
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.ZonedDateTime

private const val GAP = 8

class CentreTest {
    private val topics = Topics()
    private val board: Board = defaultBoard()
    private val keys = controlPage(phone = false).tiles.first { it.kind == Kind.KEYS }.keys
    private val now = ZonedDateTime.parse("2026-12-22T10:00:00Z")

    private fun said(topic: String, value: String) = topics.accept(topic, Json.parseToJsonElement(value))

    private fun needs(around: Around = Around(now), warnings: List<Warning> = emptyList()) = topics.needs(board, keys, GAP, around, warnings)

    private fun shown(around: Around = Around(now)) = needs(around).map { it.matter }.toSet() - setOf(Matter.SWITCHES, Matter.BRIGHTNESS, Matter.BATTERIES)

    private fun use(matter: Matter) = needs().first { it.matter == matter }.use

    private fun warned(vararg recent: Stats, before: List<Warning> = emptyList()) = topics.warnings(20, Around(now, recent = recent.toList(), warned = before))

    @Test
    fun nothingEmptyIsShown() {
        assertEquals(emptySet<Matter>(), shown())
        said("discord", """{"state":"login","app":true}""")
        said("obs", """{"connected":false}""")
        said("capture", """{"running":true}""")
        said("media", """{"title":""}""")
        said("games", """{"games":[{"id":"1","name":"Never played"}]}""")
        said("timers", """{"timers":[{"id":"tea"}]}""")
        said("windows", """{"windows":[]}""")
        said("batteries", "[]")
        said("calendar", """{"state":"ready"}""")
        assertEquals(emptySet<Matter>(), shown())
    }

    @Test
    fun whatIsGoingOnIsShownAndLeavesWhenItEnds() {
        said("discord", """{"state":"ready","favourites":[{"id":"1","name":"General"}],"call":{"id":"1","name":"General","people":[{"id":"a","name":"A"}]}}""")
        said("obs", """{"connected":true,"stream":{"on":true}}""")
        said("capture", """{"running":true,"recording":true}""")
        said("games", """{"running":{"name":"Cod"},"games":[{"id":"1","name":"Cod","played":5}]}""")
        said("privacy", """{"mic":["Discord"]}""")
        said("media", """{"title":"Song","playing":true}""")
        assertEquals(setOf(Matter.CALL, Matter.RECORDING, Matter.GAME, Matter.MUSIC), shown())
        assertEquals(Use.BUSY, use(Matter.MUSIC))
        said("discord", """{"state":"ready","favourites":[{"id":"1","name":"General"}]}""")
        said("obs", """{"connected":true}""")
        said("capture", """{"running":true}""")
        said("games", """{"games":[{"id":"1","name":"Cod","played":5}]}""")
        said("media", """{"title":"Song"}""")
        assertEquals(setOf(Matter.LISTENING, Matter.MUSIC, Matter.ROOMS, Matter.GAMES), shown())
        assertEquals(Use.OPEN, use(Matter.MUSIC))
    }

    @Test
    fun theCouchRemoteIsOfferedWhileAFilmFillsTheScreen() {
        said("film", """{"app":"VLC","full":true,"playing":true}""")
        assertEquals(setOf(Matter.COUCH), shown())
        said("film", """{"app":"VLC","playing":true}""")
        assertEquals(emptySet<Matter>(), shown())
    }

    @Test
    fun aDownloadIsShownWhileItRuns() {
        fun stage(what: String) = said("downloads", """{"items":[{"id":"steam:1","name":"Cod","stage":"$what","have":5,"full":10}]}""")
        stage("downloading")
        assertEquals(setOf(Matter.DOWNLOADS), shown())
        stage("done")
        assertEquals(emptySet<Matter>(), shown())
    }

    @Test
    fun aModShowsItsWidgetOnlyWhileSomethingGoesOnThere() {
        said("mods", """{"mods":[{"id":"darts","widgets":[{"id":"throw"}]}]}""")
        assertTrue("mod.darts.throw" in topics.centre().map { it.key })
        said("mod.darts.throw", """{"rows":[{"title":"Four"}],"now":true}""")
        assertEquals("darts/throw", needs().first { it.matter == Matter.MOD }.of)
        said("mod.darts.throw", """{"rows":[{"title":"Four"}]}""")
        assertFalse(Matter.MOD in shown())
    }

    @Test
    fun whatIsSwitchedOffOnThePcIsNotThere() {
        said("media", """{"title":"Song","playing":true}""")
        said("windows", """{"windows":[{"id":1,"title":"Inbox"}]}""")
        said("off", """{"topics":["media","windows","power"],"actions":["audio"]}""")
        assertEquals(emptySet<Matter>(), shown())
        val left = topics.switches(keys, true).map { it.action }
        assertFalse(KeyAction.Tool("power") in left)
        assertTrue(does("dictation.toggle") in left)
        said("off", """{"actions":["dictation"]}""")
        assertFalse(does("dictation.toggle") in topics.switches(keys, true).map { it.action })
    }

    @Test
    fun withoutThePcOnlyWhatTheDeviceDoesItselfIsLeft() {
        said("media", """{"title":"Song","playing":true}""")
        said("timers", """{"timers":[{"id":"tea","millis":60000,"endsAt":5}]}""")
        val away = Around(now, connected = false, away = true)
        assertEquals(setOf(Matter.AWAY, Matter.TIMERS), shown(away))
        assertEquals(setOf("rest", "dark").map(KeyAction::Tool).toSet(), topics.switches(keys, false).map { it.action }.toSet())
        assertEquals(setOf(Matter.TIMERS), shown(Around(now, connected = false)))
        assertFalse(Matter.BRIGHTNESS in needs(away).map { it.matter })
    }

    @Test
    fun theHoursThatPassedAreGone() {
        fun hours(vararg at: Int) = said("weather", """{"hours":[${at.joinToString(",") { """{"time":"2026-12-22T${it.toString().padStart(2, '0')}:00","temp":9.0,"code":1}""" }}]}""")
        hours(8, 9, 10, 11, 12, 13)
        assertFalse(Matter.WEATHER in shown())
        hours(10, 11, 12, 13, 14)
        assertTrue(Matter.WEATHER in shown())
    }

    @Test
    fun aMuteKeyNeedsSomethingToMute() {
        val without = topics.switches(keys, true).size
        said("audio", """{"output":{"id":"o","volume":50,"muted":false},"input":{"id":"i","volume":50,"muted":false}}""")
        assertEquals(without + 2, topics.switches(keys, true).size)
    }

    @Test
    fun aReadingWarnsOnceItStaysUnusual() {
        val hot = Stats(cpuTemp = 95)
        val warm = Stats(cpuTemp = 87)
        assertEquals(emptyList<Warning>(), warned(hot, hot))
        assertEquals(emptyList<Warning>(), warned(hot, hot, warm))
        val warning = warned(hot, hot, hot)
        assertEquals(listOf(About.HEAT), warning.map { it.about })
        assertEquals("95 °C", warning.single().detail)
        assertEquals(listOf(About.HEAT), warned(warm, warm, warm, before = warning).map { it.about })
        assertEquals(emptyList<Warning>(), warned(Stats(cpuTemp = 70), Stats(cpuTemp = 70), Stats(cpuTemp = 70), before = warning))
        assertEquals(listOf("The graphics card is hot"), Stats(gpu = GpuStats(temp = 90)).let { warned(it, it, it) }.map { it.title })
    }

    @Test
    fun whatIsWrongWithThePcIsTold() {
        said("drives", """[{"name":"C:","used":990.0,"total":1000.0},{"name":"D:","used":100.0,"total":1000.0}]""")
        said("machine", """{"restart":"Windows updates"}""")
        said("network", """{"online":false}""")
        said("batteries", """[{"name":"Mouse","level":9},{"name":"Keyboard","level":80}]""")
        assertEquals(listOf("Mouse", "C: is nearly full", "A restart is waiting", "The PC has no internet"), warned().map { it.title })
    }

    @Test
    fun theNextEventStandsAloneAndTheOthersFollow() {
        said(
            "calendar",
            """{"state":"ready","events":[{"title":"Over","start":"2026-12-22T08:00:00Z","end":"2026-12-22T09:00:00Z"},{"title":"Call","start":"2026-12-22T10:30:00Z","end":"2026-12-22T11:00:00Z"},{"title":"Lunch","start":"2026-12-22T12:00:00Z","end":"2026-12-22T13:00:00Z"},{"title":"Far","start":"2026-12-26T12:00:00Z","end":"2026-12-26T13:00:00Z"}]}""",
        )
        val (next, later) = topics.ahead(now)
        assertEquals("Call", next?.title)
        assertEquals(listOf("Lunch"), later.map { it.title })
        assertEquals(Use.BUSY, use(Matter.EVENT))
        assertEquals(Use.OPEN, topics.needs(board, keys, GAP, Around(now.minusHours(1))).first { it.matter == Matter.EVENT }.use)
    }

    @Test
    fun whatGoesOnGetsTheRoomFirstAndThePlacesStay() {
        val call = Need(Matter.CALL, Use.BUSY, 100, 300, 50)
        val music = Need(Matter.MUSIC, Use.OPEN, 100, 180)
        val windows = Need(Matter.WINDOWS, Use.SPARE, 100, 300, 50)
        assertEquals(listOf(call to 300, music to 180, windows to 300), listOf(windows, music, call).fitted(1_000, GAP).map { it.need to it.height })
        assertEquals(listOf(call to 250, music to 142), listOf(windows, music, call).fitted(400, GAP).map { it.need to it.height })
        assertEquals(listOf(call to 100), listOf(windows, music, call).fitted(120, GAP).map { it.need to it.height })
    }

    @Test
    fun aWideScreenHasThreeColumnsAndAPhoneOne() {
        said("media", """{"title":"Song","playing":true}""")
        said("audio", """{"output":{"id":"o","volume":50,"muted":false},"apps":[{"name":"Browser","volume":50,"muted":false}]}""")
        said("timers", """{"timers":[{"id":"tea","millis":60000,"endsAt":5}]}""")
        val wide = needs().columned(1_300, 700, GAP)
        assertEquals(Zone.entries.toList(), wide.map { column -> column.map { it.need.matter.zone }.distinct().single() })
        wide.forEach { column -> assertTrue(column.sumOf { it.height + GAP } - GAP <= 700) }
        val upright = needs().columned(800, 1_200, GAP).map { column -> column.map { it.need.matter } }
        assertEquals(listOf(Matter.SWITCHES, Matter.SOUND, Matter.BRIGHTNESS, Matter.BATTERIES), upright.first())
        assertEquals(listOf(Matter.MUSIC, Matter.TIMERS), upright.last())
        val phone = needs().columned(400, 700, GAP).single().map { it.need.matter }
        assertEquals(phone.sorted(), phone)
        assertEquals(needs().size, phone.size)
    }
}
