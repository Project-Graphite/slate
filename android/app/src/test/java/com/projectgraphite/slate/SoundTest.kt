package com.projectgraphite.slate

import com.projectgraphite.slate.link.Sound
import com.projectgraphite.slate.link.SoundApp
import com.projectgraphite.slate.link.Spotify
import com.projectgraphite.slate.link.savedLabel
import com.projectgraphite.slate.link.SonarChannel
import com.projectgraphite.slate.link.volumeOf
import com.projectgraphite.slate.ui.Band
import com.projectgraphite.slate.ui.follows
import com.projectgraphite.slate.widgets.AppRow
import com.projectgraphite.slate.widgets.outputName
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

    private fun app(name: String, recent: Boolean = true) = SoundApp(name, 50, false, recent = recent)

    private fun AppRow.names(vararg apps: SoundApp, heard: Map<String, Float> = emptyMap(), touched: Boolean = false) = show(apps.toList(), heard, touched).map(SoundApp::name)

    @Test
    fun onlyRecentAppsAreShownAndEachKeepsItsPlace() {
        val row = AppRow()
        assertEquals(listOf("Game", "Player"), row.names(app("Player"), app("Browser", recent = false), app("Game")))
        assertEquals(listOf("Game", "Player", "Browser"), row.names(app("Player"), app("Browser"), app("Game")))
        assertEquals(listOf("Player", "Browser"), row.names(app("Player"), app("Browser"), app("Game", recent = false)))
        assertEquals(listOf("Game", "Player", "Browser"), row.names(app("Player"), app("Browser"), app("Game")))
        assertEquals(listOf("Browser", "Game", "Player"), row.names(app("Player"), app("Browser"), app("Game"), heard = mapOf("Browser" to 80f)))
    }

    @Test
    fun noFaderMovesAwayUnderAFinger() {
        val row = AppRow()
        row.names(app("Game"), app("Player"))
        assertEquals(listOf("Game", "Player"), row.names(app("Game", recent = false), app("Player"), app("Browser"), touched = true))
        assertEquals(0, row.quiet)
        assertEquals(listOf("Player", "Browser"), row.names(app("Game", recent = false), app("Player"), app("Browser")))
        assertEquals(1, row.quiet)
    }

    @Test
    fun aDragOnTheHandleMovesTheFaderUnlessItIsASwipeSideways() {
        assertEquals(null, follows(4f, 5f, 8f, true))
        assertEquals(true, follows(6f, 10f, 8f, true))
        assertEquals(false, follows(3f, 10f, 8f, true))
        assertEquals(null, follows(6f, 10f, 8f, false))
        assertEquals(true, follows(-9f, 7f, 8f, false))
    }

    @Test
    fun theVolumeIsNamedAfterTheSonarChannelItTurns() {
        assertEquals("Volume", outputName(null))
        assertEquals("Volume", outputName("Speakers (Realtek)"))
        assertEquals("Sonar Game", outputName("SteelSeries Sonar - Gaming (SteelSeries Sonar Virtual Audio Device)"))
        assertEquals("Sonar Media", outputName("SteelSeries Sonar - Media (SteelSeries Sonar Virtual Audio Device)"))
    }

    @Test
    fun onlyAChannelThatTakesNoAppsIsOff() {
        assertEquals(listOf("aux"), listOf(SonarChannel("master", "Master"), SonarChannel("game", "Game", takesApps = true), SonarChannel("aux", "Aux"), SonarChannel("mic", "Mic")).filter(SonarChannel::off).map(SonarChannel::id))
    }

    @Test
    fun thePlaylistsButtonNamesOneAndCountsMore() {
        assertEquals("Add to playlist", savedLabel(emptyList()))
        assertEquals("Rain", savedLabel(listOf("Rain")))
        assertEquals("3 playlists", savedLabel(listOf("Rain", "Snow", "Sun")))
    }
}
