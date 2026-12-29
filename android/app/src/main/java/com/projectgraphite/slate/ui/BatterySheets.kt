package com.projectgraphite.slate.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Kind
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
    override val kind = Kind.BATTERIES

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val batteries by slate.link.topics.batteries.value.collectAsStateWithLifecycle()
        val board by slate.store.board.collectAsStateWithLifecycle()
        if (batteries.isNullOrEmpty()) Line("No battery levels reported yet", color = LocalPalette.current.muted)
        batteries.orEmpty().filterNot { it.hidden }.forEach { BatteryRow(it, board.preferences.lowBattery, Modifier.clip(ControlShape).clickable { sheets.open(BatterySheet(it.name)) }) }
    }
}

class BatterySheet(private val device: String) : Sheet("Battery") {
    override val kind = Kind.BATTERIES

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val batteries by slate.link.topics.batteries.value.collectAsStateWithLifecycle()
        val board by slate.store.board.collectAsStateWithLifecycle()
        val battery = batteries?.firstOrNull { it.name == device } ?: return Line("Device no longer reported by PC", color = palette.muted)
        val now = rememberTick(60_000)
        val history by produceState(emptyList<BatteryPoint>(), battery.level, battery.charging) {
            try {
                value = wire.decodeFromJsonElement(BatteryHistory.serializer(), slate.link.act("batteries.history") { put("name", device) }).points
            } catch (error: ActionFailed) {
                slate.notify(error.message.orEmpty(), false)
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
    }
}

class BatterySetupSheet(private val device: String) : Sheet("Battery") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val batteries by slate.link.topics.batteries.value.collectAsStateWithLifecycle()
        val battery = batteries?.firstOrNull { it.name == device } ?: return Line("Device no longer reported by PC", color = LocalPalette.current.muted)
        val set = { change: JsonObjectBuilder.() -> Unit ->
            slate.act("batteries.set") {
                put("name", device)
                change()
            }
        }
        Heading("Name")
        SavedText(battery.title, device) { name -> set { put("label", if (name.trim() == device) "" else name.trim()) } }
        Heading("Icon")
        listOf("headphones", "mouse", "keyboard", "controller", "phone", "laptop", "other").chunked(4).forEach { row ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                row.forEach { GlyphButton(batteryIcon(it), spokenIcon(it), active = (battery.icon ?: battery.kind) == it) { set { put("icon", it) } } }
            }
        }
        val levels = listOf(0, 10, 20, 30, 50)
        Titled("Warn at", if (battery.warn == null || battery.warn == 0) "Default" else "${battery.warn}%", Modifier.padding(top = 12.dp)) {
            Steps("Warn at", levels.map { "$it" to if (it == 0) "Default" else "$it%" }, levels.indexOf(battery.warn ?: 0)) { set { put("warn", it.toInt()) } }
        }
    }
}
