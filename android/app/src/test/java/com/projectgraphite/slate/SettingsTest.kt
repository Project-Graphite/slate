package com.projectgraphite.slate

import androidx.compose.ui.geometry.Rect
import com.projectgraphite.slate.board.Buzz
import com.projectgraphite.slate.board.Degrees
import com.projectgraphite.slate.board.Edges
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Motion
import com.projectgraphite.slate.board.NEXT_ALL_DAY
import com.projectgraphite.slate.board.OWN_MIX
import com.projectgraphite.slate.board.POWER_SHOWS
import com.projectgraphite.slate.board.Pace
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Tone
import com.projectgraphite.slate.board.Units
import com.projectgraphite.slate.board.Way
import com.projectgraphite.slate.board.agendaShows
import com.projectgraphite.slate.board.changes
import com.projectgraphite.slate.board.decodeBoard
import com.projectgraphite.slate.board.deskSettings
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.looking
import com.projectgraphite.slate.board.nearest
import com.projectgraphite.slate.board.over
import com.projectgraphite.slate.board.settings
import com.projectgraphite.slate.link.PowerScheme
import com.projectgraphite.slate.link.WindowSpot
import com.projectgraphite.slate.link.within
import com.projectgraphite.slate.ui.Offer
import com.projectgraphite.slate.ui.answered
import com.projectgraphite.slate.ui.offer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SettingsTest {
    private val usual = Preferences()

    private fun one(key: String) = settings.first { it.key == key }

    private fun Preferences.set(key: String, value: String) = one(key).write(this, value)

    @Test
    fun `every setting starts on a choice of its own and choosing that one again changes nothing`() {
        assertEquals(deskSettings.size, deskSettings.map { it.key }.toSet().size)
        deskSettings.filter { it.typed == null }.forEach { setting ->
            val now = setting.read(usual)
            assertTrue(setting.key, setting.choices.any { it.first == now })
            assertEquals(setting.key, usual, setting.write(usual, now))
            setting.choices.forEach { (value) -> assertEquals("${setting.key} $value", value, setting.read(setting.write(usual, value))) }
        }
    }

    @Test
    fun `one choice sets all it stands for and a mix of somebody's own stays as it is`() {
        val airy = usual.set("cards", "airy")
        assertEquals(Preferences(edges = Edges.SHADOW, corners = 28, inner = 24, gap = 16, margin = 28), airy)
        val own = airy.copy(corners = 21)
        assertEquals("", one("cards").read(own))
        assertEquals(OWN_MIX, one("cards").said(own))
        assertEquals(own.copy(colour = true, artTint = true), own.set("covers", "page"))
        assertEquals(Preferences(swipes = false, motion = Motion.ZOOM), Preferences(motion = Motion.ZOOM).set("turning", "dock"))
        assertEquals("dock", one("turning").read(Preferences(swipes = false, motion = Motion.ZOOM)))
        assertEquals(Preferences(toneAsking = Tone.BELL, toneMessage = Tone.BELL), usual.set("sound", "BELL"))
        assertEquals("", one("vibration").read(Preferences(buzz = Buzz.LONG)))
        assertEquals("", one("measures").read(Preferences(units = Units(degrees = Degrees.CELSIUS))))
    }

    @Test
    fun `a number between two steps shows as the nearest and off only as off`() {
        assertEquals(30, nearest(listOf(0, 30, 90), 1))
        assertEquals(0, nearest(listOf(0, 30, 90), 0))
        assertEquals(7, nearest(listOf(0), 7))
        assertEquals("100", one("textSize").read(Preferences(textSize = 105)))
        assertEquals("5", one("dockAway").read(Preferences(dockAway = 20)))
    }

    @Test
    fun `what lost its setting shows only while it is not as usual and can go back`() {
        val kept = settings.filter { it.way == Way.KEPT }
        assertTrue(kept.none { it.matters(usual) })
        val former = Preferences(pace = Pace.FAST, confirmRisky = false, loop = true, shift = 0)
        assertEquals(setOf("pace", "confirmRisky", "loop", "shift"), kept.filter { it.matters(former) }.map { it.key }.toSet())
        assertEquals(usual, kept.fold(former) { known, setting -> setting.write(known, setting.choices.first().first) })
    }

    @Test
    fun `settings from an earlier version stay in force`() {
        val former = decodeBoard("""{"pages":[{"name":"Home"}],"preferences":{"resultSeconds":9,"corners":20,"moments":false,"gamePage":false,"vibrate":false,"aod":false,"swipes":false,"wallpaperDim":60,"confirmRisky":false}}""").preferences
        assertEquals(Preferences(corners = 20, moments = false, gamePage = false, vibrate = false, aod = false, swipes = false, wallpaperDim = 60, confirmRisky = false), former)
    }

    @Test
    fun `a page changes a whole choice, forgets its former pieces and goes back`() {
        val former = mapOf("corners" to "28", "gap" to "4", "wallpaper" to "abc")
        val cards = one("cards")
        assertEquals(Preferences(corners = 28, gap = 4, wallpaper = "abc"), usual.over(former))
        assertTrue(former.changes(cards))
        val now = former.looking(cards, "bare")
        assertEquals(mapOf("wallpaper" to "abc", "cards" to "bare"), now)
        assertEquals(0, usual.over(now).opacity)
        assertEquals(mapOf("wallpaper" to "abc"), now.looking(cards, ""))
        assertEquals(usual, usual.over(mapOf("cards" to "round", "moments" to "false", "vibrate" to "false")))
    }

    @Test
    fun `next up and this pc live on inside agenda and power`() {
        val page = decodeBoard(
            """{"pages":[{"name":"Home","tiles":[
                {"id":"n","kind":"NEXT_UP","x":0,"y":0,"options":{"allDay":"yes"}},
                {"id":"s","kind":"STACK","x":4,"y":0,"stack":[{"id":"m","kind":"MACHINE","x":0,"y":0,"w":4,"h":2}]}
            ]}]}""",
        ).pages.single()
        val next = page.tiles.first()
        assertEquals(listOf(Kind.AGENDA, 4, 2), listOf(next.kind, next.w, next.h))
        assertEquals("next" to "yes", next[agendaShows] to next[NEXT_ALL_DAY])
        val machine = page.tiles.last().stack.single()
        assertEquals(listOf(Kind.POWER, 4, 2, "state"), listOf(machine.kind, machine.w, machine.h, machine[POWER_SHOWS]))
    }

    @Test
    fun `a good thing is offered when it helps, and never again after an answer`() {
        val noon = 12 * 60
        val late = 23 * 60
        val hour = 3_600_000L
        assertEquals(Offer.BOOT, usual.offer(60_000, noon))
        assertNull(usual.offer(hour, noon))
        assertNull(Preferences(startOnBoot = true).offer(60_000, noon))
        assertEquals(Offer.NIGHT, usual.offer(hour, late))
        assertEquals(Offer.NIGHT, usual.offer(hour, 60))
        assertNull(Preferences(nightDark = true).offer(hour, late))
        assertNull(Preferences(locked = true).offer(60_000, late))
        val yes = usual.answered(Offer.NIGHT, true)
        assertEquals(Preferences(nightAt = true, offered = listOf("NIGHT")), yes)
        assertNull(yes.copy(nightAt = false).offer(hour, late))
        val no = usual.answered(Offer.BOOT, false)
        assertEquals(false, no.startOnBoot)
        assertNull(no.offer(60_000, noon))
    }

    @Test
    fun `a window is drawn where it is on its screen`() {
        val screen = Rect(100f, 0f, 300f, 100f)
        assertEquals(Rect(200f, 0f, 300f, 50f), WindowSpot("Mail", part = listOf(0.5, 0.0, 0.5, 0.5)).within(screen))
        assertEquals(Rect(100f, 0f, 200f, 100f), WindowSpot("Mail", part = listOf(-0.5, 0.0, 1.0, 1.0)).within(screen))
        assertEquals(screen, WindowSpot("Mail", part = listOf(0.1, 0.1, 0.2, 0.2), maximised = true).within(screen))
        assertEquals(0f, WindowSpot("Mail", part = listOf(0.1, 0.1, 0.2, 0.2), minimised = true).within(screen).width)
    }

    @Test
    fun `how hard the pc works is said in plain words`() {
        assertEquals("Fast", PowerScheme("1", "Höchstleistung", strength = 2).title)
        assertEquals("Mine", PowerScheme("2", "Mine").title)
    }
}
