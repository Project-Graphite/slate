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
import com.projectgraphite.slate.tools.Mood
import com.projectgraphite.slate.tools.PetSignals
import com.projectgraphite.slate.tools.StackSignals
import com.projectgraphite.slate.tools.inWords
import com.projectgraphite.slate.tools.mattering
import com.projectgraphite.slate.tools.mood
import com.projectgraphite.slate.tools.moonAt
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
import java.time.LocalTime

class DeskTest {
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
