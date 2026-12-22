package com.projectgraphite.slate.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.currentStateAsState
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.Chosen
import com.projectgraphite.slate.board.HOME_VIEW
import com.projectgraphite.slate.board.HOUSE_ENTITIES
import com.projectgraphite.slate.board.chosenEntities
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.with
import com.projectgraphite.slate.board.written
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.HaDashboards
import com.projectgraphite.slate.link.HaEntity
import com.projectgraphite.slate.link.HaHistory
import com.projectgraphite.slate.link.HaListed
import com.projectgraphite.slate.link.HomeStates
import com.projectgraphite.slate.link.Mqtt
import com.projectgraphite.slate.link.MqttAction
import com.projectgraphite.slate.link.MqttValue
import com.projectgraphite.slate.link.domain
import com.projectgraphite.slate.link.plain
import com.projectgraphite.slate.link.risky
import com.projectgraphite.slate.link.says
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.Camera
import com.projectgraphite.slate.widgets.PrinterSummary
import com.projectgraphite.slate.widgets.ago
import kotlinx.coroutines.delay
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.add
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlin.math.roundToInt

val LocalShown = compositionLocalOf { true }

@Composable
fun onScreen(): Boolean {
    val state by LocalLifecycleOwner.current.lifecycle.currentStateAsState()
    return LocalShown.current && state.isAtLeast(Lifecycle.State.RESUMED)
}

@Composable
fun rememberHome(ids: List<String>): HomeStates? {
    val link = LocalSlate.current.link
    val home by link.topics.house.home.value.collectAsStateWithLifecycle()
    val missing = ids.filter { it !in home?.entities.orEmpty() }
    val shown = onScreen()
    LaunchedEffect(missing, shown) {
        while (shown && missing.isNotEmpty()) {
            link.send("ha.show") { putJsonArray("ids") { missing.forEach { add(it) } } }
            delay(3_000)
        }
    }
    return home
}

fun Slate.home(entity: String, verb: String, build: JsonObjectBuilder.() -> Unit = {}) = act("ha.do") {
    put("entity", entity)
    put("do", verb)
    build()
}

class HaPickSheet(private val tile: String) : Sheet("Home Assistant entities", wide = true) {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val found = board.pages.firstNotNullOfOrNull { page -> page.tiles.firstOrNull { it.id == tile } } ?: return
        val chosen = chosenEntities(found[HOUSE_ENTITIES])
        val save = { entities: List<Chosen> -> slate.store.changeTile(tile) { it.with(HOUSE_ENTITIES, written(entities)) } }
        var query by remember { mutableStateOf("") }
        val all by produceState<List<HaListed>?>(null) { value = slate.ask("ha.entities") }
        val names = all.orEmpty().associate { it.id to it.name }
        if (chosen.isNotEmpty()) Heading("On this widget")
        chosen.forEachIndexed { index, entity ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
                TextBox(entity.name, names[entity.id] ?: entity.id, Modifier.weight(1f)) { typed ->
                    save(chosen.map { if (it.id == entity.id) it.copy(name = typed) else it })
                }
                GlyphButton("arrowUp", "Move ${entity.id} earlier", enabled = index > 0) { save(chosen.toMutableList().apply { add(index - 1, removeAt(index)) }) }
                GlyphButton("arrowDown", "Move ${entity.id} later", enabled = index < chosen.lastIndex) { save(chosen.toMutableList().apply { add(index + 1, removeAt(index)) }) }
                GlyphButton("close", "Remove ${entity.id}") { save(chosen.filter { it.id != entity.id }) }
            }
            TextButton("Controls", icon = "sliders") { sheets.open(HaSheet(entity.id, entity.name.ifEmpty { names[entity.id] ?: entity.id })) }
        }
        Heading("Add")
        TextBox(query, "Search by name or room") { query = it }
        val listed = all ?: return Hint("Asking Home Assistant", Modifier.height(80.dp))
        val wanted = query.trim()
        val matching = listed.filter { entry -> chosen.none { it.id == entry.id } && listOf(entry.name, entry.id, entry.area.orEmpty()).any { it.contains(wanted, ignoreCase = true) } }
        matching.take(80).groupBy { it.area ?: "No room" }.toSortedMap().forEach { (area, entries) ->
            Heading(area)
            entries.forEach { entry -> Choice(entry.name, false, Modifier.fillMaxWidth(), entry.id) { save(chosen + Chosen(entry.id)) } }
        }
        if (matching.size > 80) Text("${matching.size - 80} more. Search to narrow the list.", color = LocalPalette.current.muted, style = Type.small)
    }
}

