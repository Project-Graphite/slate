package com.projectgraphite.slate.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.nearest
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.BatteryHistory
import com.projectgraphite.slate.link.BatteryPoint
import com.projectgraphite.slate.link.title
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.BatteryRow
import com.projectgraphite.slate.widgets.ago
import com.projectgraphite.slate.widgets.batteryIcon
import com.projectgraphite.slate.widgets.lasting
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.put

class BatteriesSheet : Sheet("Batteries") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val batteries by slate.link.topics.batteries.value.collectAsStateWithLifecycle()
        val board by slate.store.board.collectAsStateWithLifecycle()
        val (hidden, shown) = batteries.orEmpty().partition { it.hidden }
        if (batteries.isNullOrEmpty()) Line("No battery levels reported yet", color = LocalPalette.current.muted)
        shown.forEach { BatteryRow(it, board.preferences.lowBattery, Modifier.clip(ControlShape).clickable { sheets.open(BatterySheet(it.name)) }) }
        if (hidden.isNotEmpty()) Heading("Hidden")
        hidden.forEach { BatteryRow(it, board.preferences.lowBattery, Modifier.clip(ControlShape).clickable { sheets.open(BatterySheet(it.name)) }) }
        Heading("Low battery threshold")
        Options(listOf(10, 20, 30), nearest(listOf(10, 20, 30), board.preferences.lowBattery), { "$it%" }) { level -> slate.store.change { it.copy(preferences = it.preferences.copy(lowBattery = level)) } }
    }
}

class BatterySheet(private val device: String) : Sheet("Battery") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val batteries by slate.link.topics.batteries.value.collectAsStateWithLifecycle()
        val board by slate.store.board.collectAsStateWithLifecycle()
        val battery = batteries?.firstOrNull { it.name == device } ?: return Line("The PC no longer reports this device", color = palette.muted)
        val now = rememberTick(60_000)
        val history by produceState(emptyList<BatteryPoint>(), battery.level, battery.charging) {
            try {
                value = wire.decodeFromJsonElement(BatteryHistory.serializer(), slate.link.act("batteries.history") { put("name", device) }).points
            } catch (error: ActionFailed) {
                slate.notify(error.message.orEmpty(), false)
            }
        }
        val set = { change: JsonObjectBuilder.() -> Unit ->
            slate.act("batteries.set") {
                put("name", device)
                change()
            }
        }
        BatteryRow(battery, board.preferences.lowBattery)
        Line(battery.left?.let { "About ${lasting(it)} left" } ?: "An estimate appears after the battery level starts to drop", style = Type.small, color = palette.muted)
        Line(
            when {
                battery.charging == true -> "Charging now"
                else -> battery.charged?.let { "Last charged ${ago(now - it * 1_000)}" } ?: "No charge seen yet"
            },
            style = Type.small, color = palette.muted,
        )
        if (history.size > 1) {
            Heading("Level since ${ago(now - history.first().at * 1_000)}")
            Canvas(Modifier.fillMaxWidth().height(120.dp)) {
                val start = history.first().at
                val span = (now / 1_000 - start).coerceAtLeast(1).toFloat()
                val place = { at: Long, level: Int -> Offset((at - start) / span * size.width, size.height * (1 - level / 100f)) }
                drawLine(palette.outline, Offset(0f, size.height), Offset(size.width, size.height), 1.dp.toPx())
                (history + history.last().copy(at = now / 1_000)).zipWithNext { from, to ->
                    drawLine(if (from.charging) palette.muted else palette.ink, place(from.at, from.level), place(to.at, to.level), 2.dp.toPx())
                }
            }
        }
        Heading("Name")
        var name by remember { mutableStateOf(battery.title) }
        TextBox(name, device) { name = it }
        if (name.trim() != battery.title) TextButton("Rename", Modifier.fillMaxWidth(), "check") { set { put("label", if (name.trim() == device) "" else name) } }
        Heading("Icon")
        listOf("headphones", "mouse", "keyboard", "controller", "phone", "laptop", "other").chunked(4).forEach { row ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                row.forEach { GlyphButton(batteryIcon(it), spokenIcon(it), active = (battery.icon ?: battery.kind) == it) { set { put("icon", it) } } }
            }
        }
        Heading("Warn at or below")
        Options(listOf(0, 10, 20, 30, 50), battery.warn ?: 0, { if (it == 0) "Default" else "$it%" }) { set { put("warn", it) } }
        Heading("In the list")
        Choice("Pinned", battery.pinned, Modifier.fillMaxWidth()) { set { put("pinned", !battery.pinned) } }
        Choice("Hidden", battery.hidden, Modifier.fillMaxWidth()) { set { put("hidden", !battery.hidden) } }
    }
}
