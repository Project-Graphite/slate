package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.RowScope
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
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.GAME_ORDER
import com.projectgraphite.slate.board.GAME_SOURCE
import com.projectgraphite.slate.widgets.Cover
import com.projectgraphite.slate.widgets.ago
import com.projectgraphite.slate.widgets.arranged
import com.projectgraphite.slate.widgets.playedFor
import kotlinx.coroutines.launch
import kotlinx.serialization.json.put
import java.util.Locale

class GamesSheet(private val firstOrder: String, private val firstSource: String) : Sheet("Games", wide = true, scrolls = false) {
    private var query by mutableStateOf("")
    private var order by mutableStateOf(firstOrder)
    private var source by mutableStateOf(firstSource)

    override val topics = listOf("games")

    @Composable
    override fun RowScope.Actions() {
        val slate = LocalSlate.current
        val scope = rememberCoroutineScope()
        val games by slate.link.topics.games.value.collectAsStateWithLifecycle()
        var asked by remember { mutableStateOf(false) }
        GlyphButton("refresh", "Look for games again", enabled = !asked && games?.scanning != true) {
            asked = true
            scope.launch {
                slate.perform("game.refresh")
                asked = false
            }
        }
    }

    @OptIn(ExperimentalLayoutApi::class)
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val games by slate.link.topics.games.value.collectAsStateWithLifecycle()
        val known = games ?: return Text("Waiting for the PC", color = palette.muted)
        known.running?.let { running ->
            rememberTick(30_000)
            val playing = running.since?.let { " for ${playedFor(slate.link.pcNow() - it)}" }.orEmpty()
            Choice("Playing ${running.name}$playing", true, Modifier.fillMaxWidth()) { running.id?.let { sheets.open(GameSheet(it, running.name)) } }
        }
        TextBox(query, "Search your games") { query = it }
        Options(GAME_ORDER.choices.toList(), GAME_ORDER.choices.firstOrNull { it.first == order }, { it?.second.orEmpty() }) { order = it?.first ?: order }
        val sources = GAME_SOURCE.choices.filter { (id, _) -> id == "all" || known.games.any { it.source == id } }
        val chosen = source.takeIf { wanted -> sources.any { it.first == wanted } } ?: "all"
        if (sources.size > 2) FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) {
            sources.forEach { (id, name) -> Choice(name, id == chosen) { source = id } }
        }
        val shown = remember(known.games, query, order, chosen) { known.games.arranged(query, order, chosen) }
        if (shown.isEmpty()) Text(if (query.isNotBlank()) "Nothing matches" else if (known.scanning) "Looking for games" else "No games found. Add folders with games in Slate on the PC, under Connections", color = palette.muted)
        LazyVerticalGrid(GridCells.Adaptive(120.dp), Modifier.weight(1f).fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            items(shown, key = { it.id }) { game -> Cover(game, Modifier.fillMaxWidth().aspectRatio(0.6f), named = true) { sheets.open(GameSheet(game.id, game.name)) } }
        }
    }
}

class GameSheet(private val id: String, name: String) : Sheet(name) {
    override val topics = listOf("games")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val games by slate.link.topics.games.value.collectAsStateWithLifecycle()
        val known = games ?: return Text("Waiting for the PC", color = palette.muted)
        val game = known.games.firstOrNull { it.id == id } ?: return Text("That game is no longer listed", color = palette.muted)
        val running = known.running?.takeIf { it.id == id }
        val now = rememberTick(30_000)
        Cover(game, Modifier.align(Alignment.CenterHorizontally).height(330.dp).aspectRatio(2f / 3f))
        if (running != null) {
            Text("Running" + running.since?.let { " for ${playedFor(slate.link.pcNow() - it)}" }.orEmpty())
        } else {
            TextButton("Play", Modifier.fillMaxWidth(), "play", strong = true) { slate.act("game.launch") { put("game", id) } }
        }
        val from = GAME_SOURCE.choices.firstOrNull { it.first == game.source }?.second
        Line(listOfNotNull(from, "%.1f GB".format(Locale.ROOT, game.gb).takeIf { game.gb > 0 }).joinToString(", "), color = palette.muted)
        if (game.played > 0) Line("Last played ${ago(now - game.played * 1_000)}", color = palette.muted)
        if (!game.ready) Text(if (game.source == "steam") "Steam has an update to install first." else "Windows cannot start this game right now. Check it in the Xbox app.", color = palette.muted)
        if (game.source == "steam") TextButton("Open its store page on the PC", Modifier.fillMaxWidth(), "link") {
            slate.act("link") { put("url", "https://store.steampowered.com/app/${id.removePrefix("steam:")}") }
        }
        HoldButton("Hold to hide this game", Modifier.fillMaxWidth()) { slate.act("game.hide") { put("game", id) } }
    }
}
