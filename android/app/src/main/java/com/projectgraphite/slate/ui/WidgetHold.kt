package com.projectgraphite.slate.ui

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.changedToDownIgnoreConsumed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import com.projectgraphite.slate.board.Tile

class WidgetHold {
    var taken = false
}

val LocalHold = staticCompositionLocalOf<WidgetHold?> { null }
val LocalSetUp = staticCompositionLocalOf<((Tile, Tile?) -> Unit)?> { null }

@Composable
fun Modifier.ownsHold(): Modifier {
    val hold = LocalHold.current ?: return this
    return pointerInput(hold) {
        awaitPointerEventScope {
            while (true) if (awaitPointerEvent(PointerEventPass.Initial).changes.any(PointerInputChange::changedToDownIgnoreConsumed)) hold.taken = true
        }
    }
}

private suspend fun AwaitPointerEventScope.rests(first: PointerInputChange, hold: WidgetHold) = withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) {
    while (true) {
        val change = awaitPointerEvent(PointerEventPass.Final).changes.singleOrNull()
        if (hold.taken || change?.pressed != true || (change.position - first.position).getDistance() > viewConfiguration.touchSlop) break
    }
} == null

@Composable
fun Modifier.heldFor(hold: WidgetHold, onHeld: (() -> Unit)?): Modifier {
    val view = LocalView.current
    val open by rememberUpdatedState(onHeld)
    return ownsHold().pointerInput(hold) {
        awaitEachGesture {
            val first = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            hold.taken = false
            if (!rests(first, hold)) return@awaitEachGesture
            open?.let {
                view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                it()
            } ?: return@awaitEachGesture
            do {
                val changes = awaitPointerEvent(PointerEventPass.Initial).changes
                changes.forEach(PointerInputChange::consume)
            } while (changes.any(PointerInputChange::pressed))
        }
    }
}
