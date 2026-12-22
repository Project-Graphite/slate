package com.projectgraphite.slate.ui

import android.os.SystemClock
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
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
import com.projectgraphite.slate.board.Traffic
import com.projectgraphite.slate.board.Reading
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.PcProcess
import com.projectgraphite.slate.link.ProcessInfo
import com.projectgraphite.slate.link.Watching
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.graphFloor
import com.projectgraphite.slate.widgets.shown
import com.projectgraphite.slate.widgets.span
import com.projectgraphite.slate.widgets.speed
import com.projectgraphite.slate.widgets.text
import kotlinx.coroutines.launch
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.put
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.roundToInt

private val spans = listOf("1", "3", "15", "60")
private val levels = listOf("idle" to "Low", "below" to "Below", "normal" to "Normal", "above" to "Above", "high" to "High")

fun moment(seconds: Long): String = DateTimeFormatter.ofPattern("d MMM yyyy, HH:mm", Locale.getDefault()).format(Instant.ofEpochSecond(seconds).atZone(ZoneId.systemDefault()))

private fun size(mb: Long) = if (mb < 1_024) "$mb MB" else "%.1f GB".format(Locale.ROOT, mb / 1_024.0)

private fun bytes(count: Long) = when {
    count < 1_000_000 -> "${count / 1_000} KB"
    count < 1_000_000_000 -> "${count / 1_000_000} MB"
    else -> "%.1f GB".format(Locale.ROOT, count / 1e9)
}

private fun amount(reading: Reading, value: Double, network: Traffic) = when (reading) {
    Reading.NETWORK, Reading.UP -> speed(value.toLong(), network = network).text
    Reading.RAM, Reading.VRAM -> "%.1f GB".format(Locale.ROOT, value)
    Reading.CPU_TEMP, Reading.GPU_TEMP -> "${value.roundToInt()} °C"
    Reading.CPU_POWER, Reading.GPU_POWER -> "${value.roundToInt()} W"
    Reading.FAN -> "${value.roundToInt()} rpm"
    else -> "${value.roundToInt()}%"
}

@Composable
private fun Fact(name: String, value: String, warn: Boolean = false) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
    Line(name, Modifier.weight(1f), color = LocalPalette.current.muted)
    Line(value, style = Type.strong, color = if (warn) LocalPalette.current.danger else LocalPalette.current.ink)
}

@Composable
private fun Entry(name: String, value: String, note: String = "", onClick: (() -> Unit)? = null) = Row(
    Modifier.fillMaxWidth().clip(ControlShape).then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier).heightIn(min = if (onClick != null) 48.dp else 32.dp).padding(horizontal = 4.dp),
    Arrangement.spacedBy(10.dp),
    Alignment.CenterVertically,
) {
    Line(name.removeSuffix(".exe"), Modifier.weight(1f))
    if (note.isNotEmpty()) Line(note, style = Type.small, color = LocalPalette.current.muted)
    Line(value, style = Type.label)
}

@Composable
private fun Top(title: String, order: (PcProcess) -> Double, value: (PcProcess) -> String) {
    val sheets = LocalSheets.current
    val processes by LocalSlate.current.link.topics.processes.value.collectAsStateWithLifecycle()
    Heading(title)
    processes.orEmpty().sortedByDescending(order).take(8).forEach { process ->
        Entry(process.name, value(process)) { sheets.open(ProcessSheet(process.name)) }
    }
}

class ReadingSheet(private val reading: Reading, private val start: String = "3") : Sheet(reading.title, wide = true) {
    @Composable
    override fun ColumnScope.Content() {
        if (reading == Reading.UPTIME) return MachineContent()
        Watching(1_000) { listOf(stats, processes) }
        var minutes by remember { mutableStateOf(start) }
        History(minutes.toInt())
        Options(spans, minutes, { if (it == "60") "1 hour" else "$it min" }) { minutes = it }
        when (reading) {
            Reading.CPU, Reading.CPU_TEMP, Reading.CPU_POWER -> Processor()
            Reading.FAN -> Sensors()
            Reading.GPU, Reading.GPU_TEMP, Reading.GPU_POWER, Reading.VRAM -> GraphicsCard()
            Reading.RAM -> Committed()
            Reading.DISK -> Drives()
            Reading.NETWORK, Reading.UP -> Network()
            Reading.UPTIME -> Unit
        }
    }

