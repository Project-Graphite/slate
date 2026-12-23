package com.projectgraphite.slate.widgets

import kotlinx.coroutines.launch
import kotlinx.coroutines.channels.Channel
import com.projectgraphite.slate.ui.expecting
import androidx.compose.runtime.DisposableEffect
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.MONITOR_CONTRAST
import com.projectgraphite.slate.board.MONITOR_SLIDERS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.Monitor
import com.projectgraphite.slate.link.shared
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.MonitorsSheet
import com.projectgraphite.slate.ui.Slide
import com.projectgraphite.slate.ui.Type
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.put

private val nowhere = KeyAction.Page("")

private fun stepKey(label: String, icon: String, step: Int) = Ready("Monitors", label, icon, does("monitor.brightness", "step" to JsonPrimitive(step)), topics = { listOf(monitors) }) {
    val state by link.topics.monitors.value.collectAsStateWithLifecycle()
    state?.monitors?.shared { it.brightness }?.let { Face(note = "$it%") }
}

private fun levelKey(label: String, icon: String, level: Int) = Ready("Monitors", label, icon, does("monitor.brightness", "value" to JsonPrimitive(level)), topics = { listOf(monitors) }) {
    val state by link.topics.monitors.value.collectAsStateWithLifecycle()
    val levels = state?.monitors?.mapNotNull { it.brightness }.orEmpty()
    Face(on = levels.isNotEmpty() && levels.all { it == level }, note = "$level%")
}

private fun screenKey(label: String, icon: String, action: String, pick: (List<Monitor>) -> Monitor?, face: (Monitor) -> Face?) =
    Ready("Monitors", label, icon, does(action), topics = { listOf(monitors) }) {
        val state by link.topics.monitors.value.collectAsStateWithLifecycle()
        val known = state ?: return@Ready Face(note = "Waiting for the PC", tap = nowhere)
        pick(known.monitors)?.let(face) ?: Face(note = "Not supported", tap = nowhere)
    }

val monitorsKeys = listOf(
    stepKey("Brighter", "sun", 10),
    stepKey("Dimmer", "moon", -10),
    levelKey("Full brightness", "sun", 100),
    levelKey("Night brightness", "moon", 20),
    screenKey("Next input on the main screen", "monitor", "monitor.input", { all -> all.firstOrNull { it.primary && it.input?.next() != null } }) { screen ->
        screen.input?.next()?.let { next ->
            Face(note = screen.input.name, tap = does("monitor.input", "monitor" to JsonPrimitive(screen.id), "value" to JsonPrimitive(next.value)))
        }
    },
    screenKey("Second screen power", "power", "monitor.off", { all -> all.firstOrNull { !it.primary && it.on != null } }) { screen ->
        val off = screen.on == false
        Face(on = off, note = if (off) "Off" else "On", tap = does(if (off) "monitor.on" else "monitor.off", "monitor" to JsonPrimitive(screen.id)))
    },
)

@Composable
fun MonitorLevel(label: String, what: String, value: Int, monitor: String? = null) {
    val slate = LocalSlate.current
    val (shown, expect) = expecting(value, "$monitor $what")
    val queue = remember(what, monitor) { Channel<Pair<Int, Boolean>>(Channel.CONFLATED) }
    DisposableEffect(queue) {
        slate.scope.launch {
            for ((level, drag) in queue) slate.perform("monitor.$what") {
                monitor?.let { put("monitor", it) }
                put("value", level)
                if (drag) put("drag", true)
            }
        }
        onDispose { queue.close() }
    }
    val send = { level: Int, drag: Boolean -> expect(level) { queue.trySend(level to drag).isSuccess } }
    Column(Modifier.fillMaxWidth()) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Line(label, Modifier.weight(1f), Type.small, LocalPalette.current.muted)
            Line("$shown%", style = Type.strong)
        }
        Slide(shown, false, "$label $what", onRelease = { send(it, false) }) { send(it, true) }
    }
}

@Composable
fun MonitorsWidget(tile: Tile) {
    val state by LocalSlate.current.link.topics.monitors.value.collectAsStateWithLifecycle()
    Card(title = "Monitors", detail = MonitorsSheet()) {
        val all = state?.monitors ?: return@Card Hint("Reading the monitors. This takes a few seconds")
        val adjustable = all.filter { it.brightness != null }
        if (adjustable.isEmpty()) return@Card Hint(if (all.isEmpty()) "No monitor found" else "No monitor lets the PC change its brightness")
        val sliders = tile[MONITOR_SLIDERS]
        val together = sliders != "each" && adjustable.size > 1
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()), Arrangement.spacedBy(6.dp)) {
            if (together) {
                MonitorLevel("All monitors", "brightness", adjustable.shared { it.brightness } ?: 0)
                if (tile.shows(MONITOR_CONTRAST)) all.shared { it.contrast }?.let { MonitorLevel("All monitors, contrast", "contrast", it) }
            }
            if (sliders != "all" || !together) adjustable.forEach { screen ->
                MonitorLevel(screen.name, "brightness", screen.brightness ?: 0, screen.id)
                if (tile.shows(MONITOR_CONTRAST)) screen.contrast?.let { MonitorLevel("${screen.name}, contrast", "contrast", it, screen.id) }
            }
        }
    }
}
