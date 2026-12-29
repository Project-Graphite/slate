package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Section
import com.projectgraphite.slate.board.offers
import com.projectgraphite.slate.widgets.WindowRow
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.put

class WindowsSheet : Sheet("Open windows") {
    override val topics = listOf("windows")

    @Composable
    override fun ColumnScope.Content() {
        val sheets = LocalSheets.current
        val open by LocalSlate.current.link.topics.openWindows.value.collectAsStateWithLifecycle()
        val state = open ?: return Text("Waiting for the PC", color = LocalPalette.current.muted)
        if (state.windows.isEmpty()) Text("No windows are open", color = LocalPalette.current.muted)
        TextButton("Window layouts", Modifier.fillMaxWidth(), "windows") { sheets.open(SettingsSheet(Section.PC)) }
        state.byApp.forEach { (app, windows) ->
            Heading(if (windows.size > 1) "$app (${windows.size})" else app)
            windows.forEach { window ->
                WindowRow(window, window.about(state.monitors), { sheets.open(WindowSheet(window.id, window.app)) }) { Glyph("more", tint = LocalPalette.current.faint) }
            }
        }
    }
}

class WindowSheet(private val window: Long, app: String) : Sheet(app) {
    override val topics = listOf("windows")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val open by slate.link.topics.openWindows.value.collectAsStateWithLifecycle()
        val off by slate.link.topics.off.value.collectAsStateWithLifecycle()
        val state = open ?: return Text("Waiting for the PC", color = palette.muted)
        val found = state.windows.firstOrNull { it.id == window } ?: return Text("Window closed", color = palette.muted)
        val send = { action: String, build: JsonObjectBuilder.() -> Unit ->
            slate.act(action) {
                put("window", window)
                build()
            }
        }
        Text(found.title)
        Line(found.about(state.monitors), style = Type.small, color = palette.muted)
        TextButton("Bring to front", Modifier.fillMaxWidth(), "forward", strong = true) { send("window.front") {} }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            if (found.minimised) TextButton("Restore", Modifier.weight(1f), "arrowUp") { send("window.restore") {} }
            else TextButton("Minimise", Modifier.weight(1f), "arrowDown") { send("window.minimise") {} }
            if (found.maximised && !found.minimised) TextButton("Restore", Modifier.weight(1f), "windows") { send("window.restore") {} }
            else TextButton("Maximise", Modifier.weight(1f), "maximise") { send("window.maximise") {} }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton("Snap left", Modifier.weight(1f), "snapLeft") { send("window.snap") { put("side", "left") } }
            TextButton("Snap right", Modifier.weight(1f), "snapRight") { send("window.snap") { put("side", "right") } }
        }
        (1..state.monitors).filter { it != found.monitor }.forEach { screen ->
            TextButton("Move to screen $screen", Modifier.fillMaxWidth(), "monitor") { send("window.move") { put("monitor", screen) } }
        }
        if (!found.minimised && slate.link.topics.offers(Kind.WINDOW_PART, off)) {
            val page = LocalPage.current
            val sheets = LocalSheets.current
            TextButton("Show part of this window here", Modifier.fillMaxWidth(), "windowPart") { sheets.open(FrameSheet(found, state.alone(found), PartPlace.New(page))) }
        }
        Choice("Keep on top", found.top, Modifier.fillMaxWidth()) { send("window.top") { put("value", !found.top) } }
        HoldButton("Hold to close", Modifier.fillMaxWidth(), "close") { send("window.close") {} }
    }
}
