package com.projectgraphite.slate

import com.projectgraphite.slate.sense.Force
import com.projectgraphite.slate.sense.GRID_HEIGHT
import com.projectgraphite.slate.sense.GRID_WIDTH
import com.projectgraphite.slate.sense.Grip
import com.projectgraphite.slate.sense.HEARING_RATE
import com.projectgraphite.slate.sense.HEARING_STEP
import com.projectgraphite.slate.sense.Hearing
import com.projectgraphite.slate.sense.Knocks
import com.projectgraphite.slate.sense.LightSigns
import com.projectgraphite.slate.sense.Magnet
import com.projectgraphite.slate.sense.Picture
import com.projectgraphite.slate.sense.Posture
import com.projectgraphite.slate.sense.STANDARD
import com.projectgraphite.slate.sense.Sight
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.PI
import kotlin.math.exp
import kotlin.math.sin
import kotlin.random.Random

private val STAND = Force(-7.8f, 0f, 5.99f)

class SenseTest {
    private val random = Random(7)

    private fun shaken(at: Long, hits: List<Long>, strength: Float): Force {
        val noise = { (random.nextFloat() - 0.5f) * 0.012f }
        val hit = hits.sumOf { start -> if (at < start) 0.0 else exp(-(at - start) / 12.0) * sin((at - start) * 0.9) * strength }.toFloat()
        return Force(STAND.x + noise(), STAND.y + noise(), STAND.z + noise() + hit)
    }

    private fun knocked(vararg hits: Long, strength: Float = 0.6f, touched: Long? = null): List<String> {
        val told = mutableListOf<String>()
        val knocks = Knocks(STANDARD) { told += it }
        for (at in 0L..6_000L step 5) {
            if (at == touched) knocks.touched(at)
            knocks.feel(at, shaken(at, hits.toList(), strength))
        }
        return told
    }

    @Test
    fun `two or three even knocks count and anything else does not`() {
        assertEquals(listOf("double knock"), knocked(2_000, 2_250))
        assertEquals(listOf("triple knock"), knocked(2_000, 2_250, 2_500))
        assertEquals(emptyList<String>(), knocked())
        assertEquals(emptyList<String>(), knocked(2_000))
        assertEquals(emptyList<String>(), knocked(2_000, 2_200, 2_400, 2_600, 2_800))
        assertEquals(emptyList<String>(), knocked(2_000, 2_250, strength = 0.03f))
    }

    @Test
    fun `a hand on the frame differs from the stand that is always there`() {
        val grip = Grip()
        val recorded = listOf(0L to 10, 1_272_623L to 14, 1_278_637L to 6, 1_278_753L to 4, 1_279_446L to 12, 1_279_562L to 14, 1_285_462L to 6, 1_291_593L to 0, 1_292_172L to 4, 1_293_907L to 0, 1_298_302L to 4)
        assertEquals(listOf(false, true, false, false, true, true, false, false, true, false, true), recorded.map { (at, near) -> grip.feel(at, near) })
        assertFalse(Grip().feel(38_274_835, 14))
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
        feel(3_000, Force(-5f, 3f, 7.9f), 0.5f)
        assertTrue("held" in posture.states)
        assertEquals(listOf("moved"), told)
        feel(5_000, STAND, 0.01f)
        assertEquals(emptySet<String>(), posture.states)
        feel(5_000, Force(0f, 0f, -9.8f), 0.01f)
        assertEquals(setOf("face down"), posture.states)
        feel(5_000, Force(0f, 0f, 9.8f), 0.01f)
        assertEquals(setOf("flat"), posture.states)
    }

    @Test
    fun `each side of a magnet is its own state`() {
        val magnet = Magnet(STANDARD)
        val earth = Force(20f, -10f, 35f)
        for (at in 0L..2_000L step 50) magnet.feel(at, earth)
        assertNull(magnet.state)
        for (at in 2_050L..4_000L step 50) magnet.feel(at, Force(20f, -10f, 335f))
        assertEquals("magnet a", magnet.state)
        for (at in 4_050L..5_000L step 50) magnet.feel(at, earth)
        assertNull(magnet.state)
        for (at in 5_050L..7_000L step 50) magnet.feel(at, Force(20f, -10f, -265f))
        assertEquals("magnet b", magnet.state)
        for (at in 7_050L..9_000L step 50) magnet.feel(at, Force(-20f, 10f, 35f))
        assertNull(magnet.state)
    }

