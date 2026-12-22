package com.projectgraphite.slate.widgets

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.PAD_SCROLL
import com.projectgraphite.slate.board.PAD_SPEED
import com.projectgraphite.slate.board.PAD_TAPS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.tools.DRAG_HOLD_MILLIS
import com.projectgraphite.slate.tools.Finger
import com.projectgraphite.slate.tools.Pad
import com.projectgraphite.slate.tools.PadSetup
import com.projectgraphite.slate.tools.Stroke
import com.projectgraphite.slate.tools.merged
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.TrackpadSheet
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.serialization.json.put
import kotlin.math.exp
import kotlin.math.hypot
import kotlin.math.roundToInt

fun padSetup(tile: Tile?) = if (tile == null) PadSetup() else PadSetup(tile[PAD_SPEED].toFloat() / 100, tile[PAD_SCROLL] == "natural", tile[PAD_TAPS] == "yes")

fun Slate.stroke(stroke: Stroke) = when (stroke) {
    is Stroke.Move -> link.send("input.move") { put("dx", stroke.dx); put("dy", stroke.dy) }
    is Stroke.Scroll -> link.send("input.scroll") { put("dx", stroke.dx); put("dy", stroke.dy) }
    is Stroke.Zoom -> link.send("input.zoom") { put("by", stroke.by) }
    is Stroke.Click -> link.send("input.click") { put("button", stroke.button) }
    is Stroke.Button -> link.send("input.button") { put("button", stroke.button); put("down", stroke.down) }
    is Stroke.Press -> link.send("input.press") { put("keys", stroke.keys) }
}

@Composable
fun TrackpadWidget(tile: Tile) = Card(title = "Trackpad", detail = TrackpadSheet(tile.id)) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val buttons = maxHeight > 200.dp
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
            PadSurface(padSetup(tile), Modifier.weight(1f).fillMaxWidth())
            if (buttons) MouseButtons()
        }
    }
}

@Composable
fun MouseButtons() {
    val slate = LocalSlate.current
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        listOf("left" to "Left", "middle" to "Middle", "right" to "Right").forEach { (button, name) ->
            TextButton(name, Modifier.weight(1f)) { slate.stroke(Stroke.Click(button)) }
        }
    }
}

private class Glide(val x: Float, val y: Float)

@Composable
fun PadSurface(setup: PadSetup, modifier: Modifier) {
    val slate = LocalSlate.current
    val view = LocalView.current
    val state by slate.link.state.collectAsStateWithLifecycle()
    val pad = remember { Pad(slop = 8f) }
    pad.setup = setup
    val queue = remember { mutableListOf<Stroke>() }
    val waiting = remember { Channel<Unit>(Channel.CONFLATED) }
    var glide by remember { mutableStateOf<Glide?>(null) }
    var dragging by remember { mutableStateOf(false) }
    val flush = {
        merged(queue).forEach { slate.stroke(it) }
        queue.clear()
    }
    LaunchedEffect(Unit) {
        for (signal in waiting) {
            withFrameNanos { }
            flush()
        }
    }
    LaunchedEffect(glide) {
        val from = glide ?: return@LaunchedEffect
        var speed = Offset(from.x, from.y)
        var carried = Offset.Zero
        var last = withFrameNanos { it }
        while (hypot(speed.x, speed.y) > 0.08f) {
            val now = withFrameNanos { it }
            val millis = (now - last) / 1_000_000f
            last = now
            carried += speed * millis
            val x = carried.x.roundToInt()
            val y = carried.y.roundToInt()
            carried -= Offset(x.toFloat(), y.toFloat())
            if (x != 0 || y != 0) slate.stroke(Stroke.Scroll(x, y))
            speed *= exp(-millis / 325f)
        }
    }
    LaunchedEffect(dragging) {
        while (dragging) {
            delay(1_000)
            slate.link.send("input.alive")
        }
    }
    DisposableEffect(Unit) { onDispose { if (pad.drags) slate.stroke(Stroke.Button("left", false)) } }
    Box(
        modifier.clip(ControlShape).background(LocalPalette.current.raised).pointerInput(Unit) {
            val take = { fingers: List<Finger>, time: Long ->
                val strokes = pad.update(fingers, time)
                if (strokes.isNotEmpty()) {
                    if (strokes.any { it is Stroke.Click }) view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    queue += strokes
                    if (strokes.all { it is Stroke.Move || it is Stroke.Scroll }) waiting.trySend(Unit) else flush()
                }
                dragging = pad.drags
            }
            awaitEachGesture {
                val down = awaitFirstDown(requireUnconsumed = false)
                down.consume()
                glide = null
                take(listOf(Finger(down.id.value, down.position.x / density, down.position.y / density)), down.uptimeMillis)
                var latest = down.uptimeMillis
                var held = false
                while (true) {
                    val event = if (held) awaitPointerEvent()
                    else withTimeoutOrNull((down.uptimeMillis + DRAG_HOLD_MILLIS - latest).coerceAtLeast(1)) { awaitPointerEvent() }
                    if (event == null) {
                        held = true
                        if (pad.hold()) view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                        continue
                    }
                    event.changes.forEach { it.consume() }
                    latest = event.changes.first().uptimeMillis
                    val fingers = event.changes.filter { it.pressed }.map { Finger(it.id.value, it.position.x / density, it.position.y / density) }
                    take(fingers, latest)
                    if (fingers.isEmpty()) break
                }
                if (pad.scrolled && hypot(pad.speedX, pad.speedY) > 0.4f) glide = Glide(pad.speedX, pad.speedY)
            }
        },
        Alignment.Center,
    ) {
        if (state !is LinkState.Connected) Hint("The PC is not connected")
    }
}