    @Composable
    private fun History(minutes: Int) {
        val palette = LocalPalette.current
        val trend by LocalSlate.current.trend.collectAsStateWithLifecycle()
        val window = minutes * 60_000L
        val network = LocalUnits.current.network
        val now = SystemClock.elapsedRealtime()
        val points = trend.filter { now - it.at <= window }.mapNotNull { sample -> sample.stats.shown(reading, network)?.let { sample.at to it } }
        if (points.isEmpty()) return Line(if (trend.isEmpty()) "Waiting for the PC" else "The PC does not give this reading", color = palette.muted)
        val values = points.map { it.second.level }
        val top = points.last().second.top ?: (values.max() * 1.15).coerceAtLeast(reading.graphFloor)
        Figure(points.last().second.text, Modifier.fillMaxWidth().height(48.dp), limit = 40.dp)
        Spacer(
            Modifier.fillMaxWidth().height(140.dp).drawBehind {
                listOf(0f, 0.5f, 1f).forEach { drawLine(palette.outline, Offset(0f, size.height * it), Offset(size.width, size.height * it), 1.dp.toPx()) }
                val line = Path()
                var before: Long? = null
                points.forEach { (at, shown) ->
                    val x = size.width * (1 - (now - at).toFloat() / window)
                    val y = size.height * (1 - (shown.level / top).toFloat().coerceIn(0f, 1f))
                    if (before.let { it == null || at - it > 8_000 }) line.moveTo(x, y) else line.lineTo(x, y)
                    before = at
                }
                drawPath(line, palette.ink, style = Stroke(2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
            },
        )
        Fact("Lowest", amount(reading, values.min(), network))
        Fact("Average", amount(reading, values.average(), network))
        Fact("Highest", amount(reading, values.max(), network))
        if (now - points.first().first < window - 10_000) {
            Line("Kept since ${span(now - points.first().first)} ago, while readings are on screen", style = Type.small, color = palette.muted)
        }
    }

    @Composable
    private fun Processor() {
        Watching(1_000) { listOf(cores) }
        val cores by LocalSlate.current.link.topics.cores.value.collectAsStateWithLifecycle()
        Sensors()
        Heading("Cores")
        cores?.cores?.withIndex()?.chunked(2)?.forEach { pair ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(20.dp)) {
                pair.forEach { (index, core) ->
                    Column(Modifier.weight(1f), Arrangement.spacedBy(4.dp)) {
                        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                            Line("Thread ${index + 1}", style = Type.small, color = LocalPalette.current.muted)
                            Line("%d%%  %.2f GHz".format(Locale.ROOT, core.load, core.mhz / 1_000.0), style = Type.small)
                        }
                        Bar(core.load / 100f, Modifier.fillMaxWidth().height(4.dp))
                    }
                }
                if (pair.size == 1) Spacer(Modifier.weight(1f))
            }
        }
        Top("Busiest programs", { it.cpu }) { "%.1f%%".format(Locale.ROOT, it.cpu) }
    }

    @Composable
    private fun Sensors() {
        Watching(2_000) { listOf(sensors.cpu) }
        val sensors by LocalSlate.current.link.topics.sensors.cpu.value.collectAsStateWithLifecycle()
        val known = sensors ?: return
        Heading("Sensors")
        known.temp?.let { Fact("Temperature", "$it °C", it >= 90) }
        known.hottest?.let { Fact("Hottest core", "$it °C", it >= 95) }
        known.watts?.let { Fact("Power", "$it W") }
        known.fans.forEach { Fact(it.name, "${it.rpm} rpm") }
        if (known.from.isNotEmpty()) Line("From ${known.from.joinToString(" and ")}", style = Type.small, color = LocalPalette.current.muted)
        known.note?.let { Line(it, style = Type.small, color = LocalPalette.current.muted) }
    }

