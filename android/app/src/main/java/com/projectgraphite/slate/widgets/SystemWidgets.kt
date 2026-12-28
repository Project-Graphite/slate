package com.projectgraphite.slate.widgets

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Figure
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.MachineSheet
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.moment
import com.projectgraphite.slate.ui.rememberTick

@Composable
fun MachineWidget() {
    val machine by LocalSlate.current.link.topics.machine.value.collectAsStateWithLifecycle()
    val palette = LocalPalette.current
    val now = rememberTick(60_000)
    Card(title = "This PC", detail = MachineSheet()) {
        val known = machine ?: return@Card Hint("Waiting for the PC")
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(6.dp)) {
            Figure(span(now - known.booted * 1_000), Modifier.weight(1f).fillMaxWidth(), limit = 44.dp)
            Line("Started ${moment(known.booted)}", style = Type.small, color = palette.muted)
            Line(known.restart?.let { "Restart waiting for $it" } ?: "No restart pending", style = Type.small, color = if (known.restart == null) palette.muted else palette.warning)
        }
    }
}
