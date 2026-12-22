package com.projectgraphite.slate.widgets

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Choice
import com.projectgraphite.slate.ui.Heading
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.Sheet
import com.projectgraphite.slate.ui.Options
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.serialization.json.put
import java.util.Locale

private val AGENTS = listOf("claude", "codex", "antigravity")

fun tokens(count: Long): String = when {
    count < 1_000 -> "$count"
    count < 1_000_000 -> "%.1fK".format(Locale.ROOT, count / 1e3)
    count < 1_000_000_000 -> "%.1fM".format(Locale.ROOT, count / 1e6)
    else -> "%.2fB".format(Locale.ROOT, count / 1e9)
}

@Composable
fun TokensWidget() {
    val lattice by LocalSlate.current.link.topics.lattice.value.collectAsStateWithLifecycle()
    val palette = LocalPalette.current
    val shades = listOf(palette.ink, palette.muted, palette.faint)
    val known = lattice
    Card(title = "Tokens") {
        if (known == null) return@Card Hint("Waiting for the PC")
        if (!known.running) return@Card Hint("Lattice is not open on the PC")
        val most = known.days.maxOfOrNull { it.sum() } ?: 0
        if (most == 0L) return@Card Hint("Nothing was used in the last 30 days")
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val models = ((maxHeight - 230.dp) / 24.dp).toInt().coerceAtLeast(0)
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                    Line(tokens(known.days.last().sum()), Modifier.alignByBaseline(), Type.title)
                    Line("today", Modifier.weight(1f).alignByBaseline(), Type.small, palette.muted)
                    Line("${tokens(known.days.sumOf { it.sum() })} in 30 days", Modifier.alignByBaseline(), Type.small, palette.muted)
                }
                Box(
                    Modifier.weight(1f).fillMaxWidth().drawBehind {
                        val step = size.width / known.days.size
                        val gap = 2.dp.toPx()
                        known.days.forEachIndexed { day, counts ->
                            var floor = size.height
                            counts.forEachIndexed { agent, count ->
                                val height = size.height * count / most
                                if (height > 0) drawRect(shades[agent], Offset(step * day, floor - height), Size(step - gap, maxOf(height - gap, 1f)))
                                floor -= height
                            }
                        }
                    },
                )
                AGENTS.forEachIndexed { index, agent ->
                    val used = known.days.sumOf { it[index] }
                    if (used > 0) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                        Box(Modifier.size(10.dp).background(shades[index], RoundedCornerShape(3.dp)))
                        Line(agentName(agent), Modifier.weight(1f), Type.label)
                        Line(tokens(used), style = Type.label)
                    }
                }
                known.models.take(models).forEach {
                    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
                        Line(it.name, Modifier.weight(1f), Type.small, palette.muted)
                        Line(tokens(it.tokens), style = Type.small, color = palette.muted)
                    }
                }
            }
        }
    }
}

class SessionSheet(private val id: String) : Sheet("Session") {
    @Composable
    override fun ColumnScope.Content() = SessionContent(id)
}

class NewSessionSheet : Sheet("New session") {
    @Composable
    override fun ColumnScope.Content() = NewSessionContent()
}

@Composable
private fun SessionContent(id: String) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val lattice by slate.link.topics.lattice.value.collectAsStateWithLifecycle()
    val session = lattice?.sessions?.firstOrNull { it.id == id } ?: return Text("Lattice no longer lists this session.", color = palette.muted)
    val go = { resume: Boolean ->
        slate.act("lattice.open") { put("id", id); put("resume", resume) }
        sheets.close()
    }
    Text(session.title, style = Type.headline)
    session.doing?.let { Text(it, color = palette.muted) }
    listOf(
        "Agent" to session.agent?.let(::agentName),
        "State" to (session.state ?: "Last used ${ago(rememberTick(60_000) - session.at)}"),
        "Folder" to session.folder,
        "Branch" to session.branch,
        "Model" to session.model,
    ).forEach { (name, value) ->
        if (value != null) Column {
            Line(name, style = Type.small, color = palette.muted)
            Text(value, style = Type.body)
        }
    }
    TextButton("Open in Lattice", Modifier.fillMaxWidth(), "monitor", strong = true) { go(false) }
    if (session.resumable) TextButton("Continue in Lattice", Modifier.fillMaxWidth(), "play") { go(true) }
}

@Composable
private fun NewSessionContent() {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val lattice by slate.link.topics.lattice.value.collectAsStateWithLifecycle()
    val known = lattice?.takeIf { it.running } ?: return Text("Lattice is not open on the PC.")
    var agent by remember { mutableStateOf(known.agents.firstOrNull()) }
    var folder by remember { mutableStateOf(known.folders.firstOrNull()) }
    Options(known.agents, agent.orEmpty(), ::agentName) { agent = it }
    TextButton("Start on the PC", Modifier.fillMaxWidth(), "play", strong = true, enabled = agent != null && folder != null) {
        slate.act("lattice.start") { put("agent", agent); put("folder", folder) }
        sheets.close()
    }
    Heading("Folder")
    known.folders.forEach { Choice(folderName(it), it == folder, Modifier.fillMaxWidth(), it) { folder = it } }
}
