package com.projectgraphite.slate

import androidx.compose.ui.geometry.Offset
import com.projectgraphite.slate.link.PcApp
import com.projectgraphite.slate.ui.AppGroup
import com.projectgraphite.slate.ui.matching
import com.projectgraphite.slate.ui.pulls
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