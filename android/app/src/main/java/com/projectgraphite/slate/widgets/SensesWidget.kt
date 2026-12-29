package com.projectgraphite.slate.widgets

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Section
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.SettingsSheet
import com.projectgraphite.slate.ui.Text
import com.projectgraphite.slate.ui.Type

@Composable
fun SensesWidget() {
    val palette = LocalPalette.current
    val state by LocalSlate.current.link.topics.senses.state.value.collectAsStateWithLifecycle()
    Card(title = "Senses", detail = SettingsSheet(Section.SENSES)) {
        val known = state ?: return@Card Hint("Waiting for the PC")
        val on = known.automations.filter { it.on }
        val leaving = known.leaving
        if (on.isEmpty() && !leaving.on) return@Card Hint("Tap to switch on the first automation")
        LazyColumn(Modifier.fillMaxSize()) {
            item { Text((listOf(known.now.words) + known.now.states).joinToString(", "), color = palette.muted, style = Type.small) }
            if (leaving.on) item {
                Column(Modifier.fillMaxWidth().heightIn(min = 40.dp)) {
                    Line("When you leave", style = Type.strong)
                    Line(leaving.blocked ?: leaving.words, style = Type.small, color = if (leaving.blocked == null) palette.muted else palette.danger)
                }
            }
            items(on.sortedByDescending { it.held }, key = { it.id }) { one ->
                Column(Modifier.fillMaxWidth().heightIn(min = 40.dp)) {
                    Line(if (one.held) "${one.name}, on now" else one.name, style = Type.strong)
                    (one.blocked ?: one.ran?.failed)?.let { Line(it, style = Type.small, color = palette.danger) }
                }
            }
        }
    }
}
