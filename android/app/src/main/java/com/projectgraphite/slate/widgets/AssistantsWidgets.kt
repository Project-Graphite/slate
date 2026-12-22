package com.projectgraphite.slate.widgets

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.HERMES_BOARDS
import com.projectgraphite.slate.board.HERMES_SHOWS
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.MODEL_FIGURES
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.UNLOADED_MODELS
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.HermesBoard
import com.projectgraphite.slate.link.HermesProfile
import com.projectgraphite.slate.link.LocalModel
import com.projectgraphite.slate.link.ModelServer
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.HermesSheet
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.ModelsSheet
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.coroutines.launch
import kotlinx.serialization.json.put
import java.util.Locale

val assistantsKeys = listOf(
    Ready("Agents", "Local models", "sparkle", does("models.show"), sheet = ModelsSheet(), topics = { listOf(assistants.models) }) {
        val models by link.topics.assistants.models.value.collectAsStateWithLifecycle()
        val loaded = models?.servers.orEmpty().flatMap { it.models }.filter { it.loaded }
        Face(on = loaded.isNotEmpty(), note = loaded.singleOrNull()?.id ?: if (loaded.isEmpty()) "None loaded" else "${loaded.size} loaded")
    },
    Ready("Agents", "Hermes", "sparkle", does("hermes.show"), sheet = HermesSheet(), topics = { listOf(assistants.hermes) }) {
        val hermes by link.topics.assistants.hermes.value.collectAsStateWithLifecycle()
        val busy = hermes?.profiles.orEmpty().count { it.state == "busy" }
        Face(on = hermes?.gateway == true, note = if (hermes?.gateway != true) "Off" else if (busy > 0) "$busy working" else "Idle")
    },
)

@Composable
fun AssistantsWidgets(tile: Tile, preferences: Preferences) = if (tile.kind == Kind.MODELS) ModelsWidget(tile) else HermesWidget(tile)

@Composable
private fun ModelsWidget(tile: Tile) {
    val models by LocalSlate.current.link.topics.assistants.models.value.collectAsStateWithLifecycle()
    Card(title = "Local models", detail = ModelsSheet()) {
        val servers = models?.servers ?: return@Card Hint("Waiting for the PC")
        if (servers.isEmpty()) return@Card Hint("Add llama-swap, Ollama or LM Studio in Slate on the PC, under Connections")
        LazyColumn(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            servers.forEach { server ->
                item(server.kind) { ServerHeading(server, tile.shows(MODEL_FIGURES)) }
                items(server.models.filter { it.loaded || tile.shows(UNLOADED_MODELS) }, { "${server.kind} ${it.id}" }) { ModelRow(server, it) }
            }
        }
    }
}

fun ModelServer.summary(): String = when {
    !online -> why ?: "Not answering"
    inflight.isNotEmpty() -> "${inflight.size} in progress"
    models.none { it.loaded } -> "Nothing loaded"
    else -> "${models.count { it.loaded }} loaded"
}

@Composable
fun ServerHeading(server: ModelServer, figures: Boolean) = Column {
    val palette = LocalPalette.current
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        Line(server.kind, Modifier.weight(1f).alignByBaseline(), Type.headline)
        if (server.online) Line(server.summary(), Modifier.alignByBaseline(), Type.small, palette.muted)
    }
    if (!server.online) Line(server.summary(), style = Type.small, color = palette.danger)
    val today = server.today
    if (figures && today != null) Line(
        listOfNotNull(
            "${today.requests} requests today",
            "${tokens(today.input + today.output)} tokens",
            today.tps?.let { "%.1f tokens a second".format(Locale.ROOT, it) },
        ).joinToString(", "),
        style = Type.small,
        color = palette.muted,
    )
}