    private fun lit(vararg parts: Pair<Int, Float>, touchAt: Long? = null): Pair<List<String>, LightSigns> {
        val told = mutableListOf<String>()
        val light = LightSigns(STANDARD) { told += it }
        var at = 0L
        for ((millis, lux) in parts) repeat(millis / 100) {
            at += 100
            if (touchAt == at) light.touched()
            light.see(at, lux)
        }
        return told to light
    }

    @Test
    fun `a hand over the light sensor is a wave or a hover`() {
        assertEquals(listOf("wave"), lit(5_000 to 18f, 300 to 4f, 3_000 to 18f).first)
        assertEquals(listOf("hover"), lit(5_000 to 18f, 1_800 to 3f, 3_000 to 18f).first)
        assertEquals(emptyList<String>(), lit(5_000 to 18f, 300 to 4f, 3_000 to 18f, touchAt = 5_500).first)
        assertEquals(emptyList<String>(), lit(5_000 to 18f, 300 to 15f, 3_000 to 18f).first)
    }

    @Test
    fun `lights are told apart from dusk`() {
        val (off, dark) = lit(5_000 to 40f, 9_000 to 0f)
        assertEquals(listOf("lights off"), off)
        assertTrue(dark.dark)
        val (on, bright) = lit(5_000 to 0f, 4_000 to 60f)
        assertEquals(listOf("lights on"), on)
        assertFalse(bright.dark)
        assertEquals(60f, bright.usual!!, 1f)
        val dusk = (200 downTo 1).map { 500 to it.toFloat() }.toTypedArray()
        assertEquals(emptyList<String>(), lit(*dusk).first)
    }

    private fun heard(seconds: Double, clip: ((ShortArray) -> Unit)? = null, wave: (Double) -> Double): Pair<List<String>, Hearing> {
        val told = mutableListOf<String>()
        val hearing = Hearing(STANDARD, clip) { name, detail -> told += "$name $detail".trim() }
        val samples = ShortArray(HEARING_STEP)
        for (block in 0 until (seconds * HEARING_RATE / HEARING_STEP).toInt()) {
            for (at in samples.indices) {
                val time = (block * HEARING_STEP + at) / HEARING_RATE.toDouble()
                samples[at] = ((wave(time) + (random.nextDouble() - 0.5) * 0.002).coerceIn(-1.0, 1.0) * 32_767).toInt().toShort()
            }
            hearing.hear(samples)
        }
        return told to hearing
    }

    private fun burst(time: Double, at: Double, fade: Double) = if (time < at) 0.0 else exp(-(time - at) / fade)

    private fun clap(time: Double, vararg at: Double) = at.sumOf { burst(time, it, 0.012) } * (random.nextDouble() - 0.5) * 1.4

    private fun thump(time: Double, vararg at: Double) = at.sumOf { burst(time, it, 0.025) } * sin(2 * PI * 170 * time) * 0.6

    private fun tone(time: Double, pitch: Double, length: Double, starts: List<Double>) = if (starts.any { time in it..it + length }) sin(2 * PI * pitch * time) * 0.2 else 0.0

    @Test
    fun `two claps count and one or three do not`() {
        assertEquals(listOf("double clap"), heard(5.0) { clap(it, 2.0, 2.35) }.first)
        assertEquals(emptyList<String>(), heard(5.0) { clap(it, 2.0) }.first)
        assertEquals(emptyList<String>(), heard(5.0) { clap(it, 2.0, 2.3, 2.6) }.first)
    }

    @Test
    fun `a knock on the door is lower than a clap`() = assertEquals(listOf("door knock"), heard(5.0) { thump(it, 2.0, 2.3, 2.6) }.first)

    @Test
    fun `an appliance beeps and a smoke alarm has its own pattern`() {
        assertEquals(listOf("beeps 5 beeps"), heard(9.0) { tone(it, 2_050.0, 0.2, List(5) { count -> 1.0 + count * 0.6 }) }.first)
        assertEquals(emptyList<String>(), heard(5.0) { tone(it, 2_050.0, 0.2, listOf(1.0)) }.first)
        val cycles = List(4) { cycle -> List(3) { beep -> 1.0 + cycle * 4 + beep } }.flatten()
        assertEquals(listOf("smoke alarm"), heard(20.0) { tone(it, 3_100.0, 0.5, cycles) }.first)
        assertEquals(listOf("beeps 3 beeps"), heard(12.0) { tone(it, 3_100.0, 0.5, listOf(1.0, 2.0, 3.0)) }.first)
    }

