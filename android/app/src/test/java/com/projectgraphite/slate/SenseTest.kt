package com.projectgraphite.slate

import com.projectgraphite.slate.library.Seen
import com.projectgraphite.slate.library.SeenAnswer
import com.projectgraphite.slate.library.SeenThing
import com.projectgraphite.slate.sense.Force
import com.projectgraphite.slate.sense.GRID_HEIGHT
import com.projectgraphite.slate.sense.GRID_WIDTH
import com.projectgraphite.slate.sense.Knocks
import com.projectgraphite.slate.sense.Picture
import com.projectgraphite.slate.sense.Posture
import com.projectgraphite.slate.sense.STANDARD
import com.projectgraphite.slate.sense.Sight
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import kotlin.math.exp
import kotlin.math.sin
import kotlin.random.Random

private val STAND = Force(-7.8f, 0f, 5.99f)

class SenseTest {
    private val random = Random(7)

    private fun shaken(at: Long, hits: Map<Long, Float>): Force {
        val noise = { (random.nextFloat() - 0.5f) * 0.012f }
        val hit = hits.entries.sumOf { (start, strength) -> if (at < start) 0.0 else exp(-(at - start) / 40.0) * sin((at - start) * 0.9) * strength }.toFloat()
        return Force(STAND.x + noise(), STAND.y + noise(), STAND.z + noise() + hit)
    }

    private fun knocked(hits: Map<Long, Float>, touched: Long? = null): List<String> {
        val told = mutableListOf<String>()
        val knocks = Knocks(STANDARD) { told += it }
        for (at in 0L..6_000L step 5) {
            if (at == touched) knocks.touched(at)
            knocks.feel(at, shaken(at, hits))
        }
        return told
    }

    private fun knocked(vararg hits: Long, strength: Float = 12f, touched: Long? = null) = knocked(hits.associateWith { strength }, touched)

    @Test
    fun `two or three even knocks count and anything else does not`() {
        assertEquals(listOf("double knock"), knocked(2_000, 2_250))
        assertEquals(listOf("triple knock"), knocked(2_000, 2_250, 2_500))
        assertEquals(emptyList<String>(), knocked())
        assertEquals(emptyList<String>(), knocked(2_000))
        assertEquals(emptyList<String>(), knocked(2_000, 2_200, 2_400, 2_600, 2_800))
        assertEquals(emptyList<String>(), knocked(2_000, 2_200, 2_650))
    }

    @Test
    fun `loud bass and a mug that bounces are no knocks`() {
        assertEquals(emptyList<String>(), knocked(2_000, 2_250, strength = 1f))
        assertEquals(emptyList<String>(), knocked(mapOf(2_000L to 20f, 2_250L to 7f)))
    }

    @Test
    fun `a touch on the screen is no knock`() = assertEquals(emptyList<String>(), knocked(2_000, 2_250, touched = 2_100))

    @Test
    fun `the device knows how it lies and when it is taken`() {
        val told = mutableListOf<String>()
        val posture = Posture { told += it }
        var at = 0L
        fun feel(millis: Int, base: Force, shake: Float) = repeat(millis / 5) {
            at += 5
            posture.feel(at, Force(base.x + (random.nextFloat() - 0.5f) * shake, base.y + (random.nextFloat() - 0.5f) * shake, base.z + (random.nextFloat() - 0.5f) * shake))
        }
        feel(5_000, STAND, 0.01f)
        assertEquals(emptySet<String>(), posture.states)
        feel(5_000, STAND, 3f)
        assertEquals(emptySet<String>(), posture.states)
        assertEquals(emptyList<String>(), told)
        feel(3_000, Force(-5f, 3f, 7.9f), 0.5f)
        assertEquals(setOf("held"), posture.states)
        assertEquals(listOf("moved"), told)
        feel(5_000, STAND, 0.01f)
        assertEquals(emptySet<String>(), posture.states)
        feel(5_000, Force(0f, 0f, -9.8f), 0.01f)
        assertEquals(setOf("face down"), posture.states)
    }

    private fun room(hand: Float? = null, light: Float = 90f) = Picture(
        GRID_WIDTH, GRID_HEIGHT,
        FloatArray(GRID_WIDTH * GRID_HEIGHT) { cell ->
            val across = (cell % GRID_WIDTH + 0.5f) / GRID_WIDTH
            if (hand != null && across in hand - 0.15f..hand + 0.15f) light + 70 else light + cell % 7 * 4
        },
    )

    private val dark = Picture(1, 1, floatArrayOf(4f))

