package com.projectgraphite.slate.widgets

import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.SideEffect
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.expecting
import androidx.compose.runtime.remember
import com.projectgraphite.slate.board.Traffic
import com.projectgraphite.slate.ui.LocalUnits
import com.projectgraphite.slate.ui.GraphicsFigures
import com.projectgraphite.slate.board.STAT_MORE
import com.projectgraphite.slate.board.STAT_LOOK
import com.projectgraphite.slate.board.STAT_LIMIT
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.Canvas
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.graphSpan
import com.projectgraphite.slate.ui.ReadingSheet
import com.projectgraphite.slate.ui.ProcessesSheet
import com.projectgraphite.slate.ui.ProcessSheet
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.TextButton
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.draw.alpha
import android.os.SystemClock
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
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.HISTORY_MILLIS
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.BAR
import com.projectgraphite.slate.board.FILL
import com.projectgraphite.slate.board.Reading
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.Disk
import com.projectgraphite.slate.link.PcProcess
import com.projectgraphite.slate.link.Stats
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Figure
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.HoldButton
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Type
import kotlinx.serialization.json.put
import java.util.Locale
import kotlin.math.roundToInt

data class Shown(val value: String, val unit: String, val level: Double, val top: Double?, val detail: String = "", val second: Double? = null, val corner: String = "")

fun Stats.shown(reading: Reading, network: Traffic = Traffic.BYTES): Shown? = when (reading) {
    Reading.CPU -> cpu?.let { Shown("${it.roundToInt()}", "%", it, 100.0, clock(cpuMhz), corner = heat(cpuTemp)) }
    Reading.CPU_TEMP -> cpuTemp?.let { Shown("$it", "°C", it.toDouble(), 100.0) }
    Reading.CPU_POWER -> cpuWatts?.let { Shown("$it", "W", it.toDouble(), null) }
    Reading.FAN -> fan?.let { Shown("$it", "rpm", it.toDouble(), null, "Fastest fan") }
    Reading.GPU -> gpu?.load?.let { Shown("$it", "%", it.toDouble(), 100.0, clock(gpu.mhz), corner = heat(gpu.temp)) }
    Reading.GPU_TEMP -> gpu?.temp?.let { Shown("$it", "°C", it.toDouble(), 100.0, gpu.name) }
    Reading.GPU_POWER -> gpu?.watts?.let { Shown("$it", "W", it.toDouble(), null, gpu.name) }
    Reading.VRAM -> share(gpu?.used, gpu?.total)
    Reading.RAM -> share(used, total)
    Reading.DISK -> disks.takeIf { it.isNotEmpty() }?.let { all ->
        val busy = all.maxOf(Disk::busy)
        Shown("${busy.roundToInt()}", "%", busy, 100.0, traffic(all.sumOf(Disk::read), all.sumOf(Disk::write)))
    }
    Reading.NETWORK -> down?.let { speed(it, network = network).copy(detail = "Up ${speed(up ?: 0, network = network).text}", second = up?.toDouble()) }
    Reading.UP -> up?.let { speed(it, network = network) }
    Reading.UPTIME -> Shown(if (uptime < 1_440) "${uptime / 60}:${"%02d".format(Locale.ROOT, uptime % 60)}" else "${uptime / 1_440}", if (uptime < 1_440) "h" else "days", uptime.toDouble(), null)
}

val Reading.graphFloor get() = when (this) {
    Reading.CPU_POWER, Reading.GPU_POWER -> 100.0
    Reading.FAN -> 1_000.0
    else -> 1e6
}

private fun clock(mhz: Int?) = mhz?.let { "%.2f GHz".format(Locale.ROOT, it / 1_000.0) }.orEmpty()

private fun heat(degrees: Int?) = degrees?.let { "$it°C" }.orEmpty()

private fun share(used: Double?, total: Double?) = if (used == null || total == null) null else Shown("%.1f".format(Locale.ROOT, used), "GB", used, total, "${total.roundToInt()} GB total")

fun speed(bytes: Long, scale: Long = bytes, network: Traffic = Traffic.BYTES): Shown {
    val bits = network == Traffic.BITS
    val each = if (bits) 8 else 1
    val large = scale * each >= 1_000_000
    val value = bytes * each / if (large) 1e6 else 1e3
    val unit = if (bits) if (large) "Mbps" else "kbps" else if (large) "MB/s" else "KB/s"
    return Shown(if (value < 10 && large) "%.1f".format(Locale.ROOT, value) else "${value.roundToInt()}", unit, bytes.toDouble(), null)
}

