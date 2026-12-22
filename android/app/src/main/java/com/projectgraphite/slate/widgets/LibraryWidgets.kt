package com.projectgraphite.slate.widgets

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.CAMERA_NAME
import com.projectgraphite.slate.board.CAMERA_RATE
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.LISTEN_PC
import com.projectgraphite.slate.board.MIC_DELAY
import com.projectgraphite.slate.board.MIC_GAIN
import com.projectgraphite.slate.board.MIC_MUTED
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.library.TabletSound
import com.projectgraphite.slate.ui.SleepSheet
import com.projectgraphite.slate.ui.rememberTick
import com.projectgraphite.slate.board.PHOTO_FIT
import com.projectgraphite.slate.board.PHOTO_INTERVAL
import com.projectgraphite.slate.board.PHOTO_ORDER
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.SERVER_LISTS
import com.projectgraphite.slate.board.SERVER_PLAYER
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.MediaServer
import com.projectgraphite.slate.link.Topic
import com.projectgraphite.slate.link.shownPlaying
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.CameraSheet
import com.projectgraphite.slate.ui.CameraView
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.ItemRow
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.ServerNow
import com.projectgraphite.slate.ui.MediaServerSheet
import com.projectgraphite.slate.ui.Slide
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.decodeImage
import com.projectgraphite.slate.ui.pictureFilter
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.util.Base64

fun TabletSound.listen(tile: Tile) = listen(tile[LISTEN_PC] == "yes")

fun TabletSound.speak(tile: Tile) = speak(tile[MIC_GAIN].toInt(), tile[MIC_DELAY].toInt(), tile.shows(MIC_MUTED))

val libraryKeys = listOf(
    Ready("Sound", "Sleep timer", "moon", does("sleeptimer.set"), sheet = SleepSheet(), topics = { listOf(library.sleep) }) {
        val timer by link.topics.library.sleep.value.collectAsStateWithLifecycle()
        val left = timer?.ends?.minus(rememberTick(30_000))?.takeIf { it > 0 }
        Face(on = left != null, note = left?.let(::span))
    },
    Ready("Sound", "Listen to the PC", "headphones", KeyAction.Tool("listen")) {
        val on by tabletSound.listening.collectAsStateWithLifecycle()
        Face(on = on, icon = if (on) "headphones" else "headphonesOff")
    },
    Ready("Sound", "Device microphone", "mic", KeyAction.Tool("microphone")) {
        val on by tabletSound.speaking.collectAsStateWithLifecycle()
        Face(on = on)
    },
    Ready("Sound", "Mute the device microphone", "micOff", KeyAction.Tool("microphone.mute")) {
        val muted by tabletSound.muted.collectAsStateWithLifecycle()
        Face(on = muted)
    },
)

@Composable
fun LibraryWidgets(tile: Tile, preferences: Preferences) {
    val topics = LocalSlate.current.link.topics.library
    when (tile.kind) {
        Kind.PLEX -> ServerWidget(tile, preferences.colour, "plex", "Plex", topics.plex)
        Kind.JELLYFIN -> ServerWidget(tile, preferences.colour, "jellyfin", "Jellyfin", topics.jellyfin)
        Kind.PHOTOS -> PhotosWidget(tile, preferences.colour)
        Kind.CAMERA -> CameraWidget(tile, preferences.colour)
        Kind.LISTEN -> ListenWidget(tile)
        else -> MicrophoneWidget(tile)
    }
}