    @Composable
    private fun GraphicsCard() {
        Watching(2_000) { listOf(graphics) }
        val sheets = LocalSheets.current
        val graphics by LocalSlate.current.link.topics.graphics.value.collectAsStateWithLifecycle()
        val processes by LocalSlate.current.link.topics.processes.value.collectAsStateWithLifecycle()
        val card = graphics ?: return
        Heading(card.name)
        if (card.clock != null) Fact("GPU clock", "${card.clock} of ${card.clockMax ?: "–"} MHz")
        if (card.memoryClock != null) Fact("Memory clock", "${card.memoryClock} of ${card.memoryClockMax ?: "–"} MHz")
        if (card.fans.isNotEmpty()) Fact("Fans", card.fans.joinToString { "$it%" })
        card.rpm?.let { Fact("Fan speed", "$it rpm") }
        if (card.watts != null && card.limit != null) {
            Fact("Power", "${card.watts} of ${card.limit} W")
            Bar(card.watts.toFloat() / card.limit, Modifier.fillMaxWidth().height(4.dp))
        } else {
            card.watts?.let { Fact("Power", "$it W") }
        }
        if (card.encoder != null) Fact("Encoder", if ((card.encoding ?: 0) > 0) "${card.encoder}%, ${if (card.encoding == 1) "1 session" else "${card.encoding} sessions"}, ${card.fps ?: 0} fps" else "${card.encoder}%")
        if (card.decoder != null) Fact("Decoder", "${card.decoder}%")
        card.vram?.let { Fact("VRAM", "%.1f of %.1f GB".format(Locale.ROOT, it.used, it.total)) }
        card.cards.drop(1).forEach { other ->
            Heading(other.name)
            if (other.asleep) Line("Asleep to save power", style = Type.small, color = LocalPalette.current.muted)
            other.load?.let { Fact("Load", "$it%") }
            other.temp?.let { Fact("Temperature", "$it °C") }
            other.mhz?.let { Fact("GPU clock", "$it MHz") }
            other.fan?.let { Fact("Fans", "$it%") }
            other.rpm?.let { Fact("Fan speed", "$it rpm") }
            other.watts?.let { Fact("Power", "$it W") }
            if (other.used != null && other.total != null) Fact("Memory", "%.1f of %.1f GB".format(Locale.ROOT, other.used, other.total))
        }
        Heading("Programs on the GPU")
        card.processes.forEach { program ->
            Entry(program.name, size(program.mb), if (program.load > 0) "${program.load}%" else "", if (processes.orEmpty().any { it.name == program.name }) ({ sheets.open(ProcessSheet(program.name)) }) else null)
        }
    }

    @Composable
    private fun Committed() {
        Watching(2_000) { listOf(memory) }
        val memory by LocalSlate.current.link.topics.memory.value.collectAsStateWithLifecycle()
        memory?.let {
            Heading("Memory")
            Fact("In use", "%.1f of %.1f GB".format(Locale.ROOT, it.used, it.total))
            Fact("Committed", "%.1f of %.1f GB".format(Locale.ROOT, it.committed, it.limit), it.committed > it.limit * 0.9)
            Fact("Most committed since start", "%.1f GB".format(Locale.ROOT, it.peak))
            Fact("Cached", "%.1f GB".format(Locale.ROOT, it.cached))
            Fact("Paged pool", "%.1f GB".format(Locale.ROOT, it.paged))
            Fact("Non-paged pool", "%.1f GB".format(Locale.ROOT, it.nonpaged))
        }
        Top("Biggest users", { it.mb.toDouble() }) { size(it.mb) }
    }