val Shown.text get() = "$value $unit"

private fun traffic(read: Long, write: Long) = if (read + write == 0L) "Idle" else "Read ${speed(read, maxOf(read, write)).value}, write ${speed(write, maxOf(read, write)).text}"

@Composable
fun StatWidget(tile: Tile) {
    val palette = LocalPalette.current
    val stats by LocalSlate.current.link.topics.stats.value.collectAsStateWithLifecycle()
    val readings = listOf(tile.reading) + STAT_MORE.mapNotNull { option -> Reading.entries.firstOrNull { it.name == tile[option] } }
    val network = LocalUnits.current.network
    val shown = stats?.shown(tile.reading, network)
    val limit = tile[STAT_LIMIT].toInt()
    val tint = { reading: Shown? -> if (reading != null && reading.over(limit)) palette.danger else palette.accent }
    if (tile[STAT_LOOK] == "graphics") return Card(title = "Graphics", detail = ReadingSheet(Reading.GPU, tile[graphSpan])) {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(6.dp)) { GraphicsFigures() }
    }
    Card(title = if (readings.size > 1) "Readings" else tile.reading.title, detail = ReadingSheet(tile.reading, tile[graphSpan]), corner = { if (readings.size == 1 && !shown?.corner.isNullOrEmpty()) Line(shown.corner, style = Type.label) }) {
        if (readings.size > 1) Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
            readings.forEach { reading ->
                val each = stats?.shown(reading, network)
                Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                        Line(reading.title, Modifier.weight(1f).alignByBaseline(), Type.small, palette.muted)
                        Line(each?.text ?: "–", Modifier.alignByBaseline(), Type.label, if (each?.over(limit) == true) palette.danger else palette.ink)
                    }
                    if (tile.shows(BAR) && each?.top != null) Bar(each.share, Modifier.fillMaxWidth().height(3.dp), tint(each))
                }
            }
        }
        else BoxWithConstraints {
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
                val ink = if (shown?.over(limit) == true) palette.danger else palette.ink
                if (tile[STAT_LOOK] == "ring") Box(Modifier.weight(1f).fillMaxWidth(), Alignment.Center) {
                    Box(Modifier.fillMaxHeight().aspectRatio(1f, matchHeightConstraintsFirst = true), Alignment.Center) {
                        val color = tint(shown)
                        Canvas(Modifier.fillMaxSize().padding(4.dp)) {
                            val stroke = Stroke(size.minDimension * 0.09f, cap = StrokeCap.Round)
                            drawArc(palette.outline, 135f, 270f, false, style = stroke)
                            if (shown?.top != null) drawArc(color, 135f, 270f * shown.share, false, style = stroke)
                        }
                        Figure(shown?.value ?: "–", Modifier.fillMaxWidth(0.66f).fillMaxHeight(0.4f), shown?.unit.orEmpty(), 48.dp, ink)
                    }
                }
                else Figure(shown?.value ?: "–", Modifier.weight(1f).fillMaxWidth(), shown?.unit.orEmpty(), 72.dp, ink)
                if (tile[STAT_LOOK] == "line") Sparkline(tile.reading, tint(shown), Modifier.weight(1f).fillMaxWidth())
                if (this@BoxWithConstraints.maxHeight > with(LocalDensity.current) { Type.small.lineHeight.toDp() * 3 }) Line(shown?.detail.orEmpty(), style = Type.small, color = palette.muted)
                if (tile.shows(BAR) && tile[STAT_LOOK] == "number") Bar(shown?.share ?: 0f, Modifier.fillMaxWidth().height(4.dp).alpha(if (shown?.top == null) 0f else 1f), tint(shown))
            }
        }
    }
}

val Shown.share get() = top?.let { (level / it).toFloat().coerceIn(0f, 1f) } ?: 0f

private fun Shown.over(limit: Int) = limit > 0 && top != null && share * 100 >= limit

