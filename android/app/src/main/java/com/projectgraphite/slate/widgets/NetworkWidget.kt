package com.projectgraphite.slate.widgets

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.NETWORK_GRAPHS
import com.projectgraphite.slate.board.NETWORK_WAKE
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.Network
import com.projectgraphite.slate.link.NetworkLink
import com.projectgraphite.slate.link.PingTarget
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.NetworkSheet
import com.projectgraphite.slate.ui.TargetSheet
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.put
import java.util.Locale

fun Network.status(): String = when (online) {
    true -> "Online"
    false -> "Offline"
    null -> if (link == null) "Not connected" else "Connected"
}

fun linkSpeed(mbps: Long): String = when {
    mbps <= 0 -> ""
    mbps < 1_000 -> "$mbps Mbps"
    else -> "%.1f Gbps".format(Locale.ROOT, mbps / 1_000.0).replace(".0 ", " ")
}

fun NetworkLink.summary(): String = listOfNotNull(name, signal?.let { "$it%" }, linkSpeed(speed).ifEmpty { null }).joinToString(" · ")

fun PingTarget.title(): String = if (web) name.substringAfter("://").trimEnd('/') else name

fun PingTarget.reading(): String = ms?.let { "$it ms" } ?: if (history.isEmpty()) "–" else if (web) code?.let { "Error $it" } ?: "Down" else "No answer"

private val wakeFirst = KeyAction.Do("network.wake")
private val routerPage = KeyAction.Link("http://192.168.1.1")

val networkKeys = listOf(
    Ready("Network", "Wake a device", "power", wakeFirst, topics = { listOf(network) }) {
        val network by link.topics.network.value.collectAsStateWithLifecycle()
        network?.wake?.firstOrNull()?.let { Face(label = "Wake ${it.name}", note = it.mac, tap = does("network.wake", "mac" to JsonPrimitive(it.mac))) }
            ?: Face(note = if (network == null) "Waiting for the PC" else "Save a device first", tap = KeyAction.Page(""))
    },
    Ready("Network", "Router page", "wifi", routerPage, topics = { listOf(network) }) {
        val network by link.topics.network.value.collectAsStateWithLifecycle()
        network?.let { known ->
            val ms = known.targets.firstOrNull { !it.web }?.ms
            Face(
                on = known.online == true,
                note = listOfNotNull(known.status(), ms?.let { "$it ms" }).joinToString(", "),
                tap = known.link?.router?.let { KeyAction.Link("http://$it") } ?: KeyAction.Page(""),
            )
        }
    },
)

@Composable
fun NetworkWidget(tile: Tile) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val sheets = LocalSheets.current
    val network by slate.link.topics.network.value.collectAsStateWithLifecycle()
    Card(
        title = "Network",
        detail = NetworkSheet(),
        corner = { network?.let { Line(it.status(), style = Type.label, color = if (it.online == false) palette.danger else palette.ink) } },
    ) {
        val known = network ?: return@Card Hint("Waiting for the PC")
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val wide = maxWidth >= 260.dp && tile.shows(NETWORK_GRAPHS)
            val tall = maxHeight >= 150.dp
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(6.dp)) {
                if (tall) Line(known.link?.summary() ?: "No home or office network", style = Type.small, color = palette.muted)
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
                    known.targets.forEach { target ->
                        Row(
                            Modifier.fillMaxWidth().clip(ControlShape).clickable { sheets.open(TargetSheet(target.name)) }.heightIn(min = 48.dp),
                            Arrangement.spacedBy(10.dp),
                            Alignment.CenterVertically,
                        ) {
                            Column(Modifier.weight(1f)) {
                                Line(target.title(), style = Type.label)
                                if ((target.loss ?: 0) > 0) Line("${target.loss}% lost", style = Type.small, color = palette.danger)
                            }
                            if (wide) PingGraph(target.history, Modifier.width(this@BoxWithConstraints.maxWidth * 0.3f).height(28.dp))
                            Line(target.reading(), style = Type.strong, color = if (target.ms == null && target.history.isNotEmpty()) palette.danger else palette.ink)
                        }
                    }
                    if (known.targets.isEmpty()) Line("Tap to add a host to watch", Modifier.padding(vertical = 12.dp), Type.small, palette.muted)
                }
                if (tall && tile.shows(NETWORK_WAKE) && known.wake.isNotEmpty()) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                    known.wake.take(if (this@BoxWithConstraints.maxWidth >= 320.dp) 3 else 1).forEach { device ->
                        TextButton("Wake ${device.name}", Modifier.weight(1f), "power") { slate.act("network.wake") { put("mac", device.mac) } }
                    }
                }
            }
        }
    }
}

@Composable
fun PingGraph(history: List<Int?>, modifier: Modifier = Modifier) {
    val palette = LocalPalette.current
    Spacer(
        modifier.drawBehind {
            val top = maxOf(history.maxOfOrNull { it ?: 0 } ?: 0, 20) * 1.15f
            val step = size.width / 59
            val from = size.width - step * (history.size - 1)
            val line = Path()
            var broken = true
            history.forEachIndexed { index, ms ->
                val x = from + step * index
                if (ms == null) {
                    drawLine(palette.danger, Offset(x, size.height), Offset(x, size.height * 0.6f), 2.dp.toPx())
                    broken = true
                } else {
                    val y = size.height * (1 - ms / top)
                    if (broken) line.moveTo(x, y) else line.lineTo(x, y)
                    broken = false
                }
            }
            drawLine(palette.outline, Offset(0f, size.height), Offset(size.width, size.height), 1.dp.toPx())
            drawPath(line, palette.accent, style = Stroke(1.5.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
        },
    )
}