@Composable
fun ModelRow(server: ModelServer, model: LocalModel) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Line(model.id, style = Type.strong)
            val running = server.inflight.filter { it.model == model.id }
            val state = when {
                running.isNotEmpty() -> "Answering for ${running.maxOf { it.ms } / 1_000} s"
                model.state == "loading" -> "Loading"
                model.loaded -> model.note ?: "Loaded"
                else -> "Not loaded"
            }
            Line(state, style = Type.small, color = if (model.loaded) palette.ink else palette.muted)
        }
        TextButton(if (busy) "Wait" else if (model.loaded) "Unload" else "Load", enabled = !busy) {
            busy = true
            scope.launch {
                slate.perform(if (model.loaded) "models.unload" else "models.load") {
                    put("server", server.kind)
                    put("model", model.id)
                }
                busy = false
            }
        }
    }
}

@Composable
private fun HermesWidget(tile: Tile) {
    val hermes by LocalSlate.current.link.topics.assistants.hermes.value.collectAsStateWithLifecycle()
    val now = rememberTick(60_000)
    val palette = LocalPalette.current
    Card(title = "Hermes", detail = HermesSheet(), corner = hermes?.takeIf { it.installed }?.let { { Line(if (it.gateway) "Gateway on" else "Gateway off", style = Type.small, color = palette.muted) } }) {
        val known = hermes ?: return@Card Hint("Waiting for the PC")
        if (!known.installed) return@Card Hint("Hermes was not found on the PC. If it is somewhere else, add the folder in Slate on the PC, under Connections")
        val wanted = tile[HERMES_BOARDS].split(',').map { it.trim().lowercase() }.filter { it.isNotEmpty() }
        LazyColumn(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (tile[HERMES_SHOWS] != "boards") items(known.profiles, { "profile ${it.name}" }) { ProfileRow(it, now) }
            if (tile[HERMES_SHOWS] != "profiles") items(known.boards.filter { wanted.isEmpty() || it.name.lowercase() in wanted }, { "board ${it.name}" }) { BoardBar(it) }
        }
    }
}

@Composable
fun ProfileRow(profile: HermesProfile, now: Long) = Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
    val palette = LocalPalette.current
    Box(Modifier.size(8.dp).clip(CircleShape).background(if (profile.state == "busy") palette.accent else if (profile.state == "idle") palette.muted else palette.outline))
    Column(Modifier.weight(1f)) {
        Line(profile.name, style = Type.strong)
        Line(listOfNotNull(if (profile.state == "busy") "Working" else profile.state.replaceFirstChar(Char::uppercase), profile.model, profile.at?.let { ago(now - it) }).joinToString(", "), style = Type.small, color = palette.muted)
    }
    Column(horizontalAlignment = Alignment.End) {
        Line("${tokens(profile.tokens)} tokens", style = Type.small)
        if (profile.cost > 0) Line("$%.2f".format(Locale.ROOT, profile.cost), style = Type.small, color = palette.muted)
    }
}

private val DONE = setOf("done", "completed", "archived")
private val RUNNING = setOf("running", "doing", "in_progress", "active")

fun HermesBoard.summary(): String {
    val of = { statuses: Set<String> -> counts.filterKeys { it.lowercase() in statuses }.values.sum() }
    val done = of(DONE)
    val running = of(RUNNING)
    val blocked = of(setOf("blocked"))
    return listOfNotNull("$done of ${counts.values.sum()} done", if (running > 0) "$running running" else null, if (blocked > 0) "$blocked blocked" else null).joinToString(", ")
}

@Composable
fun BoardBar(board: HermesBoard) = Column(Modifier.fillMaxWidth().padding(vertical = 4.dp), Arrangement.spacedBy(6.dp)) {
    val total = board.counts.values.sum()
    Line(board.name, style = Type.label)
    Line(board.summary(), style = Type.small, color = LocalPalette.current.muted)
    Bar(if (total > 0) board.counts.filterKeys { it.lowercase() in DONE }.values.sum().toFloat() / total else 0f, Modifier.fillMaxWidth().height(4.dp))
}
