package com.projectgraphite.slate.library

import com.projectgraphite.slate.link.MediaServer
import com.projectgraphite.slate.link.ServerPlaying
import com.projectgraphite.slate.link.positionAt
import com.projectgraphite.slate.link.shownPlaying
import com.projectgraphite.slate.link.wire
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.io.InputStream

class LibraryTest {
    private val server = MediaServer(
        ready = true,
        playing = listOf(ServerPlaying("a", name = "Kitchen", state = "paused"), ServerPlaying("b", name = "TV", state = "playing")),
    )

    @Test
    fun theChosenPlayerWinsOverTheOneThatPlays() {
        assertEquals("a", server.shownPlaying("kitchen")?.player)
        assertEquals("b", server.shownPlaying("")?.player)
        assertEquals("b", server.shownPlaying("Bedroom")?.player)
        assertNull(MediaServer().shownPlaying(""))
    }

    @Test
    fun aPositionMovesOnlyWhilePlayingAndStopsAtTheEnd() {
        val playing = ServerPlaying("a", state = "playing", position = 1_000, duration = 5_000, at = 100)
        assertEquals(3_000, playing.positionAt(2_100))
        assertEquals(5_000, playing.positionAt(60_000))
        assertEquals(1_000, playing.copy(state = "paused", at = null).positionAt(60_000))
    }

    @Test
    fun whatTheAgentSendsIsUnderstood() {
        val sent = """{"ready":true,"players":[],"playing":[{"player":"p","state":"paused","at":null,"volume":null,"audio":[{"id":"5","title":"English","on":true}]}],"continuing":[{"id":"item:1","title":"A","progress":null}],"latest":[]}"""
        val read = wire.decodeFromString(MediaServer.serializer(), sent)
        assertEquals("5", read.playing.single().audio.single().id)
        assertEquals("item:1", read.continuing.single().id)
    }

    @Test
    fun gainIsClippedAndAMutedMicrophoneSendsSilence() {
        val loud = shortArrayOf(20_000, -20_000, 100)
        assertEquals(100, shape(loud, 3, 400, false))
        assertArrayEquals(shortArrayOf(Short.MAX_VALUE, Short.MIN_VALUE, 400), loud)
        assertEquals(0, shape(loud, 3, 400, true))
        assertArrayEquals(shortArrayOf(0, 0, 0), loud)
    }

    @Test
    fun soundArrivingInPiecesIsPlayedInWholeFrames() {
        val pieces = ArrayDeque(listOf(3, 2, 6))
        var next = 0
        val input = object : InputStream() {
            override fun read(): Int = -1

            override fun read(into: ByteArray, offset: Int, length: Int): Int {
                val size = pieces.removeFirstOrNull() ?: return -1
                repeat(size) { into[offset + it] = next++.toByte() }
                return size
            }
        }
        val played = mutableListOf<Byte>()
        pour(input, 4) { sound, length ->
            assertEquals(0, length % 4)
            played += sound.take(length)
        }
        assertEquals((0 until 8).map { it.toByte() }, played)
    }

    @Test
    fun slatesOwnPlayerIsNeverShownAndTheOneThatPlaysComesFirst() {
        val sessions = listOf("slate" to true, "radio" to false, "music" to true)
        assertEquals("music", chosenSession(sessions, "slate", { it.first }, { it.second })?.first)
        assertNull(chosenSession(sessions.take(1), "slate", { it.first }, { it.second }))
    }
}
