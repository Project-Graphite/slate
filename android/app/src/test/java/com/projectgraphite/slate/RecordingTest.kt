package com.projectgraphite.slate

import com.projectgraphite.slate.sense.Force
import com.projectgraphite.slate.sense.Picture
import com.projectgraphite.slate.sense.Recording
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.nio.ByteBuffer
import java.util.Base64
import java.util.zip.GZIPInputStream

class RecordingTest {
    private val recording = Recording()
    private var at = 0L

    private fun second(jolt: Float = 0f, more: () -> Unit = {}) {
        repeat(200) {
            at += 5
            recording.feel(at, Force(-7.8f, 0f, if (it == 100) 6f + jolt else 6f))
        }
        more()
        recording.next(at, setOf("held"), present = null, touched = false)
    }

    private fun lines(): List<JsonObject> = GZIPInputStream(Base64.getDecoder().decode(recording.pack()).inputStream()).bufferedReader().readLines().map { Json.parseToJsonElement(it).jsonObject }

    private fun JsonObject.bytes(key: String) = Base64.getDecoder().decode(getValue(key).jsonPrimitive.content)

    @Test
    fun `every reading is kept only around a jolt`() {
        for (jolt in listOf(0f, 0f, 0f, 5f, 0f, 0f, 0f)) second(jolt)
        val lines = lines()
        assertEquals(listOf(1_000, 2_000, 3_000, 4_000, 5_000, 6_000), lines.map { it.getValue("at").jsonPrimitive.content.toInt() })
        assertEquals(listOf(false, false, true, true, true, false), lines.map { "forces" in it })
        assertEquals(5.0, lines[3].getValue("jolt").jsonPrimitive.content.toDouble(), 0.01)
        val forces = ByteBuffer.wrap(lines[3].bytes("forces")).asShortBuffer()
        assertEquals(200 * 4, forces.remaining())
        assertEquals(listOf<Short>(500, -3_900, 0, 5_500), List(4) { forces[100 * 4 + it] })
        assertNull(recording.pack())
    }

    @Test
    fun `a second says what the camera and the other sensors gave`() {
        second {
            recording.read("light", floatArrayOf(37.5f))
            recording.read("grip", floatArrayOf(Float.NaN))
            repeat(9) { recording.see(Picture(2, 1, floatArrayOf(12f, 240f)), moving = it > 6) }
            recording.search(false)
            recording.search(true)
            recording.hear("moved")
        }
        repeat(2) { second() }
        val (first, next) = lines()
        assertEquals(listOf(12, 240), first.bytes("picture").map { it.toInt() and 0xff })
        assertEquals(listOf("9", "2", "2", "1"), listOf("pictures", "moving", "searches", "faces").map { first.getValue(it).jsonPrimitive.content })
        assertEquals("moved", first.getValue("heard").jsonArray.single().jsonPrimitive.content)
        assertEquals("null", first.getValue("present").toString())
        assertEquals("37.5", next.getValue("read").jsonObject.getValue("light").jsonArray.single().jsonPrimitive.content)
        assertEquals(false, "picture" in next)
    }
}