@Composable
fun Sparkline(reading: Reading, color: Color, modifier: Modifier) {
    val history by LocalSlate.current.history.collectAsStateWithLifecycle()
    val network = LocalUnits.current.network
    Canvas(modifier) {
        val points = history.mapNotNull { sample -> sample.stats.shown(reading, network)?.let { sample.at to it } }
        val top = points.lastOrNull()?.second?.top ?: points.maxOfOrNull { it.second.level }?.coerceAtLeast(1.0) ?: return@Canvas
        val now = SystemClock.elapsedRealtime()
        val line = Path()
        points.forEachIndexed { index, (at, shown) ->
            val x = size.width * (1 - (now - at).toFloat() / HISTORY_MILLIS)
            val y = size.height * (1 - (shown.level / top).toFloat().coerceIn(0f, 1f))
            if (index == 0 || at - points[index - 1].first > 8_000) line.moveTo(x, y) else line.lineTo(x, y)
        }
        drawPath(line, color, style = Stroke(2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
    }
}

@Composable
fun GraphWidget(tile: Tile) {
    val palette = LocalPalette.current
    val history by LocalSlate.current.history.collectAsStateWithLifecycle()
    val network = LocalUnits.current.network
    val points = remember(history, tile.reading, network) { history.mapNotNull { sample -> sample.stats.shown(tile.reading, network)?.let { sample.at to it } } }
    val latest = points.lastOrNull()?.second
    val top = latest?.top ?: (points.maxOfOrNull { (_, shown) -> maxOf(shown.level, shown.second ?: 0.0) }?.times(1.15)?.coerceAtLeast(tile.reading.graphFloor) ?: 1.0)
    Card(detail = ReadingSheet(tile.reading, tile[graphSpan])) {
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(10.dp)) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                Line(tile.reading.title, Modifier.alignByBaseline(), Type.label)
                Line(latest?.detail.orEmpty(), Modifier.weight(1f).alignByBaseline(), Type.small, palette.muted)
                if (latest != null) Line(latest.text, Modifier.alignByBaseline(), Type.headline)
            }
            Spacer(
                Modifier.weight(1f).fillMaxWidth().drawBehind {
                    listOf(0f, 0.5f, 1f).forEach { drawLine(palette.outline, Offset(0f, size.height * it), Offset(size.width, size.height * it), 1.dp.toPx()) }
                    val now = SystemClock.elapsedRealtime()
                    listOf<Pair<Color, (Shown) -> Double?>>(palette.faint to { it.second }, palette.accent to { it.level }).forEach { (color, level) ->
                        val line = Path()
                        var before: Long? = null
                        points.forEach { (at, shown) ->
                            val height = level(shown) ?: return@forEach
                            val x = size.width * (1 - (now - at).toFloat() / HISTORY_MILLIS)
                            val y = size.height * (1 - (height / top).toFloat().coerceIn(0f, 1f))
                            if (before.let { it == null || at - it > 8_000 }) line.moveTo(x, y) else line.lineTo(x, y)
                            before = at
                        }
                        val from = points.firstOrNull { level(it.second) != null }?.first
                        if (tile.shows(FILL) && from != null) drawPath(
                            Path().apply {
                                addPath(line)
                                lineTo(size.width, size.height)
                                lineTo(size.width * (1 - (now - from).toFloat() / HISTORY_MILLIS), size.height)
                                close()
                            },
                            color.copy(alpha = 0.14f),
                        )
                        drawPath(line, color, style = Stroke(2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
                    }
                },
            )
            BoxWithConstraints {
                Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                    Line("3 min ago", style = Type.small, color = palette.muted)
                    if (latest != null && this@BoxWithConstraints.maxWidth > 170.dp * LocalDensity.current.fontScale) Line("Top ${if (tile.reading == Reading.NETWORK || tile.reading == Reading.UP) speed(top.toLong(), network = network).text else "${top.roundToInt()} ${latest.unit}"}", style = Type.small, color = palette.muted)
                    Line("Now", style = Type.small, color = palette.muted)
                }
            }
        }
    }
}

