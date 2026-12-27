package com.projectgraphite.slate.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.IntSize
import com.projectgraphite.slate.board.Side
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest

private const val QUIET = 500L
private const val LEAVES = 200

enum class Called { NO, SOON, NOW }

fun dockTurns(after: Int, shown: Boolean, kept: Boolean, held: Boolean, called: Called): Long? = when {
    after == 0 || kept -> 0L.takeUnless { shown }
    held -> null
    shown -> after * 1_000L
    called == Called.SOON -> QUIET
    called == Called.NOW -> 0L
    else -> null
}

fun Side.edgeHolds(at: Offset, size: IntSize, edge: Float) = when (this) {
    Side.TOP -> at.y < edge
    Side.LEFT -> at.x < edge
    Side.RIGHT -> at.x > size.width - edge
    Side.BOTTOM, Side.FLOATING, Side.HIDDEN -> at.y > size.height - edge
}

class DockRest(val there: () -> Boolean, val gone: () -> Float, private val fingers: DockFingers) {
    val held get() = fingers.held
    val lifts get() = fingers.lifts

    fun call() {
        fingers.called = Called.NOW
        fingers.lifts++
    }

    fun noticing(side: Side, turning: () -> Boolean) = Modifier.pointerInput(side) {
        awaitPointerEventScope {
            var fromEdge = false
            while (true) {
                val down = awaitPointerEvent(PointerEventPass.Initial).changes.filter { it.pressed }
                if (down.isNotEmpty() && !fingers.held) fromEdge = side.edgeHolds(down.first().position, size, EDGE.toPx())
                if (down.isEmpty() && fingers.held) {
                    fingers.called = if (fromEdge || turning()) Called.NOW else Called.SOON
                    fingers.lifts++
                }
                fingers.held = down.isNotEmpty()
            }
        }
    }
}

class DockFingers {
    var held by mutableStateOf(false)
    var lifts by mutableIntStateOf(0)
    var called = Called.NO
}

@Composable
fun rememberDockRest(after: Int, kept: Boolean, resting: Boolean, moves: Boolean): DockRest {
    val fingers = remember { DockFingers() }
    var shown by remember(resting) { mutableStateOf(true) }
    LaunchedEffect(after, kept, resting) {
        snapshotFlow { Triple(shown, fingers.held, fingers.lifts) }.collectLatest { (shows, held) ->
            delay(dockTurns(after, shows, kept || resting, held, fingers.called) ?: return@collectLatest)
            fingers.called = Called.NO
            shown = !shows
        }
    }
    val gone = animateFloatAsState(if (shown) 0f else 1f, if (moves) tween(LEAVES) else snap())
    val there = remember(resting) { derivedStateOf { shown || gone.value < 1f } }
    return remember(there, gone) { DockRest(there::value, gone::value, fingers) }
}

fun Modifier.leaving(side: Side, gone: () -> Float) = graphicsLayer {
    val way = gone()
    when (side) {
        Side.TOP -> translationY = -size.height * way
        Side.LEFT -> translationX = -size.width * way
        Side.RIGHT -> translationX = size.width * way
        Side.BOTTOM, Side.FLOATING, Side.HIDDEN -> translationY = size.height * way
    }
}
