package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.board.get
import androidx.compose.runtime.remember
import android.graphics.BitmapFactory
import android.util.Base64
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.GAME_ORDER
import com.projectgraphite.slate.board.GAME_SOURCE
import com.projectgraphite.slate.board.GAME_TITLES
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Game
import com.projectgraphite.slate.link.Link
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.hex
import com.projectgraphite.slate.link.sha256
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.GameSheet
import com.projectgraphite.slate.ui.GamesSheet
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.pictureFilter
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.io.File
import kotlin.math.roundToInt

val gamesKeys = listOf(
    Ready("Games", "Last played game", "game", does("game.launch"), topics = { listOf(games) }) {
        val games by link.topics.games.value.collectAsStateWithLifecycle()
        val running = games?.running
        val last = games?.games?.arranged()?.firstOrNull { it.played > 0 }
        when {
            games == null -> Face(note = "Waiting for the PC", tap = KeyAction.Page(""))
            running != null -> Face(on = true, label = running.name, since = running.since, tap = running.id?.let(::launch) ?: KeyAction.Page(""))
            last != null -> Face(label = last.name, note = "Play", tap = launch(last.id))
            else -> Face(note = "Nothing played yet", tap = KeyAction.Page(""))
        }
    },
    Ready("Games", "Look for games again", "refresh", does("game.refresh"), topics = { listOf(games) }) {
        val games by link.topics.games.value.collectAsStateWithLifecycle()
        if (games?.scanning == true) Face(on = true, note = "Looking") else null
    },
)

private fun launch(id: String): KeyAction = does("game.launch", "game" to JsonPrimitive(id))

fun List<Game>.arranged(query: String = "", order: String = "recent", source: String = "all"): List<Game> {
    val wanted = filter { (source == "all" || it.source == source) && it.name.contains(query.trim(), ignoreCase = true) }
    val byName = compareBy(String.CASE_INSENSITIVE_ORDER, Game::name)
    return wanted.sortedWith(if (order == "name") byName else compareByDescending(Game::played).then(byName))
}

fun playedFor(millis: Long): String {
    val minutes = millis.coerceAtLeast(0) / 60_000
    return if (minutes < 60) "$minutes min" else "${minutes / 60} h ${minutes % 60} min"
}

private val loaded = LruCache<String, ImageBitmap>(80)
private val asking = Mutex()

private suspend fun cover(folder: File, link: Link, id: String): ImageBitmap? = loaded[id] ?: withContext(Dispatchers.IO) {
    val file = File(folder, hex(sha256(id.toByteArray())).take(24))
    val bytes = if (file.exists()) file.readBytes() else asking.withLock {
        try {
            val sent = link.act("game.cover") { put("game", id) }
            (if (sent is JsonNull) ByteArray(0) else Base64.decode(sent.jsonPrimitive.content, Base64.DEFAULT)).also {
                folder.mkdirs()
                file.writeBytes(it)
            }
        } catch (_: ActionFailed) {
            null
        }
    }
    bytes?.let { BitmapFactory.decodeByteArray(it, 0, it.size, BitmapFactory.Options().apply { inSampleSize = 2 }) }
        ?.asImageBitmap()?.also { loaded.put(id, it) }
}

@Composable
fun Cover(game: Game, modifier: Modifier = Modifier, named: Boolean = false, onClick: (() -> Unit)? = null) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val folder = File(LocalContext.current.cacheDir, "covers")
    val board by slate.store.board.collectAsStateWithLifecycle()
    val state by slate.link.state.collectAsStateWithLifecycle()
    val image by produceState(loaded[game.id], game.id, state is LinkState.Connected) { value = cover(folder, slate.link, game.id) }
    val press = rememberPress { onClick?.invoke() }
    Column(modifier.then(if (onClick == null) Modifier else Modifier.clickable(onClickLabel = game.name, onClick = press)), Arrangement.spacedBy(4.dp)) {
        Box(Modifier.weight(1f).fillMaxWidth().clip(ControlShape).background(palette.raised), Alignment.Center) {
            image?.let { Image(it, game.name, Modifier.fillMaxSize(), contentScale = if (it.width == it.height) ContentScale.Fit else ContentScale.Crop, colorFilter = pictureFilter(board.preferences.colour)) }
                ?: Text(game.name, Modifier.padding(6.dp), palette.ink, style = Type.small, textAlign = TextAlign.Center, maxLines = 4, overflow = TextOverflow.Ellipsis)
        }
        if (named) Line(game.name, style = Type.small, color = palette.muted)
    }
}

@Composable
fun GamesWidget(tile: Tile) {
    val link = LocalSlate.current.link
    val games by link.topics.games.value.collectAsStateWithLifecycle()
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val order = tile[GAME_ORDER]
    val source = tile[GAME_SOURCE]
    Card(title = "Games", detail = GamesSheet(order, source)) {
        val known = games ?: return@Card Hint("Waiting for the PC")
        val shown = remember(known.games, order, source) { known.games.arranged(order = order, source = source) }
        if (shown.isEmpty()) return@Card Hint(if (known.scanning) "Looking for games" else "No games found")
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(6.dp)) {
            known.running?.let { running ->
                rememberTick(30_000)
                val playing = running.since?.let { " for ${playedFor(link.pcNow() - it)}" }.orEmpty()
                Line("Playing ${running.name}$playing", style = Type.strong)
            }
            BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                val gap = 8.dp
                val rows = (maxHeight / 170.dp).toInt().coerceAtLeast(1)
                val height = (maxHeight - gap * (rows - 1)) / rows
                val columns = ((maxWidth + gap) / (height * 2 / 3 + gap)).roundToInt().coerceAtLeast(1)
                val spot = Modifier.size((maxWidth - gap * (columns - 1)) / columns, height)
                val spots = rows * columns
                Column(verticalArrangement = Arrangement.spacedBy(gap)) {
                    (if (spots > 2) shown.take(spots - 1) + null else shown.take(spots)).chunked(columns).forEach { row ->
                        Row(horizontalArrangement = Arrangement.spacedBy(gap)) {
                            row.forEach { game ->
                                if (game == null) AllGames(shown.size, spot) { sheets.open(GamesSheet(order, source)) }
                                else Cover(game, spot, tile.shows(GAME_TITLES)) { sheets.open(GameSheet(game.id, game.name)) }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun AllGames(count: Int, modifier: Modifier, onClick: () -> Unit) = Column(
    modifier.clip(ControlShape).background(LocalPalette.current.raised).clickable(role = Role.Button, onClick = rememberPress(onClick)).padding(6.dp),
    Arrangement.spacedBy(4.dp, Alignment.CenterVertically),
    Alignment.CenterHorizontally,
) {
    Glyph("game", size = 28.dp)
    Text("All games", style = Type.strong, textAlign = TextAlign.Center)
    Line("$count", style = Type.small, color = LocalPalette.current.muted)
}
