package com.projectgraphite.slate

import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.Units
import com.projectgraphite.slate.board.plan
import com.projectgraphite.slate.board.shownInStacks
import com.projectgraphite.slate.link.Paired
import com.projectgraphite.slate.link.Pc
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.tools.Mood
import com.projectgraphite.slate.tools.PetSignals
import com.projectgraphite.slate.tools.StackSignals
import com.projectgraphite.slate.tools.mattering
import com.projectgraphite.slate.tools.mood
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DeskTest {
    @Test
    fun thePetAndTheStackShowWhatMattersMost() {
        assertEquals(Mood.HOT, mood(PetSignals(hot = true, music = true)))
        assertEquals(Mood.SLEEPY, mood(PetSignals(quiet = true)))
        val kinds = listOf(Kind.CLOCK, Kind.MEDIA, Kind.TIMER)
        assertEquals(2, mattering(kinds, StackSignals(timing = true, playing = true)))
        assertEquals(1, mattering(kinds, StackSignals(playing = true)))
        assertNull(mattering(kinds, StackSignals(batteryLow = true)))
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
    fun onlyTheWidgetAStackShowsIsWatched() {
        val media = Tile(kind = Kind.MEDIA, x = 0, y = 0)
        val weather = Tile(kind = Kind.WEATHER, x = 0, y = 0)
        val stack = Tile(id = "watched", kind = Kind.STACK, x = 0, y = 0, stack = listOf(media, weather))
        assertTrue("media" in Topics().plan(listOf(stack), slow = false).keys)
        shownInStacks["watched"] = weather.id
        val keys = Topics().plan(listOf(stack), slow = false).keys
        shownInStacks.remove("watched")
        assertTrue("weather" in keys)
        assertTrue("media" !in keys)
    }

    @Test
    fun unitsFollowTheRegionUnlessChosen() {
        assertEquals(212, Units().temperature(100.0, "US"))
        assertEquals("16 km/h", Units().speed(16.0, "EG"))
        assertEquals("250 ml", Units().volume(250, "EG"))
    }
}
