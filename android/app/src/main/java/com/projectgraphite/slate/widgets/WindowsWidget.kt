package com.projectgraphite.slate.widgets

import androidx.compose.runtime.remember
import com.projectgraphite.slate.ui.expecting
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.MINIMISED_WINDOWS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.WINDOW_SCREEN
import com.projectgraphite.slate.board.WINDOW_TAP
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.OpenWindow
import com.projectgraphite.slate.ui.AppIcon
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.WindowSheet
import com.projectgraphite.slate.ui.WindowsSheet
import com.projectgraphite.slate.ui.rememberPress
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.put

private fun windowKey(label: String, icon: String, action: String, side: String? = null, careful: Boolean = false, face: (OpenWindow) -> Face = { Face(note = it.app) }) =
    Ready(
        "Windows", label, icon,
        if (side == null) does(action) else does(action, "side" to JsonPrimitive(side)),
        careful = careful,
        topics = { listOf(openWindows) },
    ) {
        val open by link.topics.openWindows.value.collectAsStateWithLifecycle()
        open?.let { state -> state.front?.let(face) ?: Face(note = "No window in front") }
    }

val windowsKeys = listOf(
    windowKey("Minimise window", "arrowDown", "window.minimise"),
    windowKey("Maximise window", "maximise", "window.maximise") {
        if (it.maximised) Face(on = true, label = "Restore window", note = it.app, tap = does("window.restore")) else Face(note = it.app)
    },
    windowKey("Snap window left", "snapLeft", "window.snap", side = "left"),
    windowKey("Snap window right", "snapRight", "window.snap", side = "right"),
    windowKey("Window to next screen", "monitor", "window.move"),
    windowKey("Keep window on top", "pin", "window.top") { Face(on = it.top, note = it.app) },
    windowKey("Close window", "close", "window.close", careful = true),
)

@Composable
fun WindowsWidget(tile: Tile) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val open by slate.link.topics.openWindows.value.collectAsStateWithLifecycle()
    val hidden = !tile.shows(MINIMISED_WINDOWS)
    val windows = remember(open, hidden) { open?.windows.orEmpty().filter { !hidden || !it.minimised } }
    Card(title = "Open windows", detail = WindowsSheet(), corner = { if (open != null) Line("${windows.size}", style = Type.label) }) {
        val state = open ?: return@Card Hint("Waiting for the PC")
        if (windows.isEmpty()) return@Card Hint("No windows are open")
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val roomy = maxWidth >= 340.dp
            LazyColumn(Modifier.fillMaxSize()) {
                items(windows, { it.id }) { window ->
                    val (minimised, expect) = expecting(window.minimised)
                    WindowRow(window.copy(minimised = minimised), window.copy(minimised = minimised).about(if (tile.shows(WINDOW_SCREEN)) state.monitors else 1), {
                        if (tile[WINDOW_TAP] == "front") slate.act("window.front") { put("window", window.id) }
                        else sheets.open(WindowSheet(window.id, window.app))
                    }) {
                        if (roomy) {
                            GlyphButton(if (minimised) "maximise" else "arrowDown", if (minimised) "Restore" else "Minimise") {
                                expect(!minimised) { slate.perform(if (minimised) "window.restore" else "window.minimise") { put("window", window.id) } }
                            }
                            GlyphButton("more", "What it can do") { sheets.open(WindowSheet(window.id, window.app)) }
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun WindowRow(window: OpenWindow, about: String, onClick: () -> Unit, trailing: @Composable () -> Unit = {}) {
    val palette = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).clip(ControlShape).clickable(onClick = rememberPress(onClick)),
        Arrangement.spacedBy(10.dp),
        Alignment.CenterVertically,
    ) {
        AppIcon("program", window.app, Modifier.size(24.dp), LocalSlate.current.store.board.collectAsStateWithLifecycle().value.preferences.colour) { Glyph("windows", size = 24.dp) }
        Column(Modifier.weight(1f)) {
            Line(window.title, color = if (window.minimised) palette.muted else palette.ink)
            if (about.isNotEmpty()) Line(about, style = Type.small, color = palette.muted)
        }
        trailing()
    }
}
