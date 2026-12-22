package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Entry
import com.projectgraphite.slate.link.Listing
import com.projectgraphite.slate.link.Topic
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.Cover
import com.projectgraphite.slate.widgets.EntryRow
import com.projectgraphite.slate.widgets.LikeButton
import com.projectgraphite.slate.widgets.LyricsView
import com.projectgraphite.slate.widgets.PlayerVolume
import com.projectgraphite.slate.widgets.Position
import com.projectgraphite.slate.widgets.Transport
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put

private suspend fun Slate.reply(action: String, build: JsonObjectBuilder.() -> Unit): JsonElement? = try {
    link.act(action, build)
} catch (error: ActionFailed) {
    notify(error.message.orEmpty(), false)
    null
}

class NowPlayingSheet(private val colour: Boolean) : Sheet("Now playing", wide = true) {
    override val topics: Topics.() -> List<Topic<*>> = { listOf(media, art, sound, spotify) }

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val media by slate.link.topics.media.value.collectAsStateWithLifecycle()
        val spotify by slate.link.topics.spotify.value.collectAsStateWithLifecycle()
        val playing = media?.takeIf { it.title.isNotEmpty() } ?: return Line("Nothing is playing on the PC", color = palette.muted)
        val mine = spotify?.takeIf { playing.app == "Spotify" }
        Cover(playing.art, colour, Modifier.align(Alignment.CenterHorizontally).size(280.dp))
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(playing.title, style = Type.title)
                Line(playing.artist, color = palette.muted)
                Line(listOf(playing.album, playing.app).filter(String::isNotEmpty).joinToString(" · "), style = Type.small, color = palette.muted)
            }
            if (mine != null) LikeButton(mine.liked)
            if (mine?.full == true && mine.uri.isNotEmpty()) GlyphButton("radio", "Start radio from this song") { slate.act("spotify.radio") { put("uri", mine.uri) } }
        }
        if (playing.duration > 0) Position(playing)
        Transport(playing)
        PlayerVolume(playing.app)
        TextButton("Lyrics", Modifier.fillMaxWidth(), "lyrics") { sheets.open(LyricsSheet()) }
        if (playing.players.size > 1) {
            Heading("Players")
            playing.players.forEach { player ->
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    Choice(player.app, player.app == playing.app, Modifier.weight(1f), player.title.ifEmpty { "Nothing loaded" }) { slate.act("media.choose") { put("value", player.id) } }
                    GlyphButton(if (player.playing) "pause" else "play", "${if (player.playing) "Pause" else "Play"} ${player.app}") { slate.act("media.toggle") { put("player", player.id) } }
                }
            }
            if (!playing.followed) TextButton("Follow whatever is playing", Modifier.fillMaxWidth(), "refresh") { slate.act("media.choose") }
        }
        val known = spotify ?: return
        if (known.full) {
            Heading("Spotify")
            val lists = listOf("Queue" to "queue", "Playlists" to "playlists", "Liked songs" to "liked", "Albums" to "albums", "Artists" to "artists", "Recently played" to "recent", "Devices" to "devices")
            TextButton("Search", Modifier.fillMaxWidth(), "search") { sheets.open(SearchSheet(colour)) }
            lists.chunked(2).forEach { pair ->
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                    pair.forEach { (title, what) -> TextButton(title, Modifier.weight(1f)) { sheets.open(ListSheet(title, what, colour)) } }
                }
            }
            Heading("Volume inside Spotify")
            Slide(known.volume, false, "Volume inside Spotify", Modifier.fillMaxWidth()) { slate.act("spotify.volume") { put("value", it) } }
        } else if (known.queue.isNotEmpty()) {
            Heading("Next in Spotify")
            known.queue.forEach { EntryRow(it, colour, onClick = null) }
        }
    }
}