@Composable
private fun ServerWidget(tile: Tile, colour: Boolean, server: String, name: String, topic: Topic<MediaServer>) {
    val state by topic.value.collectAsStateWithLifecycle()
    Card(detail = MediaServerSheet(server, name, topic, colour)) {
        val known = state ?: return@Card Hint("Waiting for the PC")
        if (!known.ready) return@Card Hint(known.why.ifEmpty { "Set up $name under Services in the PC window" })
        val playing = known.shownPlaying(tile[SERVER_PLAYER])
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val height = maxHeight
            if (playing != null) ServerNow(server, playing, colour, compact = height < 260.dp)
            else {
                val items = if (tile.shows(SERVER_LISTS)) (known.continuing + known.next + known.latest).distinctBy { it.id } else emptyList()
                if (items.isEmpty()) Hint("Nothing is playing on $name")
                else Column {
                    items.take((height / 56.dp).toInt().coerceAtLeast(1)).forEach { ItemRow(server, it, colour, null) }
                }
            }
        }
    }
}

private class Shot(val picture: ImageBitmap, val name: String, val id: String)

@Composable
private fun PhotosWidget(tile: Tile, colour: Boolean) {
    val slate = LocalSlate.current
    val owner = LocalLifecycleOwner.current
    val shuffled = tile[PHOTO_ORDER] == "shuffle"
    val fill = tile[PHOTO_FIT] == "fill"
    var shot by remember { mutableStateOf<Shot?>(null) }
    var trouble by remember { mutableStateOf<String?>(null) }
    var ids by remember(shuffled) { mutableStateOf(emptyList<String>()) }
    var at by remember { mutableIntStateOf(0) }
    var paused by remember { mutableStateOf(false) }
    var controls by remember { mutableStateOf(false) }
    var box by remember { mutableStateOf(0 to 0) }
    val pause by rememberUpdatedState(paused)

    LaunchedEffect(shuffled, owner) {
        owner.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (true) {
                try {
                    val found = slate.link.act("photos.list").jsonObject["ids"]?.jsonArray.orEmpty().map { it.jsonPrimitive.content }
                    if (found.toSet() != ids.toSet()) ids = if (shuffled) found.shuffled() else found
                    trouble = if (found.isEmpty()) "No pictures were found" else null
                    delay(300_000)
                } catch (error: ActionFailed) {
                    trouble = error.message
                    delay(10_000)
                }
            }
        }
    }
    val current = ids.getOrNull(at.mod(ids.size.coerceAtLeast(1)))
    LaunchedEffect(current, box, fill, owner) {
        if (current == null || box.first == 0) return@LaunchedEffect
        owner.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            if (shot?.id != current) try {
                val answer = slate.link.act("photos.picture") {
                    put("id", current)
                    put("width", box.first)
                    put("height", box.second)
                    put("fill", fill)
                }.jsonObject
                decoded(answer)?.let { shot = Shot(it, answer["name"]?.jsonPrimitive?.contentOrNull.orEmpty(), current) }
            } catch (error: ActionFailed) {
                slate.notify(error.message.orEmpty(), false)
            }
            delay(tile[PHOTO_INTERVAL].toLong() * 1_000)
            while (pause) delay(1_000)
            at++
        }
    }
    LaunchedEffect(controls, at, paused) {
        if (controls) {
            delay(5_000)
            controls = false
        }
    }
    Card(padding = 0.dp) {
        BoxWithConstraints(Modifier.fillMaxSize().clickable(onClickLabel = "Show controls") { controls = !controls }) {
            val size = constraints.maxWidth to constraints.maxHeight
            LaunchedEffect(size) { box = size }
            val shown = shot
            if (shown == null) Hint(trouble ?: "Loading pictures", Modifier.padding(16.dp))
            else Crossfade(shown, animationSpec = tween(400), label = "photo") {
                Image(it.picture, it.name, Modifier.fillMaxSize(), contentScale = if (fill) ContentScale.Crop else ContentScale.Fit, colorFilter = pictureFilter(colour))
            }
            if (controls && shown != null) Row(
                Modifier.align(Alignment.BottomCenter).padding(8.dp).clip(ControlShape).background(LocalPalette.current.surface),
                Arrangement.spacedBy(4.dp),
            ) {
                GlyphButton("previous", "Previous picture") { at-- }
                GlyphButton(if (paused) "play" else "pause", if (paused) "Resume" else "Pause") { paused = !paused }
                GlyphButton("next", "Next picture") { at++ }
                GlyphButton("close", "Do not show this picture again") {
                    slate.tell {
                        val said = slate.link.act("photos.hide") { put("id", shown.id) }.jsonPrimitive.content
                        ids = ids - shown.id
                        said
                    }
                }
            }
        }
    }
}