@Composable
fun ProcessesWidget() {
    val slate = LocalSlate.current
    val processes by slate.link.topics.processes.value.collectAsStateWithLifecycle()
    var byMemory by rememberSaveable { mutableStateOf(false) }
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    var touched by remember { mutableStateOf(false) }
    val order = remember { mutableListOf<String>() }
    val scroll = rememberLazyListState()
    val sort = rememberPress {
        chosen = null
        byMemory = !byMemory
    }
    Card(
        title = "Processes",
        detail = ProcessesSheet(),
        corner = {
            Box(Modifier.heightIn(min = 48.dp).clip(ControlShape).clickable(onClick = sort).padding(horizontal = 12.dp), Alignment.Center) {
                Line(if (byMemory) "By memory" else "By CPU", style = Type.label)
            }
        },
    ) {
        val list = processes ?: return@Card Hint("Waiting for the PC")
        val still = touched || chosen != null
        val rows = remember(list, byMemory, still) {
            if (still) list.sortedBy { order.indexOf(it.name).takeIf { at -> at >= 0 } ?: order.size }
            else list.sortedByDescending { if (byMemory) it.mb.toDouble() else it.cpu }.also { sorted ->
                order.clear()
                sorted.mapTo(order) { it.name }
            }
        }
        SideEffect { if (!still && !scroll.canScrollBackward) scroll.requestScrollToItem(0) }
        LazyColumn(
            Modifier.fillMaxSize().pointerInput(Unit) {
                awaitPointerEventScope {
                    while (true) touched = awaitPointerEvent(PointerEventPass.Initial).changes.any { it.pressed }
                }
            },
            scroll,
        ) {
            items(rows, { it.name }) { process ->
                val (there, expect) = expecting(true, process.name)
                if (there) ProcessRow(process, chosen == process.name, { chosen = if (chosen == process.name) null else process.name }) {
                    chosen = null
                    expect(false) {
                        slate.perform("process.end") {
                            put("pid", process.pid)
                            put("born", process.born)
                            put("name", process.name)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ProcessRow(process: PcProcess, open: Boolean, onOpen: () -> Unit, onEnd: () -> Unit) = Column(
    Modifier.fillMaxWidth().clip(ControlShape).clickable(onClick = onOpen).padding(horizontal = 4.dp),
) {
    val palette = LocalPalette.current
    val name = process.name.removeSuffix(".exe")
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Line(if (process.count > 1) "$name (${process.count})" else name, Modifier.weight(1f))
        Line("%.1f%%".format(Locale.ROOT, process.cpu), style = Type.label)
        Line(if (process.mb < 1_024) "${process.mb} MB" else "%.1f GB".format(Locale.ROOT, process.mb / 1_024.0), Modifier.widthIn(min = 66.dp).wrapContentWidth(Alignment.End), Type.small, palette.muted)
    }
    if (open) {
        val sheets = LocalSheets.current
        TextButton("Details", Modifier.fillMaxWidth().padding(bottom = 8.dp), "more") { sheets.open(ProcessSheet(process.name)) }
        if (process.safe) HoldButton("Hold to end $name", Modifier.fillMaxWidth().padding(bottom = 8.dp), "close", onHeld = onEnd)
        else Line("Required by Windows", Modifier.padding(bottom = 10.dp), Type.small, palette.muted)
    }
}

@Composable
fun DrivesWidget() {
    val topics = LocalSlate.current.link.topics
    val drives by topics.drives.value.collectAsStateWithLifecycle()
    val stats by topics.stats.value.collectAsStateWithLifecycle()
    Card(title = "Disks", detail = ReadingSheet(Reading.DISK)) {
        val known = drives ?: return@Card Hint("Waiting for the PC")
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val columns = if (maxWidth > 320.dp) 2 else 1
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
                known.chunked(columns).forEach { row ->
                    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(20.dp)) {
                        row.forEach { drive ->
                            Meter(drive.name, "${(drive.total - drive.used).roundToInt()} GB free", (drive.used / drive.total).toFloat(), drive.used / drive.total > 0.9, stats?.disks?.firstOrNull { it.name == drive.name }?.let { traffic(it.read, it.write) }.orEmpty(), Modifier.weight(1f))
                        }
                        if (row.size < columns) Spacer(Modifier.weight(1f))
                    }
                }
            }
        }
    }
}

@Composable
private fun Meter(name: String, detail: String, fraction: Float, warn: Boolean, note: String, modifier: Modifier) = Column(modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
    val palette = LocalPalette.current
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
        Line(name, Modifier.weight(1f).alignByBaseline(), Type.label)
        Line(detail, Modifier.alignByBaseline(), Type.small, if (warn) palette.danger else palette.muted)
    }
    Bar(fraction, Modifier.fillMaxWidth().height(4.dp), if (warn) palette.danger else palette.accent)
    if (note.isNotEmpty()) Line(note, style = Type.small, color = palette.muted)
}

fun batteryIcon(kind: String) = when (kind) {
    "controller" -> "game"
    "headphones", "mouse", "keyboard", "phone", "laptop", "tablet" -> kind
    else -> "battery"
}

fun span(millis: Long): String {
    val minutes = millis / 60_000
    return when {
        minutes < 60 -> "$minutes min"
        minutes < 1_440 -> "${minutes / 60} h ${minutes % 60} min"
        else -> "${minutes / 1_440} d ${minutes % 1_440 / 60} h"
    }
}

fun ago(millis: Long): String {
    val minutes = millis / 60_000
    return when {
        minutes < 1 -> "just now"
        minutes < 60 -> "$minutes min ago"
        minutes < 1_440 -> "${minutes / 60} h ago"
        else -> "${minutes / 1_440} d ago"
    }
}
