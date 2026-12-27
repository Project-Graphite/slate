package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Entry
import com.projectgraphite.slate.link.Listing
import com.projectgraphite.slate.link.Watching
import com.projectgraphite.slate.link.playerOf
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.tools.hangCover
import com.projectgraphite.slate.widgets.Cover
import com.projectgraphite.slate.widgets.EntryRow
import com.projectgraphite.slate.widgets.LikeButton
import com.projectgraphite.slate.widgets.LyricsView
import com.projectgraphite.slate.widgets.PlayerVolume
import com.projectgraphite.slate.widgets.Position
import com.projectgraphite.slate.widgets.SavedButton
import com.projectgraphite.slate.widgets.Transport
import com.projectgraphite.slate.widgets.withoutSpotify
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
    @Composable
    override fun ColumnScope.Content() {
        Watching(1_000) { listOf(media, art, sound, spotify) }
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val media by slate.link.topics.media.value.collectAsStateWithLifecycle()
        val spotify by slate.link.topics.spotify.value.collectAsStateWithLifecycle()
        val sound by slate.link.topics.sound.value.collectAsStateWithLifecycle()
        val playing = media?.takeIf { it.title.isNotEmpty() } ?: return Line("Nothing is playing on the PC", color = palette.muted)
        val here = spotify?.takeIf { playing.app == "Spotify" }
        val mine = here?.takeIf { it.reached }
        Cover(playing.art, colour, Modifier.align(Alignment.CenterHorizontally).size(280.dp))
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(playing.title, style = Type.title)
                Line(playing.artist, color = palette.muted)
                Line(listOf(playing.album, playing.app).filter(String::isNotEmpty).joinToString(" · "), style = Type.small, color = palette.muted)
            }
            if (mine != null) {
                LikeButton(mine.liked)
                SavedButton(mine, colour)
            }
            if (mine?.full == true && !mine.own && mine.uri.isNotEmpty()) GlyphButton("radio", "Start radio from this song") { slate.act("spotify.radio") { put("uri", mine.uri) } }
        }
        if (playing.duration > 0) Position(playing)
        Transport(playing)
        PlayerVolume(playing.app)
        here?.why?.let { MendRow(withoutSpotify(it), here.fix) }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton("Lyrics", Modifier.weight(1f), "lyrics") { sheets.open(LyricsSheet()) }
            TextButton("Album wall", Modifier.weight(1f), "expand", enabled = playing.playing, onClick = slate::hangCover)
        }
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
            sound?.playerOf("Spotify")?.let { app ->
                Heading("Spotify in the Windows mixer")
                Slide(app.volume, app.muted, "Spotify in the Windows mixer", Modifier.fillMaxWidth()) { slate.act("audio.volume") { put("app", app.name); put("value", it) } }
            }
        } else if (known.queue.isNotEmpty()) {
            Heading("Next in Spotify")
            known.queue.forEach { EntryRow(it, colour, onClick = null) }
        }
    }
}

class ListSheet(title: String, private val what: String, private val colour: Boolean, private val uri: String = "") : Sheet(title, scrolls = false) {
    private var listing by mutableStateOf<Listing?>(null)

    @Composable
    override fun ColumnScope.Content() {
        Watching(1_000) { listOf(spotify) }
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
        val shown = listing ?: return Line("Waiting for the PC", color = LocalPalette.current.muted)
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
    val spotify by slate.link.topics.spotify.value.collectAsStateWithLifecycle()
    val own = spotify?.own == true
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
                        if (!queue) GlyphButton("plus", "Add ${entry.title} to the queue") { change("spotify.add", entry) }
                        else if (!own) GlyphButton("close", "Remove ${entry.title} from the queue") { change("spotify.remove", entry) }
                        if (!own) GlyphButton("radio", "Start radio from ${entry.title}") { change("spotify.radio", entry) }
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
        TextBox(query, "Song, artist, album or playlist", draft = false) { query = it }
        Entries(found?.items.orEmpty(), colour, Modifier.weight(1f), null, false, {}, null)
    }
}