class ListSheet(title: String, private val what: String, private val colour: Boolean, private val uri: String = "") : Sheet(title, scrolls = false) {
    override val topics: Topics.() -> List<Topic<*>> = { listOf(spotify) }
    private var listing by mutableStateOf<Listing?>(null)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val scope = rememberCoroutineScope()
        val spotify by slate.link.topics.spotify.value.collectAsStateWithLifecycle()
        var changes by remember { mutableIntStateOf(0) }
        val load = suspend { offset: Int ->
            slate.reply("spotify.$what") {
                if (uri.isNotEmpty()) put("uri", uri)
                if (offset > 0) put("offset", offset)
            }?.let { wire.decodeFromJsonElement<Listing>(it) }
        }
        LaunchedEffect(changes, if (what == "queue") spotify?.queue else null) {
            if (listing == null || what == "queue" || what == "devices") listing = load(0) ?: listing ?: Listing()
        }
        val shown = listing ?: return Line("Asking Spotify", color = LocalPalette.current.muted)
        shown.play?.let { context ->
            TextButton("Play all", Modifier.fillMaxWidth(), "play", strong = true) { slate.act("spotify.play") { put("uri", context) } }
        }
        if (shown.items.isEmpty()) Line("Nothing here", color = LocalPalette.current.muted)
        Entries(shown.items, colour, Modifier.weight(1f), shown.play, what == "queue", { changes++ }, shown.next.takeIf { it > 0 }?.let { next ->
            {
                scope.launch {
                    load(next)?.let { more -> listing = more.copy(items = shown.items + more.items, play = shown.play) }
                }
            }
        })
    }
}

@Composable
private fun Entries(items: List<Entry>, colour: Boolean, modifier: Modifier, context: String?, queue: Boolean, changed: () -> Unit, more: (() -> Unit)?) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val scope = rememberCoroutineScope()
    val change = { action: String, entry: Entry ->
        scope.launch {
            val done = slate.perform(action) {
                put("uri", entry.uri)
                if (entry.uid.isNotEmpty()) put("uid", entry.uid)
                if (action == "spotify.play" && context != null && entry.kind == "track") put("context", context)
            }
            if (done) changed()
        }
        Unit
    }
    LazyColumn(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        items(items) { entry ->
            val open = {
                when (entry.kind) {
                    "track" -> change(if (queue) "spotify.skip" else "spotify.play", entry)
                    "device" -> change("spotify.transfer", entry)
                    else -> sheets.open(ListSheet(entry.title, "open", colour, entry.uri))
                }
            }
            EntryRow(entry, colour, onClick = open) {
                when (entry.kind) {
                    "track" -> {
                        if (queue) GlyphButton("close", "Remove ${entry.title} from the queue") { change("spotify.remove", entry) }
                        else GlyphButton("plus", "Add ${entry.title} to the queue") { change("spotify.add", entry) }
                        GlyphButton("radio", "Start radio from ${entry.title}") { change("spotify.radio", entry) }
                    }
                    "device" -> Unit
                    else -> GlyphButton("play", "Play ${entry.title}") { change("spotify.play", entry) }
                }
            }
        }
        if (more != null) item { TextButton("Show more", Modifier.fillMaxWidth(), "arrowDown", onClick = more) }
    }
}

class SearchSheet(private val colour: Boolean) : Sheet("Search Spotify", scrolls = false) {
    private var query by mutableStateOf("")
    private var found by mutableStateOf<Listing?>(null)
    private var searched = ""

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        LaunchedEffect(query) {
            val text = query.trim()
            if (text.length > 1 && text != searched) {
                delay(450)
                found = slate.reply("spotify.search") { put("text", text) }?.let { wire.decodeFromJsonElement<Listing>(it) }
                searched = text
            }
        }
        TextBox(query, "Song, artist, album or playlist") { query = it }
        Entries(found?.items.orEmpty(), colour, Modifier.weight(1f), null, false, {}, null)
    }
}

class LyricsSheet : Sheet("Lyrics", scrolls = false) {
    override val topics: Topics.() -> List<Topic<*>> = { listOf(media, lyrics) }

    @Composable
    override fun ColumnScope.Content() {
        val media by LocalSlate.current.link.topics.media.value.collectAsStateWithLifecycle()
        val playing = media?.takeIf { it.title.isNotEmpty() } ?: return Line("Nothing is playing on the PC", color = LocalPalette.current.muted)
        Line("${playing.title} · ${playing.artist}", color = LocalPalette.current.muted)
        LyricsView(playing, Modifier.weight(1f).fillMaxWidth(), true)
    }
}
