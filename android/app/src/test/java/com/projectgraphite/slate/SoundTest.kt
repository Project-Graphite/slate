package com.projectgraphite.slate

import com.projectgraphite.slate.link.Sound
import com.projectgraphite.slate.link.SoundApp
import com.projectgraphite.slate.link.Spotify
import com.projectgraphite.slate.link.savedLabel
import com.projectgraphite.slate.link.volumeOf
import com.projectgraphite.slate.ui.Band
import org.junit.Assert.assertEquals
import org.junit.Test

class SoundTest {
    private fun band(type: String, gain: Float) = Band("filter1", true, type, 1_000f, gain, 0.707f)

    @Test
    fun theCurveShowsWhatEachBandDoes() {
        assertEquals(6f, band("peakingEQ", 6f).response(1_000f), 0.01f)
        assertEquals(0f, band("peakingEQ", 6f).response(20f), 0.1f)
        assertEquals(-4f, band("lowShelving", -4f).response(20f), 0.1f)
        assertEquals(4f, band("highShelving", 4f).response(20_000f), 0.1f)
        assertEquals(-3f, band("lowPass", 0f).response(1_000f), 0.1f)
    }

    @Test
    fun spotifyShowsItsOwnVolumeAndOtherPlayersTheMixers() {
        val sound = Sound(apps = listOf(SoundApp(name = "Spotify", volume = 100, muted = false), SoundApp(name = "Chrome", volume = 70, muted = false)))
        assertEquals(51, volumeOf("Spotify", sound, Spotify(full = true, volume = 51)))
        assertEquals(51, volumeOf("Spotify", null, Spotify(full = true, volume = 51)))
        assertEquals(100, volumeOf("Spotify", sound, Spotify(volume = 51)))
        assertEquals(70, volumeOf("Chrome", sound, Spotify(full = true, volume = 51)))
        assertEquals(null, volumeOf("Chrome", null, null))
    }

    @Test
    fun thePlaylistsButtonNamesOneAndCountsMore() {
        assertEquals("Add to playlist", savedLabel(emptyList()))
        assertEquals("Rain", savedLabel(listOf("Rain")))
        assertEquals("3 playlists", savedLabel(listOf("Rain", "Snow", "Sun")))
    }
}
