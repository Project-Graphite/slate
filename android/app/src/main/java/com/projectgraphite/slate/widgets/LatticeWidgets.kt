package com.projectgraphite.slate.widgets

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.AGENT_FILTER
import com.projectgraphite.slate.board.MODELS
import com.projectgraphite.slate.board.PERIOD
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalTile
import com.projectgraphite.slate.ui.TokensSheet
import com.projectgraphite.slate.ui.Type
import java.util.Locale

val TOKEN_AGENTS = listOf("claude", "codex", "antigravity")

fun tokens(count: Long): String = when {
    count < 1_000 -> "$count"
    count < 1_000_000 -> "%.1fK".format(Locale.ROOT, count / 1e3)
    count < 1_000_000_000 -> "%.1fM".format(Locale.ROOT, count / 1e6)
    else -> "%.2fB".format(Locale.ROOT, count / 1e9)
}

@Composable
fun TokensWidget() {
    val lattice by LocalSlate.current.link.topics.lattice.value.collectAsStateWithLifecycle()
    val tile = checkNotNull(LocalTile.current)
    val palette = LocalPalette.current
    val shades = listOf(palette.ink, palette.muted, palette.faint)
    val known = lattice
    Card(title = "Tokens", detail = TokensSheet()) {
        if (known == null) return@Card Hint("Waiting for the PC")
        if (!known.running) return@Card Hint("Lattice is not open on the PC")
        val period = tile[PERIOD].toInt()
        val chosen = TOKEN_AGENTS.indices.filter { tile[AGENT_FILTER] == "all" || TOKEN_AGENTS[it] == tile[AGENT_FILTER] }
        val days = known.days.takeLast(period)
        val most = days.maxOfOrNull { day -> chosen.sumOf { day[it] } } ?: 0
        if (most == 0L) return@Card Hint("Nothing was used in the last $period days")
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val models = if (tile.shows(MODELS)) ((maxHeight - 230.dp) / 24.dp).toInt().coerceAtLeast(0) else 0
            val roomy = maxHeight > 150.dp
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                    Line(tokens(chosen.sumOf { days.last()[it] }), Modifier.alignByBaseline(), Type.title)
                    Line("today", Modifier.weight(1f).alignByBaseline(), Type.small, palette.muted)
                    Line("${tokens(days.sumOf { day -> chosen.sumOf { day[it] } })} in $period days", Modifier.alignByBaseline(), Type.small, palette.muted)
                }
                Box(
                    Modifier.weight(1f).fillMaxWidth().drawBehind {
                        val step = size.width / days.size
                        val gap = 2.dp.toPx()
                        days.forEachIndexed { day, counts ->
                            var floor = size.height
                            chosen.forEach { agent ->
                                val height = size.height * counts[agent] / most
                                if (height > 0) drawRect(shades[agent], Offset(step * day, floor - height), Size(step - gap, maxOf(height - gap, 1f)))
                                floor -= height
                            }
                        }
                    },
                )
                if (roomy) chosen.forEach { index ->
                    val used = days.sumOf { it[index] }
                    if (used > 0) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                        Box(Modifier.size(10.dp).background(shades[index], RoundedCornerShape(3.dp)))
                        Line(agentName(TOKEN_AGENTS[index]), Modifier.weight(1f), Type.label)
                        Line(tokens(used), style = Type.label)
                    }
                }
                if (period == 30) known.models.filter { tile[AGENT_FILTER] == "all" || it.agent == tile[AGENT_FILTER] }.take(models).forEach {
                    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
                        Line(it.name, Modifier.weight(1f), Type.small, palette.muted)
                        Line(tokens(it.tokens), style = Type.small, color = palette.muted)
                    }
                }
            }
        }
    }
}
