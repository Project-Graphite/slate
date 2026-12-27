package com.projectgraphite.slate

import com.projectgraphite.slate.link.LeavingNow
import com.projectgraphite.slate.link.SensesState
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.sense.Force
import com.projectgraphite.slate.sense.GRID_HEIGHT
import com.projectgraphite.slate.sense.GRID_WIDTH
import com.projectgraphite.slate.sense.Picture
import com.projectgraphite.slate.sense.Posture
import com.projectgraphite.slate.sense.Recognised
import com.projectgraphite.slate.sense.STANDARD
import com.projectgraphite.slate.sense.Sight
import com.projectgraphite.slate.tools.CardButton
import com.projectgraphite.slate.tools.CardTone
import com.projectgraphite.slate.ui.card
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.random.Random

private const val SEAT = 6
private const val OUT = 40

class LeavingTest {
    private class Room {
        private val random = Random(11)
        val sight = Sight(STANDARD)
        var at = 1_000_000L
        var light = 90f

        private fun picture(person: Int?, hand: Boolean) = Picture(
            GRID_WIDTH, GRID_HEIGHT,
            FloatArray(GRID_WIDTH * GRID_HEIGHT) { cell ->
                val (across, down) = cell % GRID_WIDTH to cell / GRID_WIDTH
                val body = person != null && across in person..person + 4 && down >= 3
                val waves = hand && body && down in 8..9 && across < person!! + 3
                light + across * 3 + (if (body) 45 else 0) + (if (waves) 20 else 0) + random.nextFloat()
            },
        )

        fun see(seconds: Int, hidden: Boolean = false, hand: (Long) -> Boolean = { false }, person: (Long) -> Int?) {
            val began = at
            while (at < began + seconds * 1_000L) {
                at += sight.every
                sight.see(at, picture(person(at - began), hand(at - began)), hidden) { false }
            }
        }

        fun work(seconds: Int) = see(seconds, hand = { it / 1_000 % 2 == 0L }) { SEAT }

        fun walkOut() = see(3) { SEAT + (it / 250).toInt() }

        fun nobody(seconds: Int) = see(seconds) { null }
    }

    private fun room(run: Room.() -> Unit) = Room().run(run)

    @Test
    fun `whoever walks out of the picture has left within seconds`() = room {
        work(60)
        assertTrue(sight.knows)
        assertNull(sight.left)
        val began = at
        walkOut()
        nobody(7)
        assertTrue("${sight.left}", sight.left!! in began..began + 5_000)
        assertFalse(sight.unseen)
        val left = sight.left
        nobody(3_600)
        assertEquals(left to false, sight.left to sight.present)
        assertEquals(1_000L, sight.every)
    }

    @Test
    fun `somebody who sits still and reads has not left`() = room {
        work(60)
        repeat(60) { minute ->
            light = if (minute % 10 < 5) 90f else 60f
            see(60) { SEAT }
            assertNull("minute $minute", sight.left)
        }
    }

    @Test
    fun `a page that turns now and then shows that you are there`() = room {
        work(30)
        see(600, hand = { it % 20_000 < 1_000 }) { SEAT }
        assertNull(sight.left)
    }

    @Test
    fun `a camera that never saw you and one that is covered or in the dark say nothing`() {
        room {
            nobody(3_600)
            assertEquals(null to false, sight.left to sight.knows)
        }
        room {
            work(60)
            walkOut()
            nobody(10)
            assertNotNull(sight.left)
            light = -60f
            nobody(1)
            assertNull(sight.left)
            nobody(600)
            assertNull(sight.left)
        }
        room {
            work(60)
            see(600, hidden = true) { null }
            assertEquals(null to false, sight.left to sight.knows)
        }
    }

    @Test
    fun `an empty seat is noticed when the camera opens too late to see you go`() = room {
        work(60)
        at += 30_000
        sight.open(at, met = true)
        val opened = at
        nobody(14)
        assertNull(sight.left)
        nobody(3)
        assertEquals(opened to true, sight.left to sight.unseen)
        sight.open(at, met = true)
        see(3_600) { SEAT }
        assertNull(sight.left)
    }

    @Test
    fun `coming back is seen and one flicker is not`() = room {
        work(60)
        walkOut()
        nobody(300)
        assertNotNull(sight.left)
        light = 40f
        nobody(20)
        assertNotNull(sight.left)
        see(3) { OUT - (it / 100).toInt() }
        assertNull(sight.left)
        work(5)
        assertEquals(true, sight.present)
    }

