package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.GAME_ORDER
import com.projectgraphite.slate.board.GAME_SOURCE
import com.projectgraphite.slate.link.Topic
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.widgets.Cover
import com.projectgraphite.slate.widgets.ago
import com.projectgraphite.slate.widgets.arranged
import com.projectgraphite.slate.widgets.playedFor
import kotlinx.serialization.json.put
import java.util.Locale

class GamesSheet(private val firstOrder: String, private val firstSource: String) : Sheet("Games", wide = true, scrolls = false) {
    private var query by mutableStateOf("")
    private var order by mutableStateOf(firstOrder)
    private var source by mutableStateOf(firstSource)

    override fun topics(topics: Topics): List<Topic<*>> = listOf(topics.games)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val games by slate.link.topics.games.value.collectAsStateWithLifecycle()
        val known = games ?: return Text("Waiting for the PC", color = palette.muted)
        known.running?.let { running ->
            val now = rememberTick(30_000)
            val playing = running.since?.let { " for ${playedFor(maxOf(now, slate.link.pcNow()) - it)}" }.orEmpty()
            Choice("Playing ${running.name}$playing", true, Modifier.fillMaxWidth()) { running.id?.let { sheets.open(GameSheet(it, running.name)) } }
        }
        TextBox(query, "Search your games") { query = it }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp)) {
            Options(GAME_ORDER.choices.toList(), GAME_ORDER.choices.firstOrNull { it.first == order }, { it?.second.orEmpty() }, Modifier.weight(2f)) { order = it?.first ?: order }
            Options(GAME_SOURCE.choices.toList(), GAME_SOURCE.choices.firstOrNull { it.first == source }, { it?.second.orEmpty() }, Modifier.weight(3f)) { source = it?.first ?: source }
        }
        val shown = remember(known.games, query, order, source) { known.games.arranged(query, order, source) }
        if (shown.isEmpty()) Text(if (query.isBlank()) "No games found" else "Nothing matches", color = palette.muted)
        LazyVerticalGrid(GridCells.Adaptive(120.dp), Modifier.weight(1f).fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            items(shown, key = { it.id }) { game -> Cover(game, Modifier.fillMaxWidth().aspectRatio(0.6f), named = true) { sheets.open(GameSheet(game.id, game.name)) } }
        }
        if (known.scanning) Text("Reading the NVIDIA app's library", color = palette.muted, style = Type.small)
        else TextButton("Read the NVIDIA app again", Modifier.fillMaxWidth(), "refresh") { slate.act("game.refresh") }
    }
}

class GameSheet(private val id: String, name: String) : Sheet(name) {
    override fun topics(topics: Topics): List<Topic<*>> = listOf(topics.games)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val games by slate.link.topics.games.value.collectAsStateWithLifecycle()
        val known = games ?: return Text("Waiting for the PC", color = palette.muted)
        val game = known.games.firstOrNull { it.id == id } ?: return Text("That game is no longer installed", color = palette.muted)
        val running = known.running?.takeIf { it.id == id }
        val now = rememberTick(30_000)
        Cover(game, Modifier.align(Alignment.CenterHorizontally).height(330.dp).aspectRatio(2f / 3f))
        if (running != null) {
            Text("Running" + running.since?.let { " for ${playedFor(maxOf(now, slate.link.pcNow()) - it)}" }.orEmpty())
        } else {
            TextButton("Play", Modifier.fillMaxWidth(), "play", strong = true) { slate.act("game.launch") { put("game", id) } }
        }
        val facts = listOfNotNull(
            if (game.source == "steam") "Steam" else "NVIDIA app",
            "Last played ${ago(now - game.played * 1_000)}".takeIf { game.played > 0 },
            "%.1f GB".format(Locale.ROOT, game.gb).takeIf { game.gb > 0 },
        )
        Text(facts.joinToString(", "), color = palette.muted)
        if (!game.ready) Text("Steam has an update to install first.", color = palette.muted)
        if (game.source == "steam") TextButton("Open its store page on the PC", Modifier.fillMaxWidth(), "link") {
            slate.act("link") { put("url", "https://store.steampowered.com/app/${id.removePrefix("steam:")}") }
        }
    }
}