suspend fun decoded(answer: JsonObject): ImageBitmap? = answer["image"]?.jsonPrimitive?.contentOrNull?.let {
    withContext(Dispatchers.Default) { decodeImage(Base64.getDecoder().decode(it)) }
}

@Composable
private fun CameraWidget(tile: Tile, colour: Boolean) {
    val cameras by LocalSlate.current.link.topics.library.cameras.value.collectAsStateWithLifecycle()
    val wanted = tile[CAMERA_NAME]
    val camera = cameras?.let { known -> known.firstOrNull { it.name.equals(wanted, ignoreCase = true) } ?: known.firstOrNull().takeIf { wanted.isEmpty() } }
    val every = tile[CAMERA_RATE].toLong()
    Card(padding = 0.dp, detail = camera?.let { CameraSheet(it, colour) }) {
        when {
            camera != null -> CameraView(camera.id, colour, every, Modifier.fillMaxSize())
            cameras == null -> Hint("Waiting for the PC")
            wanted.isEmpty() -> Hint("Add a camera under Services in the PC window", Modifier.padding(16.dp))
            else -> Hint("No camera is called $wanted", Modifier.padding(16.dp))
        }
    }
}

@Composable
private fun ListenWidget(tile: Tile) {
    val sound = LocalSlate.current.tabletSound
    val on by sound.listening.collectAsStateWithLifecycle()
    val volume by sound.volume.collectAsStateWithLifecycle()
    Card {
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val tall = maxHeight > 130.dp
            Column(Modifier.fillMaxSize(), Arrangement.Center, Alignment.CenterHorizontally) {
                GlyphButton(if (on) "headphones" else "headphonesOff", if (on) "Stop listening" else "Listen to the PC", size = 64.dp, glyph = 34.dp, active = on) {
                    if (on) sound.stopListening() else sound.listen(tile)
                }
                if (tall) Line(if (on) "Hearing the PC" else "Tap to hear the PC", style = Type.small, color = LocalPalette.current.muted)
                if (tall && on) Slide(volume, false, "Listening volume", onChange = sound::volume)
            }
        }
    }
}

@Composable
private fun MicrophoneWidget(tile: Tile) {
    val slate = LocalSlate.current
    val sound = slate.tabletSound
    val context = LocalContext.current
    val on by sound.speaking.collectAsStateWithLifecycle()
    val muted by sound.muted.collectAsStateWithLifecycle()
    val level by sound.level.collectAsStateWithLifecycle()
    val start = { sound.speak(tile) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) start() else slate.notify("Slate may not use the microphone. Allow it in the tablet's settings for Slate", false)
    }
    Card {
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val tall = maxHeight > 130.dp
            Column(Modifier.fillMaxSize(), Arrangement.Center, Alignment.CenterHorizontally) {
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    GlyphButton("mic", if (on) "Stop the microphone" else "Use this tablet as the PC microphone", size = 64.dp, glyph = 34.dp, active = on) {
                        if (on) sound.stopSpeaking()
                        else if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) start()
                        else ask.launch(Manifest.permission.RECORD_AUDIO)
                    }
                    if (on) GlyphButton("micOff", if (muted) "Unmute" else "Mute", size = 64.dp, glyph = 30.dp, active = muted) { sound.mute(!muted) }
                }
                if (tall) Line(if (!on) "Tap to talk to the PC" else if (muted) "Muted" else "The microphone is on", style = Type.small, color = LocalPalette.current.muted)
                if (on) Bar(level / 100f, Modifier.padding(top = 8.dp).fillMaxWidth().height(6.dp))
            }
        }
    }
}
