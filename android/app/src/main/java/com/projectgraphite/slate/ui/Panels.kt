package com.projectgraphite.slate.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.input.pointer.util.addPointerInputChange
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.link.PcApp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlin.math.abs

val EDGE = 24.dp
private val CLOSING_BAND = 96.dp
private val UNDER_DOCK = 8.dp
private val BUTTON_PULL = 40.dp

enum class Panel(val way: Int) { PAGE(1), APPS(-1) }

enum class AppGroup(val id: String?, val title: String) { APPS("app", "Apps"), GAMES("game", "Games"), SYSTEM("system", "System"), EXTRAS("extra", "Extras"), ALL(null, "All") }

fun List<PcApp>.matching(query: String, group: AppGroup) = filter { (group.id == null || it.group == group.id) && it.name.contains(query.trim(), ignoreCase = true) }

class Panels(private val scope: CoroutineScope) {
    var shown by mutableStateOf<Panel?>(null)
        private set
    var front by mutableStateOf<Panel?>(null)
        private set
    var pulled by mutableFloatStateOf(0f)
        private set
    var corner = Offset.Zero
    var dock = Rect.Zero
    var listAtTop = { true }
    var apps by mutableStateOf<List<PcApp>?>(null)
    var group by mutableStateOf(AppGroup.APPS)
    private var moving: Job? = null

    fun open(panel: Panel) {
        shown = panel
        settle(true)
    }

    fun close() = settle(false)

    fun pull(panel: Panel, by: Float) {
        moving?.cancel()
        shown = panel
        pulled = (pulled + by).coerceIn(0f, 1f)
    }

    fun settle(open: Boolean, speed: Float = 0f) {
        moving?.cancel()
        if (shown == null) return
        moving = scope.launch {
            animate(pulled, if (open) 1f else 0f, speed, spring(stiffness = 700f, visibilityThreshold = 0.001f)) { value, _ -> pulled = value.coerceIn(0f, 1f) }
            if (!open) shown = null
            front = shown
        }
    }
}

fun pulls(moved: Offset, way: Int, slop: Float, least: Float): Boolean? = when {
    moved.getDistance() <= slop -> null
    abs(moved.x) >= abs(moved.y) || (moved.y > 0) != (way > 0) -> false
    abs(moved.y) < least -> null
    else -> true
}

fun Modifier.panelSwipes(panels: Panels, enabled: Boolean, top: Dp) = pointerInput(panels, enabled, top) {
    awaitEachGesture {
        val first = awaitFirstDown(requireUnconsumed = false, PointerEventPass.Initial)
        val from = first.position
        val onDock = panels.dock.contains(from + panels.corner)
        val open = panels.shown
        val panel = when {
            !enabled -> null
            open == Panel.PAGE -> open.takeIf { from.y > size.height - CLOSING_BAND.toPx() }
            open == Panel.APPS -> open.takeIf { from.y < CLOSING_BAND.toPx() || panels.listAtTop() }
            from.y < top.toPx() -> Panel.PAGE
            from.y > size.height - EDGE.toPx() || onDock && from.y > size.height / 2 -> Panel.APPS
            else -> null
        }
        val onButtons = when (open) {
            null -> onDock && from.y < size.height - UNDER_DOCK.toPx()
            else -> open == Panel.PAGE && from.y < size.height - EDGE.toPx()
        }
        val speed = VelocityTracker()
        var wanted = panel
        var claimed = false
        var last = from.y
        while (wanted != null) {
            val change = awaitPointerEvent(PointerEventPass.Initial).changes.firstOrNull { it.id == first.id } ?: break
            val moved = change.position - from
            if (!claimed) {
                val pulls = pulls(moved, if (open == null) wanted.way else -wanted.way, viewConfiguration.touchSlop, if (onButtons) BUTTON_PULL.toPx() else 0f)
                claimed = pulls == true
                if (pulls == false) wanted = null
                last = change.position.y
            }
            if (claimed && wanted != null) {
                speed.addPointerInputChange(change)
                panels.pull(wanted, (change.position.y - last) / size.height * wanted.way)
                last = change.position.y
                change.consume()
            }
            if (!change.pressed) break
        }
        if (claimed && panel != null) {
            val pace = speed.calculateVelocity().y / size.height * panel.way
            panels.settle(if (abs(pace) > 0.6f) pace > 0 else panels.pulled > if (open == null) 0.25f else 0.75f, pace)
        }
    }
}

fun Modifier.behind(panels: Panels, playing: Boolean) = graphicsLayer {
    val covered = if (panels.shown == null) 0f else panels.pulled
    alpha = when {
        covered == 1f -> 0f
        playing -> 1f
        else -> 1f - 0.6f * covered
    }
    if (panels.shown != null && !playing) compositingStrategy = CompositingStrategy.Offscreen
}

@Composable
fun PulledPanel(panels: Panels, panel: Panel, content: @Composable ColumnScope.() -> Unit) {
    BackHandler(panels.shown == panel, panels::close)
    Column(
        Modifier.fillMaxSize().graphicsLayer {
            translationY = (if (panels.shown == panel) panels.pulled - 1f else -2f) * size.height * panel.way
            compositingStrategy = CompositingStrategy.Offscreen
        }.background(LocalPalette.current.background).pointerInput(Unit) {},
        content = content,
    )
}

@Composable
fun PanelHandle(modifier: Modifier = Modifier) = Box(modifier.size(44.dp, 4.dp).background(LocalPalette.current.faint, CircleShape))
