package com.projectgraphite.slate

import com.projectgraphite.slate.link.Peaks
import com.projectgraphite.slate.link.SonarApp
import com.projectgraphite.slate.link.Sound
import com.projectgraphite.slate.link.SoundApp
import com.projectgraphite.slate.link.Spotify
import com.projectgraphite.slate.link.savedLabel
import com.projectgraphite.slate.link.SonarChannel
import com.projectgraphite.slate.link.volumeOf
import com.projectgraphite.slate.ui.Band
import com.projectgraphite.slate.ui.Grip
import com.projectgraphite.slate.ui.follows
import com.projectgraphite.slate.widgets.AppRow
import com.projectgraphite.slate.widgets.outputName
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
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
    fun aFaderLeavesASwipeOrAScrollThatDriftsToThePage() {
        assertEquals(null, follows(-9f, 30f, 8f, false))
        assertEquals(null, follows(9f, 9f, 8f, false))
        assertEquals(true, follows(8f, 0f, 8f, false))
    }

    @Test
    fun everyChangeOfAHeldFaderIsToldAlsoTheWayBack() {
        val grip = Grip(60)
        assertEquals(null, grip.news())
        grip.take()
        assertEquals(null, grip.news())
        grip.drag(10f)
        assertEquals(70, grip.news())
        assertEquals(null, grip.news())
        grip.drag(-10f)
        assertEquals(60, grip.news())
        assertEquals(60, grip.leave())
        assertEquals(null, grip.news())
    }

    @Test
    fun aFaderStaysWhereItWasLeftUntilThePcAnswers() {
        val grip = Grip(60)
        assertEquals(0, grip.patience(60))
        grip.take()
        grip.drag(-40f)
        grip.settle(60f)
        assertEquals(20f, grip.now, 0f)
        grip.leave()
        assertTrue(grip.patience(60) > grip.patience(21))
        assertTrue(grip.patience(21) > 0)
        grip.settle(21f)
        assertEquals(21f, grip.now, 0f)
        assertEquals(0, grip.patience(60))
    }

    @Test
    fun aFaderIsFeltOnceWhenItReachesAnEnd() {
        val grip = Grip(95)
        grip.take()
        assertEquals(listOf(false, true, false, false), listOf(3f, 10f, 10f, -5f).map(grip::drag))
    }

    @Test
    fun aSonarChannelMovesWithTheAppsThatPlayThroughIt() {
        val game = SonarChannel("game", "Game", volume = 50.0, takesApps = true, apps = listOf(SonarApp("Cod"), SonarApp("Launcher")))
        val chat = SonarChannel("chat", "Chat", volume = 100.0, muted = true, takesApps = true, apps = listOf(SonarApp("Discord")))
        val all = listOf(SonarChannel("master", "Master"), game, chat, SonarChannel("mic", "Mic"))
        val mixer = listOf(SoundApp("Cod", 50, false), SoundApp("Launcher", 100, true), SoundApp("Discord", 100, false))
        val peaks = Peaks(output = 90, input = 30, apps = mapOf("Cod" to 80, "Launcher" to 100, "Discord" to 70))
        assertEquals(listOf(20, 40, 70, 30), all.map { peaks.through(it, all, mixer) })
        assertEquals(0, Peaks().through(game, all, mixer))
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
