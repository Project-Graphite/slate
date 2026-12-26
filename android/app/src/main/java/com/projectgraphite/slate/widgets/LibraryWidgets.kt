package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.board.get
import kotlinx.coroutines.launch
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.onScreen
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
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.LISTEN_PC
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.library.TabletSound
import com.projectgraphite.slate.ui.SleepSheet
import com.projectgraphite.slate.ui.rememberTick
import com.projectgraphite.slate.board.PHOTO_FIT
import com.projectgraphite.slate.board.PHOTO_INTERVAL
import com.projectgraphite.slate.board.PHOTO_ORDER
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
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
)

@Composable
fun LibraryWidgets(tile: Tile, preferences: Preferences) {
    if (tile.kind == Kind.PHOTOS) PhotosWidget(tile, preferences.colour) else ListenWidget(tile)
}

private class Shot(val picture: ImageBitmap, val name: String, val id: String)

@Composable
private fun PhotosWidget(tile: Tile, colour: Boolean) {
    val slate = LocalSlate.current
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
    val active = onScreen()
    var armed by remember(shot?.id, controls) { mutableStateOf(false) }

    LaunchedEffect(shuffled, active) {
        while (active) {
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
    val current = ids.getOrNull(at.mod(ids.size.coerceAtLeast(1)))
    LaunchedEffect(current, box, fill, active) {
        if (!active || current == null || box.first == 0) return@LaunchedEffect
        if (shot?.id != current) try {
            val answer = slate.link.act("photos.picture") {
                put("id", current)
                put("width", box.first)
                put("height", box.second)
                put("fill", fill)
            }.jsonObject
            decoded(answer)?.let { shot = Shot(it, answer["name"]?.jsonPrimitive?.contentOrNull.orEmpty(), current) }
        } catch (error: ActionFailed) {
            slate.note(error.message.orEmpty(), false)
        }
        delay(tile[PHOTO_INTERVAL].toLong() * 1_000)
        while (pause) delay(1_000)
        at++
    }
    LaunchedEffect(controls, at, paused, armed) {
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
                if (armed) TextButton("Never show again", icon = "close", strong = true) {
                    val hidden = shown.id
                    ids = ids - hidden
                    controls = false
                    slate.scope.launch { if (!slate.perform("photos.hide") { put("id", hidden) }) ids = ids + hidden }
                } else {
                    GlyphButton("previous", "Previous picture") { at-- }
                    GlyphButton(if (paused) "play" else "pause", if (paused) "Resume" else "Pause") { paused = !paused }
                    GlyphButton("next", "Next picture") { at++ }
                    GlyphButton("close", "Do not show this picture again") { armed = true }
                }
            }
        }
    }
}

suspend fun decoded(answer: JsonObject): ImageBitmap? = answer["image"]?.jsonPrimitive?.contentOrNull?.let {
    withContext(Dispatchers.Default) { decodeImage(Base64.getDecoder().decode(it)) }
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
