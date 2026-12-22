package com.projectgraphite.slate.ui

import android.util.LruCache
import android.widget.VideoView
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.CameraSource
import com.projectgraphite.slate.link.MediaServer
import com.projectgraphite.slate.link.ServerItem
import com.projectgraphite.slate.link.ServerPlaying
import com.projectgraphite.slate.link.StreamChoice
import com.projectgraphite.slate.link.Topic
import com.projectgraphite.slate.link.positionAt
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.decoded
import com.projectgraphite.slate.widgets.rememberTabletSong
import kotlinx.coroutines.delay
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import java.util.Locale
import kotlin.math.roundToInt

private val artwork = LruCache<String, ImageBitmap>(60)

@Composable
private fun ServerArt(server: String, art: String, colour: Boolean, modifier: Modifier) {
    val link = LocalSlate.current.link
    val key = "$server:$art"
    val picture by produceState(artwork[key], key) {
        value = artwork[key]
        if (value == null && art.isNotEmpty()) try {
            val answer = link.act("$server.art") { put("art", art) }.jsonPrimitive.contentOrNull ?: return@produceState
            value = decodeImage(java.util.Base64.getDecoder().decode(answer))?.also { artwork.put(key, it) }
        } catch (_: ActionFailed) {
            value = null
        }
    }
    Box(modifier.clip(ControlShape).background(LocalPalette.current.raised), Alignment.Center) {
        picture?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, colorFilter = pictureFilter(colour)) }
            ?: Glyph("play", tint = LocalPalette.current.muted)
    }
}

@Composable
fun ServerNow(server: String, playing: ServerPlaying, colour: Boolean, compact: Boolean) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val send = { what: String ->
        slate.act("$server.control") {
            put("player", playing.player)
            put("what", what)
        }
    }
    Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            ServerArt(server, playing.art, colour, Modifier.size(if (compact) 48.dp else 88.dp))
            Column(Modifier.weight(1f)) {
                Line(playing.title, style = Type.title)
                Line(playing.sub, color = palette.muted)
                Line(listOf(playing.name, playing.user).filter { it.isNotEmpty() }.joinToString(" · "), style = Type.small, color = palette.muted)
            }
        }
        if (!compact && playing.duration > 0) {
            if (playing.state == "playing") rememberTick(1_000)
            val position = playing.positionAt(slate.link.pcNow())
            Slide((position * 100f / playing.duration).roundToInt(), !playing.control, "Position", onRelease = {
                if (playing.control) slate.act("$server.seek") {
                    put("player", playing.player)
                    put("value", playing.duration * it / 100)
                }
            }) {}
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                Line(clock(position), style = Type.small, color = palette.muted)
                Line(clock(playing.duration), style = Type.small, color = palette.muted)
            }
        }
        if (playing.control) Row(Modifier.fillMaxWidth(), Arrangement.SpaceEvenly) {
            GlyphButton("previous", "Previous") { send("previous") }
            GlyphButton(if (playing.state == "playing") "pause" else "play", if (playing.state == "playing") "Pause" else "Play", size = 56.dp, glyph = 30.dp) { send("toggle") }
            GlyphButton("next", "Next") { send("next") }
            GlyphButton("close", "Stop") { send("stop") }
        }
        if (!compact && playing.control) playing.volume?.let { volume ->
            Slide(volume, false, "${playing.name} volume") {
                slate.act("$server.volume") {
                    put("id", playing.player)
                    put("value", it)
                }
            }
        }
    }
}

private fun clock(millis: Long): String {
    val seconds = millis / 1_000
    return if (seconds >= 3_600) "%d:%02d:%02d".format(Locale.ROOT, seconds / 3_600, seconds / 60 % 60, seconds % 60)
    else "%d:%02d".format(Locale.ROOT, seconds / 60, seconds % 60)
}

@Composable
fun ItemRow(server: String, item: ServerItem, colour: Boolean, onClick: (() -> Unit)?) {
    val palette = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clip(ControlShape)
            .clickable(enabled = onClick != null) { onClick?.invoke() }
            .padding(vertical = 4.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        ServerArt(server, item.art, colour, Modifier.size(48.dp))
        Column(Modifier.weight(1f)) {
            Line(item.title, style = Type.strong)
            Line(item.sub, style = Type.small, color = palette.muted)
            item.progress?.let { Bar(it.toFloat(), Modifier.fillMaxWidth().padding(top = 2.dp).heightIn(min = 3.dp)) }
        }
    }
}

@Composable
private fun Players(state: MediaServer, chosen: String, onChoose: (String) -> Unit) {
    val players = state.players.filter { it.control }
    if (players.isEmpty()) return Line("No player that can be controlled is open", color = LocalPalette.current.muted)
    Heading("Start on")
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
        players.forEach { player -> Choice(player.name.ifEmpty { player.product }, player.id == chosen) { onChoose(player.id) } }
    }
}

