package com.projectgraphite.slate.widgets

import androidx.compose.runtime.remember
import com.projectgraphite.slate.board.get
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.batteryOrder
import com.projectgraphite.slate.link.Battery
import com.projectgraphite.slate.link.isLow
import com.projectgraphite.slate.link.title
import com.projectgraphite.slate.ui.BatteriesSheet
import com.projectgraphite.slate.ui.BatterySheet
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberTick
import androidx.compose.ui.draw.clip

val Battery.glyph get() = batteryIcon(icon ?: kind)

fun allBatteries(pc: List<Battery>?, tablet: Power, pinnedFirst: Boolean = false) =
    (pc.orEmpty().filterNot { it.hidden } + Battery("This device", tablet.level, "tablet", tablet.plugged, celsius = tablet.celsius))
        .sortedWith(compareBy({ pinnedFirst && !it.pinned }, { it.charging == true }, { it.level }))

@Composable
fun BatteryRow(battery: Battery, usual: Int, modifier: Modifier = Modifier) {
    val palette = LocalPalette.current
    val now = rememberTick(60_000)
    val low = battery.isLow(usual)
    Row(modifier.fillMaxWidth().alpha(if (battery.away || battery.hidden) 0.6f else 1f), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Glyph(battery.glyph, tint = if (low) palette.danger else palette.ink)
        Column(Modifier.weight(1f), Arrangement.spacedBy(6.dp)) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Line(battery.title, Modifier.weight(1f), Type.label)
                if (battery.charging == true) Glyph("bolt", size = 16.dp, description = "Charging")
                Line("${battery.level}%", style = Type.strong, color = if (low) palette.danger else palette.ink)
            }
            Bar(battery.level / 100f, Modifier.fillMaxWidth().height(4.dp), if (low) palette.danger else palette.ink)
            if (battery.away) Line(battery.seen?.let { "Away, seen ${ago(now - it * 1_000)}" } ?: "Offline, last known level", style = Type.small, color = palette.muted)
            else battery.left?.let { Line("About ${lasting(it)} left", style = Type.small, color = palette.muted) }
            battery.celsius?.let { Line("Battery $it °C", style = Type.small, color = palette.muted) }
        }
    }
}

@Composable
fun BatteriesWidget(tile: Tile, tablet: Power, usual: Int) {
    val sheets = LocalSheets.current
    val batteries by LocalSlate.current.link.topics.batteries.value.collectAsStateWithLifecycle()
    val pinnedFirst = tile[batteryOrder] == "pinned"
    val all = remember(batteries, tablet, pinnedFirst) { allBatteries(batteries, tablet, pinnedFirst) }
    Card(title = "Batteries", detail = BatteriesSheet()) {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
            all.forEach { battery ->
                BatteryRow(
                    battery, usual,
                    Modifier.clip(ControlShape).clickable(enabled = battery.kind != "tablet") { sheets.open(BatterySheet(battery.name)) }.heightIn(min = 48.dp),
                )
            }
        }
    }
}

fun lasting(seconds: Long): String {
    val minutes = seconds / 60
    return when {
        minutes < 60 -> "$minutes min"
        minutes < 2_880 -> "${minutes / 60} h"
        else -> "${minutes / 1_440} days"
    }
}