    @Test
    fun `a whistle goes up or down`() {
        val glide = { from: Double, to: Double -> { time: Double ->
            val part = (time - 2.0) / 0.6
            if (part !in 0.0..1.0) 0.0 else sin(2 * PI * (from * (time - 2) + (to - from) * part * (time - 2) / 2)) * 0.3
        } }
        assertEquals(listOf("whistle up"), heard(5.0, wave = glide(1_000.0, 1_800.0)).first)
        assertEquals(listOf("whistle down"), heard(5.0, wave = glide(1_800.0, 1_000.0)).first)
        assertEquals(emptyList<String>(), heard(5.0, wave = glide(1_500.0, 1_520.0)).first)
    }

    private fun speech(time: Double, from: Double, to: Double) =
        if (time !in from..to) 0.0 else (1..12).sumOf { sin(2 * PI * 130 * it * time) / it } * 0.12 * (0.6 + 0.4 * sin(2 * PI * 4 * time))

    @Test
    fun `talking is a state and a short sentence becomes one clip`() {
        val clips = mutableListOf<ShortArray>()
        assertTrue("talking" in heard(6.0) { speech(it, 2.0, 6.0) }.second.states)
        assertFalse("talking" in heard(6.0) { 0.0 }.second.states)
        heard(6.0, clips::add) { speech(it, 2.0, 3.2) }
        assertEquals(1, clips.size)
        assertTrue(clips.single().size in HEARING_RATE..HEARING_RATE * 4)
        clips.clear()
        heard(12.0, clips::add) { speech(it, 2.0, 9.0) }
        assertEquals(0, clips.size)
    }

    @Test
    fun `a loud room is loud and a quiet one is not`() {
        assertTrue("loud" in heard(6.0) { (random.nextDouble() - 0.5) * 0.9 }.second.states)
        val quiet = heard(6.0) { 0.0 }.second
        assertFalse("loud" in quiet.states)
        assertTrue(quiet.loudness < 45)
    }

    private fun room(hand: Float? = null, light: Float = 90f) = Picture(
        GRID_WIDTH, GRID_HEIGHT,
        FloatArray(GRID_WIDTH * GRID_HEIGHT) { cell ->
            val across = (cell % GRID_WIDTH + 0.5f) / GRID_WIDTH
            if (hand != null && across in hand - 0.15f..hand + 0.15f) light + 70 else light + cell % 7 * 4
        },
    )

    @Test
    fun `a hand that crosses the picture is a swipe the way you see it`() {
        fun swiped(from: Float, to: Float): List<String> {
            val told = mutableListOf<String>()
            val sight = Sight(STANDARD) { told += it }
            repeat(10) { sight.see(it * 100L, room(), emptyList(), false) }
            repeat(6) { sight.see(1_000L + it * 100, room(from + (to - from) * it / 5), emptyList(), false) }
            repeat(10) { sight.see(1_600L + it * 100, room(), emptyList(), false) }
            return told
        }
        assertEquals(listOf("swipe right"), swiped(0.9f, 0.1f))
        assertEquals(listOf("swipe left"), swiped(0.1f, 0.9f))
        assertEquals(emptyList<String>(), swiped(0.5f, 0.55f))
    }

    @Test
    fun `a face says you are there and a dark room says nothing`() {
        val sight = Sight(STANDARD) {}
        sight.see(0, room(), listOf(0.2f), false)
        assertEquals(true, sight.present)
        sight.see(200_000, room(), emptyList(), false)
        assertEquals(false, sight.present)
        sight.see(200_100, room(), listOf(0.2f), true)
        assertNull(sight.present)
        sight.see(200_200, Picture(1, 1, floatArrayOf(4f)), emptyList(), false)
        assertNull(sight.present)
    }

    @Test
    fun `a second face, a face that is too close and a covered camera are states`() {
        val sight = Sight(STANDARD) {}
        var at = 0L
        fun see(count: Int, picture: Picture, vararg faces: Float) = repeat(count) {
            at += 100
            sight.see(at, picture, faces.toList(), false)
        }
        see(320, room(), 0.2f)
        assertEquals(emptySet<String>(), sight.states)
        see(15, room(), 0.2f, 0.12f)
        assertEquals(setOf("second person"), sight.states)
        see(30, room(), 0.36f)
        assertEquals(setOf("too close"), sight.states)
        see(20, room(), 0.2f)
        assertEquals(emptySet<String>(), sight.states)
        see(6, Picture(GRID_WIDTH, GRID_HEIGHT, FloatArray(GRID_WIDTH * GRID_HEIGHT) { 6f }))
        assertEquals(setOf("covered"), sight.states)
        see(8, room())
        assertEquals(emptySet<String>(), sight.states)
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