class HaSheet(private val id: String, name: String) : Sheet(name) {
    override val topics = listOf("home")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val home = rememberHome(listOf(id))
        val entity = home?.entities?.get(id)
        if (entity == null) return Hint(home?.why?.ifEmpty { null } ?: "Asking Home Assistant", Modifier.height(80.dp))
        Line(entity.says(id).ifEmpty { "Ready" }, style = Type.headline)
        if (entity.gone) return
        when (domain(id)) {
            "light" -> Light(slate, entity)
            "switch", "input_boolean", "automation", "siren", "group", "remote" -> Power(slate, entity)
            "fan" -> Fan(slate, entity)
            "humidifier" -> {
                Power(slate, entity)
                entity.wanted?.let { Level("Humidity", it.roundToInt(), "${it.roundToInt()}%") { percent -> slate.level(id, "humidity", percent) } }
            }
            "cover", "valve" -> Cover(slate, entity)
            "climate", "water_heater" -> Climate(slate, entity)
            "lock" -> {
                if (entity.state != "locked") TextButton("Lock", Modifier.fillMaxWidth(), "lock", strong = true) { slate.home(id, "lock") }
                HoldButton("Hold to unlock", Modifier.fillMaxWidth(), "unlock") { slate.home(id, "unlock") { put("held", true) } }
                if (entity.features and 1L != 0L) HoldButton("Hold to open the latch", Modifier.fillMaxWidth(), "unlock") { slate.home(id, "unlatch") { put("held", true) } }
            }
            "scene", "script" -> TextButton("Run", Modifier.fillMaxWidth(), "play", strong = true) { slate.home(id, "run") }
            "button", "input_button" -> TextButton("Press", Modifier.fillMaxWidth(), "bolt", strong = true) { slate.home(id, "press") }
            "media_player" -> Player(slate, entity)
            "vacuum" -> {
                Actions(listOf("Start" to "start", "Pause" to "pause", "Stop" to "stop")) { slate.home(id, it) }
                Actions(listOf("Go home" to "dock", "Find it" to "locate")) { slate.home(id, it) }
                entity.battery?.let { Line("Battery ${it.roundToInt()}%", color = LocalPalette.current.muted) }
            }
            "number", "input_number" -> Number(slate, entity)
            "select", "input_select" -> Options(entity.options, entity.state, { it }) { slate.home(id, "option") { put("value", it) } }
            "text", "input_text" -> Written("New text", entity.state) { slate.home(id, "text") { put("value", it) } }
            "alarm_control_panel" -> Alarm(slate, entity)
            "sensor" -> History(slate)
        }
    }

    @Composable
    private fun Power(slate: Slate, entity: HaEntity) {
        TextButton(if (entity.state == "on") "Turn off" else "Turn on", Modifier.fillMaxWidth(), "power", strong = true) {
            slate.act("ha.toggle") { put("entity", id) }
        }
    }

    @Composable
    private fun Light(slate: Slate, entity: HaEntity) {
        Power(slate, entity)
        if (entity.dims) (entity.brightness?.roundToInt() ?: 0).let { now -> Level("Brightness", now, "$now%") { slate.level(id, "brightness", it) } }
        val warmest = entity.minKelvin ?: 2000.0
        val coolest = entity.maxKelvin ?: 6500.0
        if (entity.whites) Level("White, warm to cool", (((entity.kelvin ?: warmest) - warmest) / (coolest - warmest) * 100).roundToInt().coerceIn(0, 100), entity.kelvin?.let { "${it.roundToInt()} K" }.orEmpty()) {
            slate.level(id, "kelvin", (warmest + (coolest - warmest) * it / 100).roundToInt())
        }
        if (entity.colours) {
            Level("Colour", ((entity.hue ?: 0.0) / 3.6).roundToInt(), "") { slate.level(id, "hue", (it * 3.6).roundToInt()) }
            Options(listOf("Red" to 0, "Orange" to 30, "Yellow" to 55, "Green" to 120, "Cyan" to 185, "Blue" to 230, "Purple" to 275, "Pink" to 320), "" to -1, { it.first }) { slate.level(id, "hue", it.second) }
        }
    }

    @Composable
    private fun Fan(slate: Slate, entity: HaEntity) {
        Power(slate, entity)
        entity.speed?.let { Level("Speed", it.roundToInt(), "${it.roundToInt()}%") { percent -> slate.level(id, "speed", percent) } }
        if (entity.features and 2L != 0L) Choice("Swing from side to side", entity.oscillating, Modifier.fillMaxWidth()) { slate.home(id, "oscillate") }
        entity.direction?.let { direction -> Options(listOf("forward", "reverse"), direction, { it.replaceFirstChar(Char::uppercase) }) { slate.home(id, "direction") { put("value", it) } } }
        Presets("Preset", entity.presets, entity.preset) { slate.home(id, "preset") { put("value", it) } }
    }

    @Composable
    private fun Cover(slate: Slate, entity: HaEntity) {
        val risky = entity.risky(id)
        if (risky) HoldButton("Hold to open", Modifier.fillMaxWidth(), "arrowUp") { slate.home(id, "open") { put("held", true) } }
        else TextButton("Open", Modifier.fillMaxWidth(), "arrowUp") { slate.home(id, "open") }
        TextButton("Stop", Modifier.fillMaxWidth(), "pause") { slate.home(id, "stop") }
        TextButton("Close", Modifier.fillMaxWidth(), "arrowDown") { slate.home(id, "close") }
        if (!risky) entity.position?.let { Level("Position", it.roundToInt(), "${it.roundToInt()}% open") { percent -> slate.level(id, "position", percent) } }
        entity.tilt?.let { Level("Tilt", it.roundToInt(), "${it.roundToInt()}%") { percent -> slate.level(id, "tilt", percent) } }
    }

    @Composable
    private fun Climate(slate: Slate, entity: HaEntity) {
        entity.current?.let { Line("Now ${plain(it)}°" + entity.humidity?.let { wet -> ", ${wet.roundToInt()}% humidity" }.orEmpty(), color = LocalPalette.current.muted) }
        val step = entity.step ?: 0.5
        val within = { wanted: Double -> wanted.coerceIn(entity.min ?: wanted, entity.max ?: wanted) }
        entity.target?.let { target ->
            Stepper("Target", target, { slate.home(id, "temperature") { put("value", within(target - step)) } }) { slate.home(id, "temperature") { put("value", within(target + step)) } }
        }
        val low = entity.low
        val high = entity.high
        if (low != null && high != null) {
            val range = { from: Double, to: Double -> slate.home(id, "range") { put("low", within(from)); put("high", within(to)) } }
            Stepper("Heat below", low, { range(low - step, high) }) { range(low + step, high) }
            Stepper("Cool above", high, { range(low, high - step) }) { range(low, high + step) }
        }
        Presets("Mode", entity.modes, entity.state) { slate.home(id, "mode") { put("value", it) } }
        Presets("Preset", entity.presets, entity.preset) { slate.home(id, "preset") { put("value", it) } }
        Presets("Fan", entity.fans, entity.fan) { slate.home(id, "fan") { put("value", it) } }
    }

    @Composable
    private fun Player(slate: Slate, entity: HaEntity) {
        entity.title?.let { Line(listOfNotNull(it, entity.artist).joinToString(", "), color = LocalPalette.current.muted) }
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceEvenly) {
            GlyphButton("previous", "Previous") { slate.home(id, "previous") }
            GlyphButton(if (entity.state == "playing") "pause" else "play", if (entity.state == "playing") "Pause" else "Play") { slate.home(id, "play_pause") }
            GlyphButton("next", "Next") { slate.home(id, "next") }
            GlyphButton(if (entity.muted) "volumeMute" else "volumeUp", if (entity.muted) "Unmute" else "Mute", active = entity.muted) { slate.home(id, "mute") }
        }
        entity.volume?.let { Level("Volume", it.roundToInt(), "${it.roundToInt()}%") { percent -> slate.level(id, "volume", percent) } }
        Presets("Source", entity.sources, entity.source) { slate.home(id, "source") { put("value", it) } }
        TextButton(if (entity.state == "off") "Turn on" else "Turn off", Modifier.fillMaxWidth(), "power") { slate.home(id, if (entity.state == "off") "on" else "off") }
    }

    @Composable
    private fun Number(slate: Slate, entity: HaEntity) {
        val now = entity.state.toDoubleOrNull() ?: return
        val step = entity.step ?: 1.0
        Stepper("Value", now, { slate.home(id, "number") { put("value", (now - step).coerceAtLeast(entity.min ?: (now - step))) } }) {
            slate.home(id, "number") { put("value", (now + step).coerceAtMost(entity.max ?: (now + step))) }
        }
        Written("Exact value", plain(now), KeyboardType.Decimal) { typed -> typed.toDoubleOrNull()?.let { wanted -> slate.home(id, "number") { put("value", wanted) } } }
    }

    @Composable
    private fun Alarm(slate: Slate, entity: HaEntity) {
        var code by remember { mutableStateOf("") }
        if (entity.code) TextBox(code, "Alarm code", keyboard = KeyboardType.NumberPassword) { code = it }
        Actions(listOf("Arm home" to "arm_home", "Arm away" to "arm_away", "Arm night" to "arm_night")) { slate.home(id, it) { put("code", code) } }
        HoldButton("Hold to disarm", Modifier.fillMaxWidth(), "unlock") {
            slate.home(id, "disarm") {
                put("code", code)
                put("held", true)
            }
        }
    }

    @Composable
    private fun History(slate: Slate) {
        val points by produceState(emptyList<Double>()) {
            value = try {
                wire.decodeFromJsonElement<HaHistory>(slate.link.act("ha.history") { put("entity", id) }).points
            } catch (error: ActionFailed) {
                slate.notify(error.message.orEmpty(), false)
                emptyList()
            }
        }
        if (points.size < 2) return
        val low = points.min()
        val high = points.max()
        Heading("Last day, ${plain(low)} to ${plain(high)}")
        val ink = LocalPalette.current.accent
        Canvas(Modifier.fillMaxWidth().height(96.dp)) {
            val path = Path()
            points.forEachIndexed { index, value ->
                val at = Offset(size.width * index / (points.size - 1), size.height * (1 - if (high > low) ((value - low) / (high - low)).toFloat() else 0.5f))
                if (index == 0) path.moveTo(at.x, at.y) else path.lineTo(at.x, at.y)
            }
            drawPath(path, ink, style = Stroke(2.dp.toPx()))
        }
    }
}