private fun MediaServer.startOn(chosen: String) = players.filter { it.control }.let { open -> open.firstOrNull { it.id == chosen } ?: open.firstOrNull() }?.id.orEmpty()

private class Picking {
    var player by mutableStateOf("")
}

@Composable
private fun Items(server: String, items: List<ServerItem>, player: String, colour: Boolean, onOpen: (ServerItem) -> Unit) {
    val slate = LocalSlate.current
    items.forEach { item ->
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f)) {
                ItemRow(server, item, colour) {
                    if (item.open) onOpen(item)
                    else if (player.isEmpty()) slate.notify("Open a player first", false)
                    else slate.act("$server.start") {
                        put("player", player)
                        put("item", item.id)
                    }
                }
            }
            if (item.open && item.play && player.isNotEmpty()) GlyphButton("play", "Play ${item.title}") {
                slate.act("$server.start") {
                    put("player", player)
                    put("item", item.id)
                }
            }
        }
    }
}

class MediaServerSheet(private val server: String, name: String, private val topic: Topic<MediaServer>, private val colour: Boolean) : Sheet(name, wide = true) {
    override val topics = listOf(topic.key)
    private val picking = Picking()

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val state by topic.value.collectAsStateWithLifecycle()
        val known = state ?: return Line("Waiting for the PC")
        if (!known.ready) return Line(known.why.ifEmpty { "Set this up under Services in the PC window" })
        val open = { item: ServerItem -> sheets.open(BrowseSheet(server, topic, item.id, item.title, colour, picking.player)) }
        known.playing.forEach { playing ->
            ServerNow(server, playing, colour, compact = false)
            Tracks(server, playing, "Audio", "audio", playing.audio)
            Tracks(server, playing, "Subtitles", "subtitle", playing.subtitles)
            if (playing.queue.isNotEmpty()) {
                Heading("Queue")
                playing.queue.forEach { queued ->
                    ItemRow(server, ServerItem(queued.id, if (queued.on) "▶ ${queued.title}" else queued.title, queued.sub, queued.art), colour, if (!playing.control) null else ({
                        slate.act("$server.jump") {
                            put("player", playing.player)
                            put("entry", queued.id)
                        }
                    }))
                }
            }
        }
        picking.player = known.startOn(picking.player)
        Players(known, picking.player) { picking.player = it }
        TextButton("Browse the libraries", icon = "folder") { sheets.open(BrowseSheet(server, topic, "", "Libraries", colour, picking.player)) }
        listOf("Continue watching" to known.continuing, "Next up" to known.next, "Latest" to known.latest)
            .filter { it.second.isNotEmpty() }
            .forEach { (heading, items) ->
                Heading(heading)
                Items(server, items, picking.player, colour, open)
            }
    }
}

@Composable
private fun Tracks(server: String, playing: ServerPlaying, heading: String, what: String, choices: List<StreamChoice>) {
    if (choices.isEmpty() || !playing.control) return
    val slate = LocalSlate.current
    val choose = { stream: String ->
        slate.act("$server.$what") {
            put("player", playing.player)
            put("stream", stream)
        }
    }
    Heading(heading)
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
        if (what == "subtitle") Choice("Off", choices.none { it.on }) { choose(if (server == "plex") "0" else "-1") }
        choices.forEach { choice -> Choice(choice.title, choice.on) { choose(choice.id) } }
    }
}

private class BrowseSheet(
    private val server: String,
    private val topic: Topic<MediaServer>,
    private val at: String,
    title: String,
    private val colour: Boolean,
    player: String,
) : Sheet(title, wide = true) {
    override val topics = listOf(topic.key)
    private val picking = Picking().also { it.player = player }

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val state by topic.value.collectAsStateWithLifecycle()
        var trouble by remember { mutableStateOf<String?>(null) }
        val items by produceState<List<ServerItem>?>(null, at) {
            try {
                val answer = slate.link.act("$server.browse") { put("at", at) }.jsonObject["items"]
                value = answer?.let { wire.decodeFromJsonElement(ListSerializer(ServerItem.serializer()), it) }.orEmpty()
            } catch (error: ActionFailed) {
                trouble = error.message
            }
        }
        state?.let { known ->
            picking.player = known.startOn(picking.player)
            Players(known, picking.player) { picking.player = it }
        }
        val found = items ?: return Line(trouble ?: "Loading")
        if (found.isEmpty()) Line("Nothing here")
        Items(server, found, picking.player, colour) { sheets.open(BrowseSheet(server, topic, it.id, it.title, colour, picking.player)) }
    }
}