    @Composable
    private fun Drives() {
        Watching(60_000) { listOf(health, drives) }
        val slate = LocalSlate.current
        val health by slate.link.topics.health.value.collectAsStateWithLifecycle()
        val drives by slate.link.topics.drives.value.collectAsStateWithLifecycle()
        val stats by slate.link.topics.stats.value.collectAsStateWithLifecycle()
        health?.disks?.forEach { disk ->
            Heading(disk.name)
            disk.healthy?.let { Fact("Health", disk.problem ?: "Healthy", !it) }
            disk.temp?.let { Fact("Temperature", "$it °C", it >= 70) }
            disk.wear?.let { Fact("Life used", "$it%", it >= 90) }
            disk.written?.let { Fact("Written", "%.1f TB".format(Locale.ROOT, it)) }
            disk.hours?.let { Fact("Powered on", "$it hours") }
            if (disk.healthy == null) Line("This drive does not report its health", style = Type.small, color = LocalPalette.current.muted)
            disk.letters.forEach { letter ->
                drives?.firstOrNull { it.name == letter }?.let { Fact("$letter free", "${(it.total - it.used).roundToInt()} of ${it.total.roundToInt()} GB") }
                stats?.disks?.firstOrNull { it.name == letter }?.let { Fact("$letter activity", "${it.busy.roundToInt()}%, read ${speed(it.read).text}, write ${speed(it.write).text}") }
                TextButton("Open $letter on the PC", Modifier.fillMaxWidth(), "folder") { slate.act("disk.open") { put("drive", letter) } }
            }
        }
        Top("Most reading and writing", { it.io.toDouble() }) { speed(it.io).text }
    }

    @Composable
    private fun Network() {
        Watching(1_000) { listOf(adapters) }
        val sheets = LocalSheets.current
        val adapters by LocalSlate.current.link.topics.adapters.value.collectAsStateWithLifecycle()
        val processes by LocalSlate.current.link.topics.processes.value.collectAsStateWithLifecycle()
        val known = adapters ?: return
        val units = LocalUnits.current
        known.adapters.forEach { adapter ->
            Heading(adapter.name)
            Line(adapter.device, style = Type.small, color = LocalPalette.current.muted)
            Fact("Link", if (adapter.up) "${adapter.link} Mbps" else "Not connected")
            if (adapter.down != null) Fact("Now", "Down ${speed(adapter.down, network = units.network).text}, up ${speed(adapter.sent ?: 0, network = units.network).text}")
            if (adapter.todayDown != null) Fact("Today", "Down ${bytes(adapter.todayDown)}, up ${bytes(adapter.todayUp ?: 0)}")
        }
        Heading("Programs with open connections")
        known.apps.forEach { app ->
            Entry(app.name, "${app.count}", onClick = if (processes.orEmpty().any { it.name == app.name }) ({ sheets.open(ProcessSheet(app.name)) }) else null)
        }
        Line("Windows only counts data per program for an administrator", style = Type.small, color = LocalPalette.current.muted)
    }
}

class ProcessesSheet : Sheet("Processes") {
    @Composable
    override fun ColumnScope.Content() {
        Watching(2_000) { listOf(processes) }
        val sheets = LocalSheets.current
        val processes by LocalSlate.current.link.topics.processes.value.collectAsStateWithLifecycle()
        var order by remember { mutableStateOf("CPU") }
        Options(listOf("CPU", "Memory", "Disk"), order, { it }) { order = it }
        processes.orEmpty()
            .sortedByDescending { if (order == "CPU") it.cpu else if (order == "Memory") it.mb.toDouble() else it.io.toDouble() }
            .forEach { process ->
                Entry(
                    if (process.count > 1) "${process.name.removeSuffix(".exe")} (${process.count})" else process.name,
                    if (order == "CPU") "%.1f%%".format(Locale.ROOT, process.cpu) else if (order == "Memory") size(process.mb) else speed(process.io).text,
                ) { sheets.open(ProcessSheet(process.name)) }
            }
    }
}