    private class Watched(sensitivity: Int = STANDARD) {
        val sight = Sight(sensitivity)
        var at = 0L
        var sightings = 0

        fun see(count: Int, picture: Picture, hidden: Boolean = false) = repeat(count) {
            at += 100
            sight.see(at, picture, hidden) { sightings-- > 0 }
        }
    }

    private fun Watched.stir(seconds: Int) = repeat(seconds * 10) { see(1, room(hand = at % 1_700 / 1_700f)) }

    @Test
    fun `movement says you are there until the picture stands still`() = Watched().run {
        stir(3)
        assertEquals(false, sight.present)
        stir(300)
        assertEquals(true, sight.present)
        see(120, room())
        assertEquals(false, sight.present)
        stir(1)
        assertEquals(true, sight.present)
        see(1_400, room())
        stir(1)
        assertEquals(false, sight.present)
    }

    @Test
    fun `a light or a monitor that goes on or off is no movement`() = Watched().run {
        repeat(20) { see(5, room(light = if (it % 2 == 0) 90f else 40f)) }
        assertEquals(false, sight.present)
        see(50, room(hand = 0.5f))
        assertEquals(false, sight.present)
        see(50, room())
        assertEquals(false, sight.present)
    }

    @Test
    fun `a look is a face and lasts until you look away`() = Watched().run {
        sightings = 9
        see(50, room())
        assertEquals(9, sightings)
        sightings = 0
        stir(6)
        assertEquals(false to true, sight.looking to sight.present)
        sightings = 3
        see(7, room())
        assertEquals(true, sight.looking)
        see(20, room())
        assertEquals(true, sight.looking)
        see(20, room())
        assertEquals(false, sight.looking)
    }

    @Test
    fun `a face seen once in passing is no look`() = Watched().run {
        stir(6)
        repeat(60) {
            sightings = 1
            see(10, room())
            assertEquals(false, sight.looking)
        }
    }

    @Test
    fun `the sensitivity says how many sightings make a look`() = (1..5).forEach { sensitivity ->
        Watched(sensitivity).run {
            stir(8)
            sightings = 5 - sensitivity
            see(20, room())
            assertEquals(false, sight.looking)
            sightings = 6 - sensitivity
            see(11, room())
            assertEquals(true, sight.looking)
        }
    }

    @Test
    fun `a face keeps you there while you sit still`() = Watched().run {
        stir(6)
        sightings = 9_999
        see(600, room())
        assertEquals(true to true, sight.looking to sight.present)
    }

    @Test
    fun `a hidden camera and a dark room say nothing`() = Watched().run {
        stir(6)
        sightings = 9
        see(5, room())
        see(1, room(), hidden = true)
        assertEquals(false to null, sight.looking to sight.present)
        see(1, dark)
        assertNull(sight.present)
    }

    @Test
    fun `after the dark you get a moment to be seen but an empty room stays empty`() = Watched().run {
        stir(6)
        see(3_000, dark)
        see(50, room())
        assertEquals(true, sight.present)
        see(60, room())
        assertEquals(false, sight.present)
        see(3_000, dark)
        assertEquals(false, sight.present)
        see(1, room())
        assertEquals(false, sight.present)
    }

    @Test
    fun `what the camera recognises becomes names for rules and words for you`() {
        val seen = Seen(
            listOf(SeenThing("person", 0.9f), SeenThing("person", 0.7f), SeenThing("cup", 0.65f), SeenThing("dog", 0.4f)),
            mapOf("situation" to SeenAnswer("reading", 0.8f)),
        )
        assertEquals(setOf("person", "people", "cup", "reading"), seen.names(0.6f))
        assertEquals("I see: person ×2, cup, reading", seen.words(0.6f))
        assertEquals(setOf("person"), seen.names(0.85f))
        val usual = Seen(answers = mapOf("situation" to SeenAnswer("nothing", 0.99f)))
        assertEquals(emptySet<String>(), usual.names(0.6f))
        assertEquals("I see: nothing I recognise", usual.words(0.6f))
    }

    @Test
    fun `a turned picture keeps its corners`() {
        val picture = Picture(3, 2, floatArrayOf(1f, 2f, 3f, 4f, 5f, 6f))
        assertEquals(listOf(4f, 1f, 5f, 2f, 6f, 3f), picture.turned(90).light.toList())
        assertEquals(listOf(6f, 5f, 4f, 3f, 2f, 1f), picture.turned(180).light.toList())
        assertEquals(listOf(3f, 6f, 2f, 5f, 1f, 4f), picture.turned(270).light.toList())
        assertEquals(2, picture.turned(90).width)
    }
}
