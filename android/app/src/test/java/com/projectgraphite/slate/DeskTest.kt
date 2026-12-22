package com.projectgraphite.slate

import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Refused
import com.projectgraphite.slate.board.STACK_LIMIT
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.Units
import com.projectgraphite.slate.board.apply
import com.projectgraphite.slate.board.plan
import com.projectgraphite.slate.board.shownInStacks
import com.projectgraphite.slate.link.Paired
import com.projectgraphite.slate.link.Pc
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.tools.DeskState
import com.projectgraphite.slate.tools.Mood
import com.projectgraphite.slate.tools.PetSignals
import com.projectgraphite.slate.tools.Phase
import com.projectgraphite.slate.tools.Place
import com.projectgraphite.slate.tools.PlanStep
import com.projectgraphite.slate.tools.Pomodoro
import com.projectgraphite.slate.tools.Prayer
import com.projectgraphite.slate.tools.StackSignals
import com.projectgraphite.slate.tools.Tools
import com.projectgraphite.slate.tools.due
import com.projectgraphite.slate.tools.inWords
import com.projectgraphite.slate.tools.mattering
import com.projectgraphite.slate.tools.mood
import com.projectgraphite.slate.tools.moonAt
import com.projectgraphite.slate.tools.placeOf
import com.projectgraphite.slate.tools.prayerDay
import com.projectgraphite.slate.tools.reminded
import com.projectgraphite.slate.tools.steps
import com.projectgraphite.slate.widgets.launchRefusal
import com.projectgraphite.slate.widgets.quotes
import com.projectgraphite.slate.widgets.rhythm
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneOffset
import java.time.ZonedDateTime
import kotlin.math.abs

class DeskTest {
    private fun near(expected: String, found: ZonedDateTime?) {
        val off = abs(Duration.between(LocalTime.parse(expected), found!!.toLocalTime()).toMinutes())
        assertTrue("expected $expected, found ${found.toLocalTime()}", minOf(off, 1_440 - off) <= 2)
    }

    private fun day(date: String, latitude: Double, longitude: Double, hours: Int, method: String, hanafi: Boolean = false, midnight: Boolean = false) =
        prayerDay(LocalDate.parse(date), Place(latitude, longitude), ZoneOffset.ofHours(hours), method, hanafi, midnight)

    private fun times(expected: List<String>, found: Map<Prayer, ZonedDateTime>) = Prayer.entries.zip(expected).forEach { (prayer, at) -> near(at, found[prayer]) }

    @Test
    fun prayerTimesMatchPublishedOnes() {
        times(listOf("04:31", "05:58", "12:02", "15:30", "18:07", "19:24"), day("2026-03-21", 30.0444, 31.2357, 2, "egypt").times)
        times(listOf("04:11", "05:39", "12:22", "15:42", "19:06", "20:36"), day("2026-06-21", 21.4225, 39.8262, 3, "makkah").times)
        val ramadan = day("2027-02-15", 21.4225, 39.8262, 3, "makkah").times
        near("18:18", ramadan[Prayer.MAGHRIB])
        near("20:18", ramadan[Prayer.ISHA])
        times(listOf("05:57", "07:19", "12:05", "14:32", "16:52", "18:14"), day("2026-01-15", 40.7128, -74.0060, -5, "isna").times)
        val hanafi = day("2026-01-15", 40.7128, -74.0060, -5, "isna", hanafi = true).times.getValue(Prayer.ASR)
        assertTrue(hanafi.toLocalTime() > LocalTime.of(14, 57))
    }

    @Test
    fun highLatitudesStillGetTimes() {
        val oslo = day("2026-06-21", 59.9139, 10.7522, 2, "mwl").times
        near("02:21", oslo[Prayer.FAJR])
        near("00:12", oslo[Prayer.ISHA])
        near("01:18", day("2026-06-21", 59.9139, 10.7522, 2, "mwl", midnight = true).times[Prayer.FAJR])
        assertTrue(day("2026-06-21", 69.6492, 18.9553, 2, "mwl").estimated)
        assertNull(placeOf("somewhere"))
        assertNull(placeOf("95, 10"))
        assertEquals(Place(1.5, -2.0, "Home"), placeOf("1.5, -2, Home"))
    }

    @Test
    fun theMoonIsFullAndNewWhenItShouldBe() {
        val moon = moonAt(Instant.parse("2025-12-30T00:00:00Z"))
        assertTrue(Duration.between(Instant.parse("2026-01-03T10:03:00Z"), moon.nextFull).abs() < Duration.ofHours(1))
        assertTrue(Duration.between(Instant.parse("2026-01-18T19:52:00Z"), moon.nextNew).abs() < Duration.ofHours(1))
        assertTrue(moonAt(moon.nextFull).lit > 0.99)
        assertEquals("New moon", moonAt(moon.nextNew).name)
    }

    @Test
    fun timeIsSaidToTheNearestFiveMinutes() {
        val said = { hour: Int, minute: Int -> inWords(LocalTime.of(hour, minute), "en").let { "${it.lead} ${it.words.joinToString(" ")}" } }
        assertEquals("It's quarter past three", said(15, 15))
        assertEquals("It's almost quarter to four", said(15, 43))
        assertEquals("It's just after noon", said(12, 2))
        assertEquals("It's almost midnight", said(23, 58))
    }

    @Test
    fun ownSequencesRunInOrderAndKeepTheFocusHistory() {
        assertEquals(
            listOf(PlanStep(Phase.WORK, 25), PlanStep(Phase.BREAK, 5), PlanStep(Phase.WORK, 25), PlanStep(Phase.REST, 15)),
            steps("25 focus, 5 break, 25, 15 long"),
        )
        assertTrue(steps("25, soon").isEmpty())
        val session = Pomodoro(sequence = "10, 2").start(1_000_000)
        val (tools, rings) = Tools(pomodoro = session).due(1_000_000 + 10 * 60_000, ZoneOffset.UTC)
        assertEquals(10, tools.desk.focus.values.sum())
        assertEquals(Phase.BREAK, tools.pomodoro.phase)
        assertEquals(1, rings.size)
    }

