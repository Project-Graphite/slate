package com.projectgraphite.slate

import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.link.Devices
import com.projectgraphite.slate.link.Obs
import com.projectgraphite.slate.link.ObsRun
import com.projectgraphite.slate.link.Playable
import com.projectgraphite.slate.link.Privacy
import com.projectgraphite.slate.link.PushedValue
import com.projectgraphite.slate.link.Endpoint
import com.projectgraphite.slate.link.lit
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.Bars
import com.projectgraphite.slate.widgets.does
import com.projectgraphite.slate.widgets.fallen
import com.projectgraphite.slate.widgets.gathered
import com.projectgraphite.slate.widgets.health
import com.projectgraphite.slate.widgets.lights
import com.projectgraphite.slate.widgets.studioReady
import com.projectgraphite.slate.widgets.time
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class StudioTest {
    @Test
    fun `a pushed value lights up only when it says so`() {
        listOf(JsonPrimitive(true), JsonPrimitive(2), JsonPrimitive("On"), JsonPrimitive("live")).forEach { assertEquals(it.toString(), true, lit(it)) }
        listOf(null, JsonPrimitive(false), JsonPrimitive(0), JsonPrimitive("off"), JsonPrimitive("idle")).forEach { assertEquals(it.toString(), false, lit(it)) }
    }

    @Test
    fun `on air shows what is heard, seen, recorded, live or pushed`() {
        val on = lights(Privacy(mic = listOf("Call", "Quiet"), camera = emptyList()), listOf("Quiet"), null, Obs(stream = ObsRun(on = true)), mapOf("door" to PushedValue(JsonPrimitive(1))), "door").filter { it.on }
        assertEquals(listOf("Mic", "Live", "door"), on.map { it.name })
        assertEquals(listOf("Mic", "Camera", "Recording", "Live"), lights(null, emptyList(), null, null, null, "  ").map { it.name })
    }

    @Test
    fun `the chosen microphone is found by part of its name`() {
        val devices = wire.decodeFromString(Devices.serializer(), """{"inputs":[{"id":"a","name":"Headset","default":true},{"id":"b","name":"Desk microphone"}]}""")
        assertEquals("a", devices.microphone("")?.id)
        assertEquals("b", devices.microphone("desk")?.id)
        assertNull(devices.microphone("webcam"))
        assertNull(Devices(inputs = listOf(Endpoint(id = "a"))).microphone(""))
    }

    @Test
    fun `bars gather bands and fall slowly`() {
        assertArrayEquals(floatArrayOf(0.5f, 1f), gathered(listOf(10, 50, 100, 0), 2), 0.001f)
        assertArrayEquals(floatArrayOf(0.5f, 0.5f), gathered(listOf(50), 2), 0.001f)
        val next = fallen(Bars(floatArrayOf(1f), floatArrayOf(1f)), floatArrayOf(0.2f), 0.1f)
        assertEquals(0.6f, next.heights[0], 0.001f)
        assertEquals(0.9f, next.peaks[0], 0.001f)
    }

    @Test
    fun `time left and stream health are said plainly`() {
        assertEquals(4_000L, Playable(since = 1_000, length = 5_000).left(2_000))
        assertNull(Playable(since = 1_000).left(2_000))
        assertEquals("1:05", ObsRun(since = 1_000).time(66_000))
        assertEquals("0:09", ObsRun(ms = 9_000, paused = true).time(66_000))
        assertEquals("4500 kbps, 0.5% dropped", ObsRun(kbps = 4_500, dropped = 5, total = 1_000).health())
        assertNull(ObsRun().health())
    }

    @Test
    fun `chosen keys keep their name`() {
        assertEquals("Scene Intro", studioReady(does("obs.scene", "name" to JsonPrimitive("Intro")))?.label)
        assertEquals("Desk mute", studioReady(does("console.toggle", "id" to JsonPrimitive("Strip[0]"), "what" to JsonPrimitive("Mute"), "name" to JsonPrimitive("Desk")))?.label)
        assertNull(studioReady(KeyAction.Do("audio.mute")))
    }
}
