package com.projectgraphite.slate

import com.projectgraphite.slate.link.Game
import com.projectgraphite.slate.widgets.arranged
import com.projectgraphite.slate.widgets.playedFor
import org.junit.Assert.assertEquals
import org.junit.Test

class GamesTest {
    private val games = listOf(
        Game("steam:1", "beta", "steam", played = 10),
        Game("nvidia:Alpha", "Alpha", "nvidia"),
        Game("steam:2", "Gamma", "steam", played = 20),
    )

    @Test
    fun gamesAreSearchedSortedAndFilteredBySource() {
        assertEquals(listOf("Gamma", "beta", "Alpha"), games.arranged().map { it.name })
        assertEquals(listOf("Alpha", "beta", "Gamma"), games.arranged(order = "name").map { it.name })
        assertEquals(listOf("Alpha"), games.arranged(source = "nvidia").map { it.name })
        assertEquals(listOf("Gamma"), games.arranged(query = " gam ").map { it.name })
    }

    @Test
    fun theLastPlayedComeFirstWhicheverSourceTheyAreFrom() {
        val mixed = listOf(
            Game("steam:1", "Old", "steam", played = 10),
            Game("other:a", "Never", "other"),
            Game("xbox:b", "Newest", "xbox", played = 30),
            Game("riot:c", "Newer", "riot", played = 20),
        )
        assertEquals(listOf("Newest", "Newer", "Old", "Never"), mixed.arranged().map { it.name })
    }

    @Test
    fun aRunningGameSaysHowLong() {
        assertEquals("0 min", playedFor(-5_000))
        assertEquals("1 h 5 min", playedFor(3_900_000))
    }
}