    @Test
    fun countsStartAgainEachDayOnlyWhenAsked() {
        val desk = DeskState().counted("t", 4, 100).drink(250, 100, 0).drink(-500, 100, 0).drink(250, 100 + 70, 0)
        assertEquals(0, desk.count("t", 101, daily = true))
        assertEquals(4, desk.count("t", 101, daily = false))
        assertEquals(mapOf(170L to 250), desk.water)
    }

    @Test
    fun waterRemindsDuringTheDayAndStopsAtTheGoal() {
        val tile = Tile(kind = Kind.WATER, x = 0, y = 0, options = mapOf("remind" to "60"))
        val board = Board(listOf(Page(name = "Home", tiles = listOf(tile))))
        val ten = Instant.parse("2026-03-02T10:00:00Z").toEpochMilli()
        assertEquals("Water", board.reminded(ten, ZoneOffset.UTC).second.single().title)
        val full = board.copy(tools = Tools(desk = DeskState().drink(9_000, LocalDate.parse("2026-03-02").toEpochDay(), ten)))
        assertTrue(full.reminded(ten + 2 * 3_600_000, ZoneOffset.UTC).second.isEmpty())
    }

    @Test
    fun breathingAndQuotesFallBackWhenTheTypedOnesCannotWork() {
        assertEquals(listOf(4, 7, 8), rhythm("relax", "").map { it.seconds })
        assertEquals(listOf(6, 6), rhythm("own", "6, 0, 6").map { it.seconds })
        assertEquals(listOf(4, 4, 4, 4), rhythm("own", "0, 2").map { it.seconds })
        assertEquals("A friend", quotes("own", "Stay hungry - A friend").single().by)
        assertTrue(quotes("own", "").size > 1)
    }

    @Test
    fun thePetAndTheStackShowWhatMattersMost() {
        assertEquals(Mood.WAITING, mood(PetSignals(waiting = true, failing = true, music = true)))
        assertEquals(Mood.SLEEPY, mood(PetSignals(quiet = true)))
        val kinds = listOf(Kind.CLOCK, Kind.MEDIA, Kind.AGENTS)
        assertEquals(2, mattering(kinds, StackSignals(waiting = true, playing = true)))
        assertEquals(1, mattering(kinds, StackSignals(playing = true)))
        assertNull(mattering(kinds, StackSignals(failing = true)))
    }

    @Test
    fun pairingsAreSwitchedAndForgottenWithoutLosingTheOthers() {
        val first = Pc("Desk", "a", 1, "f1", "t1")
        val second = Pc("Laptop", "b", 2, "f2", "t2")
        val both = Paired().with(first).with(second)
        assertEquals(second, both.current)
        assertEquals(first, both.switched("f1").current)
        assertEquals(both, both.switched("unknown"))
        assertEquals(Paired(first), both.without("f2"))
        assertEquals(listOf(second), both.with(second).all.filter { it == second })
        assertEquals(Paired(), Paired(first).without("f1"))
    }

    @Test
    fun theStackHoldsOnlyWidgetsItKnows() {
        val stack = Tile(id = "s", kind = Kind.STACK, x = 0, y = 0)
        val board = Board(listOf(Page(id = "a", name = "Home", tiles = listOf(stack))))
        fun Board.stacked(names: List<String>) =
            apply(Json.parseToJsonElement("""{"op":"option","page":"a","tile":"s","key":"stack","value":[${names.joinToString { "\"$it\"" }}]}""").jsonObject)
        val filled = board.stacked(listOf("CLOCK", "MEDIA"))
        val children = filled.tileOf("s")!!.stack
        assertEquals(listOf(Kind.CLOCK, Kind.MEDIA), children.map { it.kind })
        assertEquals("Mine", filled.changeTile(children[1].id) { it.copy(name = "Mine") }.tileOf(children[1].id)?.name)
        assertEquals(children[1].id, filled.stacked(listOf("MEDIA")).tileOf("s")!!.stack.single().id)
        assertThrows(Refused::class.java) { board.stacked(listOf("STACK")) }
        assertThrows(Refused::class.java) { board.stacked(List(STACK_LIMIT + 1) { "CLOCK" }) }
    }

    @Test
    fun onlyTheWidgetAStackShowsIsWatched() {
        val media = Tile(kind = Kind.MEDIA, x = 0, y = 0)
        val docker = Tile(kind = Kind.DOCKER, x = 0, y = 0)
        val stack = Tile(id = "watched", kind = Kind.STACK, x = 0, y = 0, stack = listOf(media, docker))
        assertTrue("media" in Topics().plan(listOf(stack), slow = false).keys)
        shownInStacks["watched"] = docker.id
        val keys = Topics().plan(listOf(stack), slow = false).keys
        shownInStacks.remove("watched")
        assertTrue("docker" in keys)
        assertTrue("media" !in keys)
    }

    @Test
    fun lockedTabletsOpenNoOtherApps() {
        assertNotNull(launchRefusal(true, "Maps"))
        assertNull(launchRefusal(false, "Maps"))
    }

    @Test
    fun unitsFollowTheRegionUnlessChosen() {
        assertEquals(212, Units().temperature(100.0, "US"))
        assertEquals("16 km/h", Units().speed(16.0, "EG"))
        assertEquals("250 ml", Units().volume(250, "EG"))
    }
}