class LyricsSheet : Sheet("Lyrics", scrolls = false) {
    @Composable
    override fun ColumnScope.Content() {
        Watching(1_000) { listOf(media, lyrics) }
        val media by LocalSlate.current.link.topics.media.value.collectAsStateWithLifecycle()
        val playing = media?.takeIf { it.title.isNotEmpty() } ?: return Line("Nothing is playing on the PC", color = LocalPalette.current.muted)
        Line("${playing.title} · ${playing.artist}", color = LocalPalette.current.muted)
        LyricsView(playing, Modifier.weight(1f).fillMaxWidth(), true)
    }
}

class SavedSheet(private val uri: String, private val song: String, private val colour: Boolean) : Sheet("Add to playlist", scrolls = false) {
    private var query by mutableStateOf("")
    private var naming by mutableStateOf<String?>(null)
    private var listing by mutableStateOf<Listing?>(null)
    private var held by mutableStateOf(emptySet<String>())

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val scope = rememberCoroutineScope()
        val load = suspend { offset: Int ->
            slate.reply("spotify.saved") {
                put("uri", uri)
                put("text", query.trim())
                put("offset", offset)
            }?.let { wire.decodeFromJsonElement<Listing>(it) }?.also { found -> held = held + found.items.filter { it.active }.map { it.uri } }
        }
        LaunchedEffect(query) {
            if (listing != null) delay(300)
            listing = load(0) ?: listing ?: Listing()
        }
        val set = { entry: Entry, on: Boolean ->
            held = if (on) held + entry.uri else held - entry.uri
            scope.launch {
                val done = slate.perform("spotify.save") {
                    put("uri", uri)
                    put("context", entry.uri)
                    put("on", on)
                }
                if (!done) held = if (on) held - entry.uri else held + entry.uri
            }
            Unit
        }
        Line(song, color = palette.muted)
        TextBox(query, "Find a playlist", draft = false) { query = it }
        val name = naming
        if (name == null) TextButton("New playlist", Modifier.fillMaxWidth(), "plus") { naming = "" }
        else Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            TextBox(name, "Name of the playlist", Modifier.weight(1f)) { naming = it }
            GlyphButton("check", "Create the playlist", enabled = name.isNotBlank()) {
                scope.launch {
                    val done = slate.perform("spotify.create") {
                        put("text", name.trim())
                        put("uri", uri)
                    }
                    if (done) {
                        naming = null
                        listing = load(0) ?: listing
                    }
                }
            }
            GlyphButton("close", "Keep it as it was") { naming = null }
        }
        val shown = listing ?: return Line("Waiting for the PC", color = palette.muted)
        if (shown.items.isEmpty()) return Line("No playlist found", color = palette.muted)
        val (saved, others) = shown.items.partition { it.active }
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            for ((title, playlists) in listOf("Saved in" to saved, "Recents" to others)) {
                if (playlists.isEmpty()) continue
                item(title) { Heading(title) }
                items(playlists, { it.uri }) { entry ->
                    val on = entry.uri in held
                    EntryRow(entry.copy(active = false), colour, Modifier.semantics { toggleableState = ToggleableState(on) }, { set(entry, !on) }) { Tick(on) }
                }
            }
            if (shown.next > 0) item("more") {
                TextButton("Show more", Modifier.fillMaxWidth(), "arrowDown") {
                    scope.launch { load(shown.next)?.let { more -> listing = more.copy(items = (shown.items + more.items).distinctBy { it.uri }) } }
                }
            }
        }
    }
}

@Composable
private fun Tick(on: Boolean) {
    val palette = LocalPalette.current
    Box(
        Modifier.padding(end = 8.dp).size(26.dp).clip(CircleShape)
            .background(if (on) palette.accent else palette.surface)
            .border(2.dp, if (on) palette.accent else palette.muted, CircleShape),
        Alignment.Center,
    ) { if (on) Glyph("check", tint = palette.onInk, size = 16.dp) }
}
