package com.projectgraphite.slate.ui

import android.view.HapticFeedbackConstants
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.zIndex
import com.projectgraphite.slate.board.with
import com.projectgraphite.slate.tools.span
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.runningFold

private const val PATIENCE = 2_000L

fun landing(lengths: List<Int>, gap: Float, from: Int, travel: Float): Int {
    val starts = lengths.runningFold(0f) { at, length -> at + length + gap }
    val centre = starts[from] + lengths[from] / 2f + travel
    val passed = { index: Int -> starts[index] + lengths[index] / 2f }
    return (from + 1..lengths.lastIndex).takeWhile { centre > passed(it) }.lastOrNull() ?: (from - 1 downTo 0).takeWhile { centre < passed(it) }.lastOrNull() ?: from
}

class Order(size: Int, private val gap: Float) {
    private val lengths = MutableList(size) { 0 }
    var from by mutableStateOf<Int?>(null)
        private set
    var landed by mutableStateOf<Int?>(null)
        private set
    private var travel by mutableFloatStateOf(0f)
    private val aimed by derivedStateOf { from?.let { landing(lengths, gap, it, travel) } }

    fun measured(index: Int, length: Int) {
        lengths[index] = length
    }

    fun take(index: Int) {
        travel = 0f
        landed = null
        from = index
    }

    fun pull(by: Float) {
        travel += by
    }

    fun drop(): Int? = aimed.also { if (it == from) reset() else landed = it }

    fun reset() {
        from = null
        landed = null
    }

    fun follows(index: Int) = index == from && landed == null

    fun shift(index: Int): Float {
        val from = from ?: return 0f
        if (follows(index)) return travel
        val to = aimed ?: return 0f
        val span = { at: Int -> lengths[at] + gap }
        return when (index) {
            from -> ((from + 1..to).sumOf { span(it).toDouble() } - (to until from).sumOf { span(it).toDouble() }).toFloat()
            in from + 1..to -> -span(from)
            in to until from -> span(from)
            else -> 0f
        }
    }
}

@Composable
fun rememberOrder(ids: List<String>, gap: Dp): Order {
    val between = with(LocalDensity.current) { gap.toPx() }
    val order = remember(ids, between) { Order(ids.size, between) }
    LaunchedEffect(order, order.landed) {
        if (order.landed == null) return@LaunchedEffect
        delay(PATIENCE)
        order.reset()
    }
    return order
}

@Composable
fun Modifier.ordered(order: Order, index: Int, upright: Boolean): Modifier {
    val moved by key(order) { animateFloatAsState(order.shift(index), if (order.follows(index)) snap() else spring()) }
    return zIndex(if (index == order.from) 1f else 0f).onSizeChanged { order.measured(index, if (upright) it.height else it.width) }.graphicsLayer { if (upright) translationY = moved else translationX = moved }
}

@Composable
fun Modifier.carries(order: Order, index: Int, upright: Boolean, afterHold: Boolean, onDrop: (Int) -> Unit): Modifier {
    val view = LocalView.current
    val drop by rememberUpdatedState(onDrop)
    return pointerInput(order, index) {
        val begin = { _: Offset ->
            view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
            order.take(index)
        }
        val end = { order.drop()?.let { drop(it) } ?: Unit }
        val follow = { change: PointerInputChange, by: Offset ->
            change.consume()
            order.pull(if (upright) by.y else by.x)
        }
        if (afterHold) detectDragGesturesAfterLongPress(begin, end, order::reset, follow) else detectDragGestures(begin, end, order::reset, follow)
    }
}
