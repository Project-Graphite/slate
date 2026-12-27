package com.projectgraphite.slate

import androidx.compose.ui.geometry.Offset
import com.projectgraphite.slate.link.Game
import com.projectgraphite.slate.link.OpenWindow
import com.projectgraphite.slate.link.PcApp
import com.projectgraphite.slate.ui.AppGroup
import com.projectgraphite.slate.ui.initial
import com.projectgraphite.slate.ui.matching
import com.projectgraphite.slate.ui.pulls
import com.projectgraphite.slate.ui.shelves
import com.projectgraphite.slate.ui.sought
import com.projectgraphite.slate.ui.subject
import com.projectgraphite.slate.ui.withGames
import org.junit.Assert.assertEquals
import org.junit.Test

class PanelsTest {
    private fun up(x: Float, y: Float, least: Float) = pulls(Offset(x, -y), -1, 12f, least)

    @Test
    fun `a filter shows its own apps and all shows every app`() {
        val apps = listOf(PcApp("Spotify", "a"), PcApp("Hades", "b", "game"), PcApp("Hades help", "c", "extra"), PcApp("Task Manager", "d", "system"))
        assertEquals(listOf("a"), apps.matching("", AppGroup.APPS).map(PcApp::id))
        assertEquals(listOf("b"), apps.matching("", AppGroup.GAMES).map(PcApp::id))
        assertEquals(listOf("b", "c"), apps.matching(" hades ", AppGroup.ALL).map(PcApp::id))
        assertEquals(listOf("c"), apps.matching("hades", AppGroup.EXTRAS).map(PcApp::id))
        assertEquals(4, apps.matching("", AppGroup.ALL).size)
    }

    private fun lines(apps: List<PcApp>, favourites: List<String>, open: Set<String?>, columns: Int) =
        shelves(apps, favourites, open, columns).map { line -> line.map { shelf -> "${shelf.title}: ${shelf.apps.joinToString("") { it.id }}" } }

    private val used = "abcdefghij".mapIndexed { at, id -> PcApp("App $id", "$id", used = 100L - at) }

    @Test
    fun `apps used last fill the line that favourites and likely ones leave`() {
        val apps = used.map { if (it.id == "c") it.copy(likely = 50) else if (it.id == "e") it.copy(likely = 90) else it }
        assertEquals(listOf(listOf("Favourites: hb", "Likely next: ec", "Recent: adfg")), lines(apps, listOf("h", "gone", "b"), emptySet(), 8))
        assertEquals(listOf(listOf("Favourites: hb", "Likely next: ec"), listOf("Recent: adfgij")), lines(apps, listOf("h", "b"), emptySet(), 4))
        assertEquals(listOf(listOf("Favourites: h", "Likely next: ec"), listOf("Recent: abdfgij")), lines(apps, listOf("h"), emptySet(), 4))
        assertEquals(listOf(listOf("Favourites: hba"), listOf("Likely next: ec"), listOf("Recent: dfgij")), lines(apps, listOf("h", "b", "a"), emptySet(), 4))
        assertEquals(listOf(listOf("Favourites: abcdef"), listOf("Recent: ghij")), lines(used, "abcdef".map(Char::toString), emptySet(), 8))
    }

    @Test
    fun `what is open and what was never used is not among the recent apps`() {
        val apps = used.take(3) + PcApp("Never", "n") + PcApp("Hades", "g", "game", used = 200) + PcApp("Help", "x", "extra", used = 200)
        assertEquals(listOf(listOf("Recent: ac")), lines(apps, emptyList(), setOf("b", null), 8))
        assertEquals(emptyList<List<String>>(), lines(listOf(PcApp("Never", "n")), emptyList(), emptySet(), 8))
    }

    @Test
    fun `a window is named without the app that its title ends with`() {
        fun named(title: String, app: String) = OpenWindow(1, title, app).subject()
        assertEquals("panels.kt - slate", named("panels.kt - slate - Visual Studio Code", "Code"))
        assertEquals("#general", named("#general | Discord", "Discord"))
        assertEquals("Numbers.xlsx", named("Numbers.xlsx - Excel", "Microsoft Excel"))
        assertEquals("Inbox - Work", named("Inbox - Work", "Outlook"))
        assertEquals("Spotify", named("Spotify", "Spotify"))
    }

    @Test
    fun `a game is listed once, from its launcher`() {
        val apps = listOf(PcApp("Zoom", "z"), PcApp("hades", "steam://rungameid/1", "game"), PcApp("Old game", "o", "game"))
        assertEquals(listOf("steam:1", "o", "z"), apps.withGames(listOf(Game("steam:1", "Hades", played = 7))).map(PcApp::id))
    }

    @Test
    fun `a search puts names that start with it first and needs every word`() {
        val names = listOf("Kiss", "Open Settings", "Settings", "Mute the microphone")
        fun found(query: String) = names.sought(query) { it }.map { it.second }
        assertEquals(listOf("Settings", "Open Settings", "Kiss"), found("s"))
        assertEquals(listOf("Mute the microphone"), found(" mute mic "))
        assertEquals(emptyList<String>(), found("mute speaker"))
    }

    @Test
    fun `an app without an icon is known by its first letter`() {
        assertEquals(listOf("N", "7", "É", "?"), listOf("net.tool", " 7-Zip", "«école»", "…").map(::initial))
    }

    @Test
    fun `beside the dock a small swipe pulls the drawer`() {
        assertEquals(null, up(2f, 10f, 0f))
        assertEquals(true, up(5f, 20f, 0f))
        assertEquals(false, up(20f, 5f, 0f))
        assertEquals(false, up(0f, -20f, 0f))
    }

    @Test
    fun `on a dock button only a clear pull upwards opens the drawer`() {
        assertEquals(null, up(3f, 20f, 60f))
        assertEquals(null, up(30f, 50f, 60f))
        assertEquals(true, up(30f, 61f, 60f))
        assertEquals(false, up(14f, 8f, 60f))
        assertEquals(false, up(70f, 61f, 60f))
    }
}