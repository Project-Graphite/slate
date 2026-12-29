package com.projectgraphite.slate

import com.projectgraphite.slate.link.Playable
import com.projectgraphite.slate.link.Players
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.Pads
import com.projectgraphite.slate.widgets.padsFor
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SoundboardTest {
    private fun rows(count: Int, pads: Pads) = (count + pads.columns - 1) / pads.columns
    private fun used(count: Int, pads: Pads) = rows(count, pads) * pads.height + (rows(count, pads) - 1) * 8f

    @Test
    fun `pads fill the widget as long as they stay large enough to hit`() {
        for (width in listOf(180f, 330f, 520f, 1_290f)) for (height in listOf(120f, 230f, 340f, 700f)) for (count in 1..60) {
            val pads = padsFor(count, width, height)
            val wide = (width - 8f * (pads.columns - 1)) / pads.columns
            assertTrue("$count in $width x $height: $pads", pads.height >= 76f && wide >= 84f && pads.columns in 1..maxOf(count, 14))
            val used = used(count, pads)
            assertTrue("$count in $width x $height: $pads", used >= height - 1f || used + pads.height > height)
        }
    }

    @Test
    fun `a few sounds are laid out in even rows`() {
        assertEquals(Pads(1, 300f), padsFor(1, 300f, 300f))
        assertEquals(3, padsFor(6, 520f, 260f).columns)
        assertEquals(6, padsFor(6, 1_290f, 120f).columns)
    }

    @Test
    fun `when sounds do not fit the next row peeks out so it can be scrolled to`() {
        val pads = padsFor(60, 520f, 300f)
        val whole = (300f / (pads.height + 8f)).toInt()
        val peek = 300f - whole * (pads.height + 8f)
        assertEquals(5, pads.columns)
        assertTrue("$pads leaves $peek", peek > 20f && peek < pads.height)
    }

    @Test
    fun `keys without names go on getting smaller before they scroll`() {
        for (count in 1..120) {
            val pads = padsFor(count, 520f, 340f, named = false)
            val wide = (520f - 8f * (pads.columns - 1)) / pads.columns
            assertTrue("$count: $pads", pads.height >= 56f && wide >= 56f)
        }
        val named = padsFor(30, 520f, 340f)
        val bare = padsFor(30, 520f, 340f, named = false)
        assertTrue(used(30, named) > 340f)
        assertTrue(used(30, bare) <= 341f)
        val worded = padsFor(120, 520f, 340f, pictured = false)
        assertTrue("$worded", worded.height in 56f..76f && (520f - 8f * (worded.columns - 1)) / worded.columns >= 84f)
    }

    @Test
    fun `a pad shows how far its sound is`() {
        val sound = Playable(id = "a", name = "Horn", length = 2_000, since = 10_000)
        assertEquals(listOf(0f, 0f, 0.25f, 1f, 1f), listOf(9_900L, 10_000L, 10_500L, 12_000L, 13_000L).map { sound.gone(it) })
        assertNull(sound.copy(length = null).gone(10_500))
        assertNull(sound.copy(since = null).gone(10_500))
        assertEquals(1f, sound.copy(length = 0).gone(10_500))
    }

    @Test
    fun `an older agent that knows no groups or calls is still understood`() {
        val old = wire.decodeFromString(Players.serializer(), """{"sounds":[{"id":"a","name":"Horn","icon":"bell","volume":80,"playing":false}],"radios":[],"ends":null}""")
        assertTrue(old.groups.isEmpty() && old.call == null && old.undo == null)
        assertFalse(old.sounds[0].bad)
        val now = wire.decodeFromString(Players.serializer(), """{"sounds":[{"id":"a","name":"Horn","group":"Party","length":900,"since":null}],"groups":["Party"],"call":{"on":true,"microphone":"CABLE Output"},"undo":"Bell"}""")
        assertEquals("Party", now.sounds[0].group)
        assertNull(now.sounds[0].left(5_000))
        assertEquals("CABLE Output", now.call?.microphone)
    }
}