private fun Slate.level(entity: String, channel: String, value: Int) = act("ha.volume") {
    put("id", entity)
    put("channel", channel)
    put("value", value)
}

@Composable
private fun Level(title: String, value: Int, reading: String, send: (Int) -> Unit) {
    Heading(if (reading.isEmpty()) title else "$title, $reading")
    Slide(value, false, title, onRelease = send) {}
}

@Composable
private fun Stepper(title: String, value: Double, less: () -> Unit, more: () -> Unit) {
    Heading(title)
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        TextButton("Lower", Modifier.weight(1f), "arrowDown", onClick = less)
        Line(plain(value), style = Type.headline)
        TextButton("Higher", Modifier.weight(1f), "arrowUp", onClick = more)
    }
}

@Composable
private fun Presets(title: String, all: List<String>, selected: String?, choose: (String) -> Unit) {
    if (all.isEmpty()) return
    Heading(title)
    Options(all, selected.orEmpty(), { it.replace('_', ' ').replaceFirstChar(Char::uppercase) }, onChoose = choose)
}

@Composable
private fun Actions(all: List<Pair<String, String>>, send: (String) -> Unit) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
    all.forEach { (label, verb) -> TextButton(label, Modifier.weight(1f)) { send(verb) } }
}

@Composable
private fun Written(hint: String, value: String, keyboard: KeyboardType = KeyboardType.Text, send: (String) -> Unit) {
    var typed by remember { mutableStateOf(value) }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextBox(typed, hint, keyboard = keyboard) { typed = it }
        TextButton("Set", Modifier.fillMaxWidth(), "check") { send(typed) }
    }
}

