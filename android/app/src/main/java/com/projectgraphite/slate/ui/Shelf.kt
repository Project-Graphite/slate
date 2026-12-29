package com.projectgraphite.slate.ui

import android.view.HapticFeedbackConstants
import androidx.compose.animation.core.animateIntOffsetAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.round
import androidx.compose.ui.zIndex
import com.projectgraphite.slate.board.with
import com.projectgraphite.slate.widgets.run
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.drop
import kotlinx.serialization.json.add

private const val FRAME = 16L

private class Taken(val id: String, val from: Offset) {
    var travel by mutableStateOf(Offset.Zero)
}

fun <T> List<T>.shifted(from: Int, to: Int) = toMutableList().apply { add(to, removeAt(from)) }

fun slotAt(x: Float, y: Float, columns: Int, step: Offset, last: Int): Int =
    ((y / step.y).toInt().coerceAtLeast(0) * columns + (x / step.x).toInt().coerceIn(0, columns - 1)).coerceIn(0, last)

@Composable
fun <T> Shelf(
    all: List<T>,
    id: (T) -> String,
    least: Dp,
    high: (Dp) -> Dp,
    gap: Dp,
    shape: Shape,
    said: (T) -> String,
    onOpen: (Int) -> Unit,
    onMove: (Int, Int) -> Unit,
    modifier: Modifier = Modifier,
    moves: Boolean = true,
    below: MutableState<Boolean>? = null,
    onBelow: (Int) -> Unit = {},
    end: @Composable ((Modifier) -> Unit)? = null,
    cell: @Composable (T, Boolean, Modifier) -> Unit,
) = BoxWithConstraints(modifier.fillMaxWidth()) {
    val view = LocalView.current
    val columns = ((maxWidth + gap) / (least + gap)).toInt().coerceAtLeast(2)
    val wide = (maxWidth - gap * (columns - 1)) / columns
    val tall = high(wide)
    val step = with(LocalDensity.current) { Offset((wide + gap).toPx(), (tall + gap).toPx()) }
    val rows = (all.size - (if (end == null) 1 else 0)) / columns + 1
    val place = { index: Int -> Offset(step.x * (index % columns), step.y * (index / columns)) }
    var taken by remember { mutableStateOf<Taken?>(null) }
    var top by remember { mutableFloatStateOf(0f) }
    val room = remember { BringIntoViewRequester() }
    val from = taken?.let { held -> all.indexOfFirst { id(it) == held.id } } ?: -1
    val centre = taken?.let { it.from + it.travel + step / 2f } ?: Offset.Zero
    val out = below != null && from >= 0 && centre.y > rows * step.y
    val to = if (from < 0 || out) from else slotAt(centre.x, centre.y, columns, step, all.lastIndex)
    val order = if (from >= 0) all.shifted(from, to) else all
    if (below != null) LaunchedEffect(out) { below.value = out }
    val drop by rememberUpdatedState {
        if (out) onBelow(from) else if (from != to) onMove(from, to)
        taken = null
    }
    taken?.let { held ->
        LaunchedEffect(held) {
            while (true) {
                val at = held.from + held.travel
                room.bringIntoView(Rect(at - Offset(0f, step.y), at + Offset(step.x, step.y * 2)))
                delay(FRAME)
            }
        }
    }
    Box(
        Modifier.fillMaxWidth().height((tall + gap) * rows - gap).bringIntoViewRequester(room)
            .onGloballyPositioned { laid ->
                val now = laid.positionInRoot().y
                taken?.run { travel += Offset(0f, top - now) }
                top = now
            },
    ) {
        order.forEachIndexed { index, one ->
            key(id(one)) {
                val held = taken?.takeIf { it.id == id(one) }
                val spot by animateIntOffsetAsState((held?.let { it.from + it.travel } ?: place(index)).round(), if (held == null) spring() else snap())
                val at by rememberUpdatedState(index)
                val name = said(one)
                cell(
                    one, held != null,
                    Modifier.offset { held?.let { (it.from + it.travel).round() } ?: spot }.size(wide, tall).zIndex(if (held == null) 0f else 1f).clip(shape)
                        .semantics(mergeDescendants = true) {
                            contentDescription = name
                            if (moves) customActions = listOfNotNull(
                                CustomAccessibilityAction("Move earlier") { onMove(at, at - 1); true }.takeIf { at > 0 },
                                CustomAccessibilityAction("Move later") { onMove(at, at + 1); true }.takeIf { at < all.lastIndex },
                            )
                        }
                        .clickable(role = Role.Button, onClick = rememberPress { onOpen(at) })
                        .then(
                            if (!moves) Modifier else Modifier.pointerInput(id(one), step) {
                                detectDragGesturesAfterLongPress(
                                    {
                                        view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                                        taken = Taken(id(one), place(at))
                                    },
                                    { drop() },
                                    { taken = null },
                                ) { change, amount ->
                                    change.consume()
                                    taken?.run { travel += amount }
                                }
                            },
                        ),
                )
            }
        }
        end?.invoke(Modifier.offset { place(all.size).round() }.size(wide, tall))
    }
}
