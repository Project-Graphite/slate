package com.projectgraphite.slate.widgets

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import android.view.HapticFeedbackConstants
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.APP_DIAL
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.KEY_NAMES
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.keySetOf
import com.projectgraphite.slate.board.keysOf
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.LocalGap
import com.projectgraphite.slate.ui.LocalGoTo
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.TileSheet
import com.projectgraphite.slate.ui.ownsHold
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.sin
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

private const val DIAL_STEP = 20f

fun aimed(key: DeckKey, program: String): DeckKey {
    val action = key.action
    if (action !is KeyAction.Hotkey || program.isEmpty()) return key
    return key.copy(
        action = KeyAction.Do("keys", buildJsonObject {
            put("keys", action.keys)
            put("program", program)
        }),
    )
}

@Composable
fun AppKeysWidget(tile: Tile, colour: Boolean) {
    val front by LocalSlate.current.link.topics.front.value.collectAsStateWithLifecycle()
    val program = front?.program.orEmpty().lowercase()
    val all = keysOf(keySetOf(program, tile.keys), tile.keys).map { aimed(it, program) }
    val keys = all.filter { it.dial.isEmpty() }
    val turned = if (tile.shows(APP_DIAL)) all.filter { it.dial.isNotEmpty() }.associateBy { it.dial } else emptyMap()
    if (keys.isEmpty() && turned.isEmpty()) return Card(detail = TileSheet(tile.id, tile.kind)) { Hint("Tap to add keys") }
    val gap = LocalGap.current
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth > maxHeight
        val dial = if (turned.isEmpty()) 0.dp else minOf(if (wide) maxHeight else maxWidth, (if (wide) maxWidth else maxHeight) * 0.4f)
        val grid = @Composable { modifier: Modifier ->
            if (keys.isNotEmpty()) KeyGrid(keys, tile[KEY_NAMES], colour, 0, modifier)
        }
        if (turned.isEmpty()) grid(Modifier.fillMaxSize())
        else if (wide) Row(Modifier.fillMaxSize(), Arrangement.spacedBy(gap), Alignment.CenterVertically) {
            grid(Modifier.weight(1f))
            Dial(turned, Modifier.size(dial))
        }
        else Column(Modifier.fillMaxSize(), Arrangement.spacedBy(gap), Alignment.CenterHorizontally) {
            grid(Modifier.weight(1f).fillMaxWidth())
            Dial(turned, Modifier.size(dial))
        }
    }
}

@Composable
private fun Dial(keys: Map<String, DeckKey>, modifier: Modifier) {
    val slate = LocalSlate.current
    val goTo = LocalGoTo.current
    val view = LocalView.current
    val palette = LocalPalette.current
    var angle by remember { mutableFloatStateOf(-90f) }
    val step by rememberUpdatedState { side: String ->
        keys[side]?.let {
            view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
            val action = it.action
            if (action is KeyAction.Do) slate.link.send(action.act) { action.with.forEach(::put) }
            else slate.run(action, goTo)
        }
    }
    Box(
        modifier.ownsHold().aspectRatio(1f).clip(CircleShape).background(palette.raised)
            .semantics { contentDescription = "Dial: ${keys["left"]?.label.orEmpty()} and ${keys["right"]?.label.orEmpty()}" }
            .pointerInput(Unit) {
                var carried = 0f
                detectDragGestures(onDragStart = { carried = 0f }) { change, _ ->
                    val centre = Offset(size.width / 2f, size.height / 2f)
                    val now = change.position - centre
                    val before = change.previousPosition - centre
                    val moved = (Math.toDegrees((atan2(now.y, now.x) - atan2(before.y, before.x)).toDouble()).toFloat() + 540f) % 360f - 180f
                    change.consume()
                    angle += moved
                    carried += moved
                    while (carried >= DIAL_STEP) {
                        carried -= DIAL_STEP
                        step("right")
                    }
                    while (carried <= -DIAL_STEP) {
                        carried += DIAL_STEP
                        step("left")
                    }
                }
            }
            .drawBehind {
                val reach = size.minDimension * 0.38f
                val turn = Math.toRadians(angle.toDouble())
                drawCircle(palette.accent, size.minDimension * 0.05f, center + Offset(cos(turn).toFloat() * reach, sin(turn).toFloat() * reach))
            },
        Alignment.Center,
    ) {
        keys["press"]?.let { press ->
            GlyphButton(press.icon, press.label, size = 56.dp) { step("press") }
        }
    }
}