class DashboardSheet(private val tile: String) : Sheet("Dashboard view") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val found = board.pages.firstNotNullOfOrNull { page -> page.tiles.firstOrNull { it.id == tile } } ?: return
        val known by produceState<HaDashboards?>(null) {
            value = try {
                wire.decodeFromJsonElement<HaDashboards>(slate.link.act("ha.dashboard"))
            } catch (error: ActionFailed) {
                slate.notify(error.message.orEmpty(), false)
                null
            }
        }
        val listed = known ?: return Hint("Asking Home Assistant", Modifier.height(80.dp))
        listed.problem?.let { Text(it, color = LocalPalette.current.muted, style = Type.small) }
        listed.views.forEach { view ->
            Choice(view.name, found[HOME_VIEW] == view.path, Modifier.fillMaxWidth(), view.path) {
                slate.store.changeTile(tile) { it.with(HOME_VIEW, view.path) }
                sheets.close()
            }
        }
    }
}

class PrintersSheet : Sheet("Printers") {
    override val topics = listOf("printers")

    @Composable
    override fun ColumnScope.Content() {
        val sheets = LocalSheets.current
        val known by LocalSlate.current.link.topics.house.printers.value.collectAsStateWithLifecycle()
        val printers = known?.printers ?: return Hint("Waiting for the PC", Modifier.height(80.dp))
        if (printers.isEmpty()) Text("Add a printer in Slate on the PC, under Connections.", color = LocalPalette.current.muted, style = Type.small)
        printers.forEach { printer -> Choice(printer.name, false, Modifier.fillMaxWidth(), printer.summary()) { sheets.open(PrinterSheet(printer.id, printer.name)) } }
    }
}

