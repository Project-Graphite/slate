package com.projectgraphite.slate.ui

import android.view.HapticFeedbackConstants
import androidx.compose.animation.core.animateIntOffsetAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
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
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.round
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.widgets.KeyIcon
import kotlinx.coroutines.delay

private val CELL = 76.dp
private val NARROWEST = 70.dp
private val BETWEEN = 6.dp
private const val FRAME = 16L

private class Taken(val id: String, val from: Offset) {
    var travel by mutableStateOf(Offset.Zero)
}

fun <T> List<T>.shifted(from: Int, to: Int) = toMutableList().apply { add(to, removeAt(from)) }

fun slotAt(x: Float, y: Float, columns: Int, step: Offset, last: Int): Int =
    ((y / step.y).toInt().coerceAtLeast(0) * columns + (x / step.x).toInt().coerceIn(0, columns - 1)).coerceIn(0, last)

@Composable
fun KeyShelf(keys: List<DeckKey>, onAdd: () -> Unit, onMove: (Int, Int) -> Unit, said: (DeckKey) -> String = { it.label.ifEmpty { "Unnamed" } }, onOpen: (Int) -> Unit) = BoxWithConstraints(Modifier.fillMaxWidth()) {
    val palette = LocalPalette.current
    val view = LocalView.current
    val density = LocalDensity.current
    val columns = ((maxWidth + BETWEEN) / (NARROWEST + BETWEEN)).toInt().coerceAtLeast(2)
    val wide = (maxWidth - BETWEEN * (columns - 1)) / columns
    val step = with(density) { Offset((wide + BETWEEN).toPx(), (CELL + BETWEEN).toPx()) }
    val place = { index: Int -> Offset(step.x * (index % columns), step.y * (index / columns)) }
    var taken by remember { mutableStateOf<Taken?>(null) }
    var top by remember { mutableFloatStateOf(0f) }
    val room = remember { BringIntoViewRequester() }
    val from = taken?.let { held -> keys.indexOfFirst { it.id == held.id } } ?: -1
    val to = taken?.let { held -> (held.from + held.travel).let { slotAt(it.x + step.x / 2, it.y + step.y / 2, columns, step, keys.lastIndex) } } ?: -1
    val order = if (from >= 0 && to >= 0) keys.shifted(from, to) else keys
    val drop by rememberUpdatedState {
        if (from >= 0 && from != to) onMove(from, to)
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
        Modifier.fillMaxWidth().height((CELL + BETWEEN) * (keys.size / columns + 1) - BETWEEN).bringIntoViewRequester(room)
            .onGloballyPositioned { laid ->
                val now = laid.positionInRoot().y
                taken?.run { travel += Offset(0f, top - now) }
                top = now
            },
    ) {
        order.forEachIndexed { index, one ->
            key(one.id) {
                val held = taken?.takeIf { it.id == one.id }
                val spot by animateIntOffsetAsState((held?.let { it.from + it.travel } ?: place(index)).round(), if (held == null) spring() else snap())
                val at by rememberUpdatedState(index)
                val name = said(one)
                Column(
                    Modifier.offset { held?.let { (it.from + it.travel).round() } ?: spot }.size(wide, CELL).zIndex(if (held == null) 0f else 1f).clip(ControlShape).background(palette.raised)
                        .border(1.dp, if (held == null) palette.raised else palette.ink, ControlShape)
                        .semantics(mergeDescendants = true) {
                            contentDescription = name
                            customActions = listOfNotNull(
                                CustomAccessibilityAction("Move earlier") { onMove(at, at - 1); true }.takeIf { at > 0 },
                                CustomAccessibilityAction("Move later") { onMove(at, at + 1); true }.takeIf { at < keys.lastIndex },
                            )
                        }
                        .clickable(role = Role.Button, onClick = rememberPress { onOpen(at) })
                        .pointerInput(one.id, step) {
                            detectDragGesturesAfterLongPress(
                                {
                                    view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                                    taken = Taken(one.id, place(at))
                                },
                                { drop() },
                                { taken = null },
                            ) { change, amount ->
                                change.consume()
                                taken?.run { travel += amount }
                            }
                        }.padding(start = 4.dp, end = 4.dp, top = 11.dp),
                    Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally,
                ) {
                    KeyIcon(one, 24.dp, false, palette.ink)
                    Text(name, color = palette.muted, style = Type.small.copy(fontSize = 11.sp, lineHeight = 14.sp), textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
            }
        }
        val end = place(keys.size)
        Box(
            Modifier.offset { IntOffset(end.x.toInt(), end.y.toInt()) }.size(wide, CELL).clip(ControlShape).border(1.dp, palette.outline, ControlShape)
                .semantics { contentDescription = "Add a key" }.clickable(role = Role.Button, onClick = rememberPress(onAdd)),
            Alignment.Center,
        ) { Glyph("plus", tint = palette.muted) }
    }
}