class ProcessSheet(private val name: String) : Sheet(name.removeSuffix(".exe")) {
    @Composable
    override fun ColumnScope.Content() {
        Watching(2_000) { listOf(processes) }
        val slate = LocalSlate.current
        val scope = rememberCoroutineScope()
        val processes by slate.link.topics.processes.value.collectAsStateWithLifecycle()
        val process = processes?.firstOrNull { it.name == name }
        var info by remember { mutableStateOf<ProcessInfo?>(null) }
        var changes by remember { mutableIntStateOf(0) }
        LaunchedEffect(process?.pid, process?.born, changes) {
            val target = process ?: return@LaunchedEffect
            try {
                info = wire.decodeFromJsonElement(
                    ProcessInfo.serializer(),
                    slate.link.act("process.info") {
                        put("name", name)
                        put("pid", target.pid)
                        put("born", target.born)
                    },
                )
            } catch (error: ActionFailed) {
                slate.notify(error.message.orEmpty(), false)
            }
        }
        if (process == null) return Line(if (processes == null) "Waiting for the PC" else "Not among the busiest programs any more", color = LocalPalette.current.muted)
        val send: (String, String?, Boolean?) -> Unit = { action, level, on ->
            scope.launch {
                slate.perform(action) {
                    put("name", name)
                    put("pid", process.pid)
                    put("born", process.born)
                    if (level != null) put("level", level)
                    if (on != null) put("on", on)
                }
                changes++
            }
        }
        info?.title?.let { Line(it, style = Type.headline) }
        Fact("CPU", "%.1f%%".format(Locale.ROOT, process.cpu))
        Fact("Memory", size(process.mb))
        Fact("Reading and writing", speed(process.io).text)
        val about = info ?: return
        Fact("Processes", "${about.count}")
        Fact("Threads", "${about.threads}")
        Fact("Handles", "${about.handles}")
        Fact("Started", moment(about.started))
        about.parent?.let { Fact("Started by", it) }
        about.path?.let { Line(it, style = Type.small, color = LocalPalette.current.muted) }
        if (about.path != null) TextButton("Open file location on the PC", Modifier.fillMaxWidth(), "folder") { send("process.show", null, null) }
        if (!process.safe) return Line("Windows needs this process", color = LocalPalette.current.muted)
        Heading("Priority")
        Options(levels, levels.firstOrNull { it.first == about.priority } ?: ("" to ""), { it.second }) { send("process.priority", it.first, null) }
        Heading("Efficiency mode")
        Options(listOf(false, true), about.efficiency == true, { if (it) "On" else "Off" }) { send("process.efficiency", null, it) }
        Heading("End")
        HoldButton("Hold to restart", Modifier.fillMaxWidth(), "refresh") { send("process.restart", null, null) }
        HoldButton("Hold to end", Modifier.fillMaxWidth(), "close") { send("end", null, null) }
        HoldButton("Hold to end everything it started", Modifier.fillMaxWidth(), "close") { send("process.tree", null, null) }
    }
}

class StartupSheet : Sheet("Startup apps") {
    @Composable
    override fun ColumnScope.Content() {
        Watching(10_000) { listOf(startup) }
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val apps by slate.link.topics.startup.value.collectAsStateWithLifecycle()
        val all = apps ?: return Line("Waiting for the PC", color = palette.muted)
        all.forEach { app ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Line(app.name)
                    Line(if (app.locked) "For every user. Change it on the PC" else app.command, style = Type.small, color = palette.muted)
                }
                if (app.locked) Line(if (app.on) "On" else "Off", style = Type.label, color = palette.muted)
                else Choice(if (app.on) "On" else "Off", app.on) {
                    slate.act("startup.set") {
                        put("id", app.id)
                        put("on", !app.on)
                    }
                }
            }
        }
        Line("Store apps are not listed here", style = Type.small, color = palette.muted)
    }
}

class MachineSheet : Sheet("This PC") {
    @Composable
    override fun ColumnScope.Content() = MachineContent()
}

@Composable
private fun MachineContent() {
    Watching(60_000) { listOf(machine) }
    val sheets = LocalSheets.current
    val machine by LocalSlate.current.link.topics.machine.value.collectAsStateWithLifecycle()
    val now = rememberTick(60_000)
    val known = machine ?: return Line("Waiting for the PC", color = LocalPalette.current.muted)
    Fact("Windows", known.windows)
    Fact("Build", known.build)
    known.installed?.let { Fact("Installed", moment(it)) }
    Fact("Last start", moment(known.booted))
    Fact("Up for", span(now - known.booted * 1_000))
    Fact("Restart", known.restart?.let { "Waiting for $it" } ?: "None waiting", known.restart != null)
    TextButton("Startup apps", Modifier.fillMaxWidth(), "power") { sheets.open(StartupSheet()) }
}