class PrinterSheet(private val id: String, name: String) : Sheet(name, wide = true) {
    override val topics = listOf("printers")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val known by slate.link.topics.house.printers.value.collectAsStateWithLifecycle()
        val printer = known?.printers?.firstOrNull { it.id == id } ?: return Hint("Waiting for the PC", Modifier.height(80.dp))
        PrinterSummary(printer, null)
        if (!printer.connected) return
        Camera(id, 3_000, Modifier.fillMaxWidth())
        val send = { action: String, held: Boolean, build: JsonObjectBuilder.() -> Unit ->
            slate.act(action) {
                put("id", id)
                if (held) put("held", true)
                build()
            }
        }
        if (printer.printing) TextButton("Pause", Modifier.fillMaxWidth(), "pause", strong = true) { send("printer.pause", false) {} }
        if (printer.paused) HoldButton("Hold to resume", Modifier.fillMaxWidth(), "play") { send("printer.resume", true) {} }
        if (printer.busy) HoldButton("Hold to stop the print", Modifier.fillMaxWidth(), "close") { send("printer.stop", true) {} }
        printer.light?.let { on -> Choice("Light", on, Modifier.fillMaxWidth()) { send("printer.light", false) { put("on", !on) } } }
        printer.speed?.let { speed ->
            Heading("Speed")
            if (printer.maker == "bambu") Options(listOf("Silent" to 1, "Standard" to 2, "Sport" to 3, "Ludicrous" to 4), "" to speed, { it.first }) { send("printer.speed", false) { put("value", it.second) } }
            else Options(listOf(50, 75, 100, 125, 150), speed, { "$it%" }) { send("printer.speed", false) { put("value", it) } }
        }
        printer.heats.filter { it.set }.forEach { heat ->
            var wanted by remember(heat.id) { mutableStateOf("") }
            Heading("${heat.name} ${heat.reading()}" + heat.material?.let { ", $it" }.orEmpty())
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                TextBox(wanted, "Degrees", Modifier.weight(1f), keyboard = KeyboardType.Number) { wanted = it }
                HoldButton("Hold to heat") {
                    wanted.toIntOrNull()?.takeIf { it > 0 }?.let { degrees ->
                        send("printer.heat", true) {
                            put("heat", heat.id)
                            put("value", degrees)
                        }
                    }
                }
                TextButton("Off") {
                    send("printer.heat", false) {
                        put("heat", heat.id)
                        put("value", 0)
                    }
                }
            }
        }
        if (printer.filaments.isNotEmpty()) {
            Heading("Filament")
            printer.filaments.forEach { Line(it.material.ifEmpty { "Unknown" } + if (it.active) ", in use" else "") }
        }
        if (!printer.busy) HoldButton("Hold to home all axes", Modifier.fillMaxWidth(), "home") { send("printer.home", true) {} }
        if (!printer.busy && printer.maker != "bambu") TextButton("Start a stored file", Modifier.fillMaxWidth(), "folder") { sheets.open(PrinterFiles(id)) }
    }
}