    @Test
    fun `after a stay nobody is gone until the camera saw you in your seat again`() = room {
        work(60)
        walkOut()
        nobody(10)
        assertNotNull(sight.left)
        sight.stay(at)
        repeat(20) {
            nobody(60)
            work(2)
            nobody(60)
            assertNull(sight.left)
        }
        work(60)
        walkOut()
        nobody(10)
        assertNotNull(sight.left)
    }

    @Test
    fun `a stay long after you were back teaches nothing`() = room {
        work(60)
        walkOut()
        nobody(10)
        work(60)
        sight.stay(at)
        walkOut()
        nobody(10)
        assertNotNull(sight.left)
    }

    @Test
    fun `the camera looks more often only while something happens`() = room {
        nobody(20)
        assertEquals(500L, sight.every)
        work(5)
        assertEquals(250L, sight.every)
    }

    @Test
    fun `twenty readings a second are enough to know how the device lies`() {
        val random = Random(3)
        val told = mutableListOf<String>()
        val posture = Posture { told += it }
        val force = Force(0f, 0f, 0f)
        var at = 0L
        fun feel(x: Float, y: Float, z: Float, shake: Float) = repeat(100) {
            at += 50
            val push = { (random.nextFloat() - 0.5f) * shake }
            posture.feel(at, force.set(x + push(), y + push(), z + push()))
        }
        feel(-7.8f, 0f, 5.99f, 0.01f)
        feel(-7.8f, 0f, 5.99f, 1f)
        assertEquals(emptySet<String>() to emptyList<String>(), posture.states to told)
        feel(-5f, 3f, 7.9f, 0.5f)
        assertEquals(setOf("held") to listOf("moved"), posture.states to told)
        feel(-7.8f, 0f, 5.99f, 0.01f)
        assertEquals(emptySet<String>(), posture.states)
        feel(0f, 0f, -9.8f, 0.01f)
        assertEquals(setOf("face down"), posture.states)
    }

    @Test
    fun `a thing is seen when two looks agree and gone when two miss it`() = Recognised().run {
        see(setOf("cup"))
        assertEquals(emptySet<String>() to true, names to unsure)
        see(setOf("cup", "dog"))
        assertEquals(setOf("cup") to true, names to unsure)
        see(setOf("cup"))
        see(setOf("cup"))
        assertEquals(setOf("cup") to false, names to unsure)
        see(emptySet())
        assertEquals(setOf("cup") to true, names to unsure)
        see(emptySet())
        assertEquals(emptySet<String>() to false, names to unsure)
    }

    @Test
    fun `the card counts down and a try says that nothing is done`() {
        val now = wire.decodeFromString(LeavingNow.serializer(), """{"ends":50000,"trial":false,"does":"Pause music · Lock the PC"}""")
        assertEquals(listOf("Leaving in 5", "Leaving in 5", "Leaving in 4", "Leaving in 1", "Leaving in 1"), listOf(20_000L, 45_000L, 45_001L + 999, 49_100L, 51_000L).map { now.card(it).title })
        val card = now.card(45_000)
        assertEquals("Pause music · Lock the PC", card.text)
        assertEquals(listOf(CardButton("Stay")), card.buttons)
        assertTrue(card.lasts && card.wakes)
        assertEquals("Pause music · Lock the PC\nThis is a try. Nothing is done.", now.copy(trial = true).card(45_000).text)
        val over = LeavingNow(trial = true, does = "Lock the PC").card(0)
        assertEquals(Triple("Now you would be away", "Lock the PC\nNothing was done.", CardTone.DONE), Triple(over.title, over.text, over.tone))
        val blind = LeavingNow(trial = true, does = "Lock the PC", blocked = "Allow the camera").card(0)
        assertEquals("Lock the PC\nBut nobody would notice it. Allow the camera" to CardTone.PROBLEM, blind.text to blind.tone)
    }

    @Test
    fun `leaving says when and what`() {
        val state = wire.decodeFromString(
            SensesState.serializer(),
            """{"leaving":{"on":true,"after":30,"times":[{"value":10,"title":"10 s"},{"value":30,"title":"30 s"}],"parts":[{"id":"pause","title":"Pause music","icon":"pause","on":true},{"id":"lock","title":"Lock the PC","icon":"lock","on":false}],"blocked":null},"automations":[]}""",
        )
        assertEquals("After 30 s: Pause music", state.leaving.words)
        assertEquals("After 30 s: nothing is chosen", state.leaving.copy(parts = emptyList()).words)
    }
}
