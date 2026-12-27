package com.projectgraphite.slate

import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.link.Spotify
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.ui.driftAt
import com.projectgraphite.slate.ui.nextRows
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class AlbumWallTest {
    @Test
    fun theWallDriftsSlowlyAndNeverFar() {
        val steps = (0..20_000L).map { driftAt(it * 100) }
        assertTrue(steps.all { abs(it.across) <= 1f && abs(it.down) <= 1f })
        assertTrue(steps.zipWithNext().all { (one, next) -> abs(one.across - next.across) < 0.02f && abs(one.down - next.down) < 0.02f })
        assertTrue(steps.maxOf { it.across } > 0.9f && steps.minOf { it.across } < -0.9f)
    }

    @Test
    fun onlyAsManyNextSongsShowAsFit() {
        assertEquals(0, nextRows(20.dp, 5))
        assertEquals(3, nextRows(900.dp, 5))
        assertEquals(1, nextRows(900.dp, 1))
        assertEquals(0, nextRows(900.dp, 0))
    }

    @Test
    fun theLargeCoverIsOptional() {
        assertEquals("", wire.decodeFromString(Spotify.serializer(), """{"title":"Song"}""").cover)
        assertEquals("https://i.scdn.co/a", wire.decodeFromString(Spotify.serializer(), """{"title":"Song","cover":"https://i.scdn.co/a"}""").cover)
    }
}