@Composable
fun CameraView(camera: String, colour: Boolean, every: Long, modifier: Modifier) {
    val slate = LocalSlate.current
    val owner = LocalLifecycleOwner.current
    var picture by remember(camera) { mutableStateOf<ImageBitmap?>(null) }
    var direct by remember(camera) { mutableStateOf<String?>(null) }
    var trouble by remember(camera) { mutableStateOf<String?>(null) }
    var size by remember { mutableStateOf(640 to 360) }
    val box by rememberUpdatedState(size)
    LaunchedEffect(camera, every, owner) {
        owner.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            var seen: Long? = null
            while (direct == null) {
                try {
                    val answer = slate.link.act("camera.frame") {
                        put("camera", camera)
                        put("width", box.first)
                        put("height", box.second)
                        seen?.let { put("after", it) }
                    }.jsonObject
                    direct = answer["direct"]?.jsonPrimitive?.contentOrNull
                    decoded(answer)?.let {
                        picture = it
                        seen = answer["number"]?.jsonPrimitive?.longOrNull
                    }
                    trouble = null
                    delay(every)
                } catch (error: ActionFailed) {
                    trouble = error.message
                    delay(5_000)
                }
            }
        }
    }
    Box(modifier.pointerInput(Unit) { size = this.size.width.coerceAtLeast(1) to this.size.height.coerceAtLeast(1) }, Alignment.Center) {
        val url = direct
        val shown = picture
        if (url != null && trouble == null) AndroidView(
            { context ->
                VideoView(context).apply {
                    setOnErrorListener { _, _, _ ->
                        trouble = "This tablet cannot play that camera. Set the path to ffmpeg on the PC"
                        true
                    }
                    setOnPreparedListener { it.setVolume(0f, 0f) }
                    setVideoPath(url)
                    start()
                }
            },
            Modifier.aspectRatio(16f / 9f),
            onRelease = { it.stopPlayback() },
        )
        else if (shown != null && trouble == null) Image(shown, "Camera picture", Modifier.fillMaxSize(), contentScale = ContentScale.Fit, colorFilter = pictureFilter(colour))
        else Hint(trouble ?: "Connecting to the camera", Modifier.padding(16.dp))
    }
}

class CameraSheet(private val camera: CameraSource, private val colour: Boolean) : Sheet(camera.name, wide = true, scrolls = false) {
    @Composable
    override fun ColumnScope.Content() {
        CameraView(camera.id, colour, 200, Modifier.weight(1f).fillMaxWidth())
        if (camera.moves) Row(Modifier.fillMaxWidth(), Arrangement.SpaceEvenly) {
            MoveButton(camera.id, "back", "Turn left", -0.5, 0.0, 0.0)
            MoveButton(camera.id, "arrowUp", "Tilt up", 0.0, 0.5, 0.0)
            MoveButton(camera.id, "arrowDown", "Tilt down", 0.0, -0.5, 0.0)
            MoveButton(camera.id, "forward", "Turn right", 0.5, 0.0, 0.0)
            MoveButton(camera.id, "plus", "Zoom in", 0.0, 0.0, 0.5)
            MoveButton(camera.id, "volumeDown", "Zoom out", 0.0, 0.0, -0.5)
        }
    }
}

@Composable
private fun MoveButton(camera: String, icon: String, description: String, x: Double, y: Double, zoom: Double) {
    val slate = LocalSlate.current
    var held by remember { mutableStateOf(false) }
    LaunchedEffect(held) {
        while (held) {
            slate.act("camera.move") {
                put("camera", camera)
                put("x", x)
                put("y", y)
                put("zoom", zoom)
            }
            delay(2_000)
        }
    }
    Box(
        Modifier.size(56.dp).clip(ControlShape).background(if (held) LocalPalette.current.accent else LocalPalette.current.raised)
            .pointerInput(Unit) {
                awaitEachGesture {
                    awaitFirstDown()
                    held = true
                    try {
                        waitForUpOrCancellation()
                    } finally {
                        held = false
                        slate.act("camera.stop") { put("camera", camera) }
                    }
                }
            },
        Alignment.Center,
    ) { Glyph(icon, description = description, tint = if (held) LocalPalette.current.onInk else LocalPalette.current.ink) }
}

class TabletQueueSheet : Sheet("Queue on this tablet") {
    @Composable
    override fun ColumnScope.Content() {
        val song = rememberTabletSong(true) ?: return Line("Nothing is playing on this tablet")
        if (song.queue.isEmpty()) Line("This player shares no queue")
        song.queue.forEach { queued ->
            Choice(queued.title, queued.playing, Modifier.fillMaxWidth(), queued.sub.ifEmpty { null }) { song.controls?.skipToQueueItem(queued.id) }
        }
    }
}

@Composable
fun SoundSigns() {
    val sound = LocalSlate.current.tabletSound
    val listening by sound.listening.collectAsStateWithLifecycle()
    val speaking by sound.speaking.collectAsStateWithLifecycle()
    val muted by sound.muted.collectAsStateWithLifecycle()
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally)) {
        if (listening) TextButton("Listening to the PC. Stop", icon = "headphones", strong = true, onClick = sound::stopListening)
        if (speaking) TextButton(if (muted) "Microphone muted. Stop" else "Microphone on. Stop", icon = if (muted) "micOff" else "mic", strong = true, onClick = sound::stopSpeaking)
    }
}
