package com.projectgraphite.slate.widgets

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.startupShown
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.CardShape
import com.projectgraphite.slate.ui.Figure
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.MachineSheet
import com.projectgraphite.slate.ui.Sheet
import com.projectgraphite.slate.ui.StartupSheet
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.moment
import com.projectgraphite.slate.ui.rememberTick

@Composable
fun Deeper(sheet: Sheet, content: @Composable () -> Unit) {
    val sheets = LocalSheets.current
    Box(Modifier.fillMaxSize().clip(CardShape).clickable { sheets.open(sheet) }) { content() }
}

@Composable
fun StartupWidget(tile: Tile) = Deeper(StartupSheet()) {
    val apps by LocalSlate.current.link.topics.startup.value.collectAsStateWithLifecycle()
    val palette = LocalPalette.current
    Card(title = "Startup apps") {
        val all = apps ?: return@Card Hint("Waiting for the PC")
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
            Line("${all.count { it.on }} of ${all.size} start with Windows", style = Type.small, color = palette.muted)
            all.filter { it.on || tile[startupShown] == "all" }.sortedByDescending { it.on }.forEach { app ->
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
                    Line(app.name, Modifier.weight(1f), color = if (app.on) palette.ink else palette.muted)
                    Line(if (app.on) "On" else "Off", style = Type.label, color = if (app.on) palette.ink else palette.faint)
                }
            }
        }
    }
}

@Composable
fun MachineWidget() = Deeper(MachineSheet()) {
    val machine by LocalSlate.current.link.topics.machine.value.collectAsStateWithLifecycle()
    val palette = LocalPalette.current
    val now = rememberTick(60_000)
    Card(title = "This PC") {
        val known = machine ?: return@Card Hint("Waiting for the PC")
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(6.dp)) {
            Figure(span(now - known.booted * 1_000), Modifier.weight(1f).fillMaxWidth(), limit = 44.dp)
            Line("Started ${moment(known.booted)}", style = Type.small, color = palette.muted)
            Line(known.restart?.let { "Restart waiting for $it" } ?: "No restart waiting", style = Type.small, color = if (known.restart == null) palette.muted else palette.warning)
        }
    }
}