private class PrinterFiles(private val id: String) : Sheet("Stored files") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        var query by remember { mutableStateOf("") }
        val files by produceState<List<String>?>(null) { value = slate.ask("printer.files") { put("id", id) } }
        TextBox(query, "Search files") { query = it }
        val listed = files ?: return Hint("Asking the printer", Modifier.height(80.dp))
        listed.filter { it.contains(query.trim(), ignoreCase = true) }.take(60).forEach { file ->
            HoldButton("Hold to print $file", Modifier.fillMaxWidth(), "play") {
                slate.act("printer.start") {
                    put("id", id)
                    put("file", file)
                    put("held", true)
                }
                sheets.back()
            }
        }
    }
}

@Composable
fun MqttStatus(mqtt: Mqtt) {
    val link = LocalSlate.current.link
    rememberTick(30_000)
    Line(mqtt.summary() + mqtt.last?.let { ", last message ${ago(link.pcNow() - it)}" }.orEmpty(), style = Type.small, color = LocalPalette.current.muted)
}

@Composable
fun MqttValues(values: List<MqttValue>) {
    val link = LocalSlate.current.link
    rememberTick(30_000)
    values.forEach { value ->
        Row(Modifier.fillMaxWidth().heightIn(min = 32.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Line(value.name, Modifier.weight(1f))
            Line(value.value?.let { "$it ${value.unit}".trim() } ?: "Nothing yet", style = Type.strong)
            value.at?.let { Line(ago(link.pcNow() - it), style = Type.small, color = LocalPalette.current.muted) }
        }
    }
}

@Composable
fun MqttActions(actions: List<MqttAction>) {
    val slate = LocalSlate.current
    actions.forEach { action ->
        val send = { message: String, build: JsonObjectBuilder.() -> Unit ->
            slate.act(message) {
                put("id", action.id)
                if (!action.tap) put("held", true)
                build()
            }
        }
        val label = if (action.kind == "toggle") "${action.name}, " + (action.on?.let { if (it) "on" else "off" } ?: "state not known") else action.name
        when {
            action.kind == "slider" -> {
                var wanted by remember(action.id, action.value) { mutableStateOf(action.percent()) }
                Line("$label, ${plain(action.at(wanted))}", style = Type.label)
                Slide(wanted, false, action.name, onRelease = {
                    wanted = it
                    if (action.tap) send("mqtt.volume") { put("value", action.at(it)) }
                }) {}
                if (!action.tap) HoldButton("Hold to send ${plain(action.at(wanted))}", Modifier.fillMaxWidth()) { send("mqtt.volume") { put("value", action.at(wanted)) } }
            }
            action.tap -> TextButton(label, Modifier.fillMaxWidth(), strong = action.on == true) { send("mqtt.send") {} }
            else -> HoldButton(label, Modifier.fillMaxWidth()) { send("mqtt.send") {} }
        }
    }
}

class MqttSheet : Sheet("MQTT") {
    override val topics = listOf("mqtt")

    @Composable
    override fun ColumnScope.Content() {
        val known by LocalSlate.current.link.topics.house.mqtt.value.collectAsStateWithLifecycle()
        val mqtt = known ?: return Hint("Waiting for the PC", Modifier.height(80.dp))
        MqttStatus(mqtt)
        if (mqtt.values.isEmpty() && mqtt.actions.isEmpty()) Text("Add values and actions in Slate on the PC, under Connections.", color = LocalPalette.current.muted, style = Type.small)
        MqttValues(mqtt.values)
        MqttActions(mqtt.actions)
    }
}
