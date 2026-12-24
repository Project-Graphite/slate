package com.projectgraphite.slate.ui

import androidx.compose.runtime.key
import android.content.Intent
import android.content.IntentFilter
import android.os.BatteryManager
import android.os.SystemClock
import android.text.format.DateUtils
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.link.ConditionKind
import com.projectgraphite.slate.link.Holding
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.RuleDevice
import com.projectgraphite.slate.link.PcCondition
import com.projectgraphite.slate.link.PcRule
import com.projectgraphite.slate.link.PcStep
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.tools.Rule
import com.projectgraphite.slate.tools.Shown
import com.projectgraphite.slate.tools.request
import com.projectgraphite.slate.tools.turn
import kotlinx.serialization.json.jsonArray
import com.projectgraphite.slate.widgets.readyFor
import com.projectgraphite.slate.widgets.run
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

private const val FRESH = 30_000L
private const val HELD = "held"
private val WORDED = setOf("on", "=", "!=")

private var dimming by mutableStateOf<Set<String>>(emptySet())
private var woken by mutableStateOf<Set<String>>(emptySet())

private class Acted(val held: Holding, val rule: PcRule)

private class Switching(val page: String, val go: () -> Unit, val stay: () -> Unit)

private var switching by mutableStateOf<Switching?>(null)

private fun Slate.mine(step: PcStep) = step.device.isEmpty() || step.device == link.trust.deviceId

private fun Slate.perform(steps: List<PcStep>, detail: String, goTo: (String) -> Unit) = steps.filter(::mine).forEach { step ->
    when (step.kind) {
        "message" -> announce(step.text.replace("{detail}", detail), step.level)
        "sound" -> chime()
        "key" -> step.key?.let { run(wire.decodeFromJsonElement(KeyAction.serializer(), it), goTo) }
    }
}

private fun Slate.follow(holding: List<Holding>, held: List<PcRule>, acted: MutableMap<String, Acted>, goTo: (String) -> Unit) {
    val now = holding.associateBy { it.id }
    acted.entries.filter { now[it.key]?.since != it.value.held.since }.toList().forEach { (id, was) ->
        acted.remove(id)
        perform(was.rule.after, was.held.detail, goTo)
        was.rule.after.lastOrNull { it.kind == "page" && mine(it) }?.let { goTo(it.page) }
    }
    held.forEach { rule ->
        val holds = now.getValue(rule.id)
        if (acted.put(rule.id, Acted(holds, rule))?.held?.fired != holds.fired && link.pcNow() - holds.fired < FRESH) perform(rule.then, holds.detail, goTo)
    }
}

@Composable
fun SenseDriver(editing: Boolean, goTo: (String) -> Unit) {
    val slate = LocalSlate.current
    val sensing by slate.link.topics.senses.sensing.value.collectAsStateWithLifecycle()
    val acted = remember { mutableMapOf<String, Acted>() }
    LaunchedEffect(sensing?.holding, editing) {
        if (editing) return@LaunchedEffect
        slate.follow(sensing?.holding.orEmpty(), sensing?.rules.orEmpty(), acted, goTo)
    }
}

@Composable
fun VoiceDriver(goTo: (String) -> Unit) {
    val slate = LocalSlate.current
    val go by rememberUpdatedState(goTo)
    LaunchedEffect(Unit) {
        slate.voice.steps.collect { steps ->
            slate.perform(steps, "", go)
            if (steps.any { it.kind == "dim" && slate.mine(it) }) dimming = dimming + "voice ${slate.link.pcNow()}"
            steps.lastOrNull { it.kind == "page" && slate.mine(it) }?.let { go(it.page) }
        }
    }
}

@Composable
fun RuleDriver(board: Board, here: String, editing: Boolean, goTo: (String) -> Unit) {
    val slate = LocalSlate.current
    val state by slate.link.topics.routines.rules.value.collectAsStateWithLifecycle()
    val acted = remember { mutableMapOf<String, Acted>() }
    var shown by remember { mutableStateOf<Shown?>(null) }
    var back by remember { mutableStateOf(true) }
    var coming by remember { mutableStateOf<String?>(null) }
    var switched by remember { mutableStateOf(0L) }
    var turnedBy by remember { mutableStateOf("") }
    var released by remember { mutableStateOf("") }
    val page by rememberUpdatedState(here)
    val go by rememberUpdatedState(goTo)
    val preferences = board.preferences
    LaunchedEffect(coming) {
        switching = null
        val target = coming ?: return@LaunchedEffect
        delay(preferences.switchGap * 1_000L - (SystemClock.elapsedRealtime() - switched))
        val arrive = {
            switched = SystemClock.elapsedRealtime()
            switching = null
            coming = null
            go(target)
        }
        if (preferences.switchCountdown > 0) {
            val title = board.pages.firstOrNull { it.id == target }?.name.orEmpty()
            switching = Switching(title, arrive) { coming = null }
            delay(preferences.switchCountdown * 1_000L)
        }
        arrive()
    }
    LaunchedEffect(shown) {
        val kept = shown ?: return@LaunchedEffect
        if (preferences.ruleHold == 0) return@LaunchedEffect
        delay(preferences.ruleHold * 60_000L)
        released = turnedBy
        shown = null
        if (page == kept.to) go(kept.from)
    }
    LaunchedEffect(state != null, board.tools) {
        val rules = board.tools?.get("rules")?.jsonArray
        if (state == null || rules.isNullOrEmpty()) return@LaunchedEffect
        val adopted = slate.perform("rules.adopt") {
            put("back", board.tools["comeBack"] ?: JsonPrimitive(true))
            put("rules", rules)
        }
        if (adopted) slate.store.change { it.copy(tools = it.tools?.let { kept -> JsonObject(kept - "rules" - "comeBack") }?.takeIf { kept -> kept.isNotEmpty() }) }
    }
    val connection by slate.link.state.collectAsStateWithLifecycle()
    val context = LocalContext.current
    LaunchedEffect(state?.wants, connection) {
        if (state?.wants?.contains("power") != true || connection !is LinkState.Connected) return@LaunchedEffect
        while (true) {
            context.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))?.let { battery ->
                slate.link.send("rules.power") {
                    put("level", battery.getIntExtra(BatteryManager.EXTRA_LEVEL, 0) * 100 / battery.getIntExtra(BatteryManager.EXTRA_SCALE, 100))
                    put("plugged", battery.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) != 0)
                    put("temperature", battery.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, 0) / 10.0)
                }
            }
            delay(30_000)
        }
    }
    LaunchedEffect(state?.holding, editing) {
        val known = state ?: return@LaunchedEffect
        if (editing) return@LaunchedEffect
        val holding = known.holding.associateBy { it.id }
        slate.follow(known.holding, known.held, acted, goTo)
        dimming = known.held.filter { rule -> rule.then.any { it.kind == "dim" && slate.mine(it) } }.map { "${it.id} ${holding[it.id]?.since}" }.toSet()
        val turning = known.held.firstNotNullOfOrNull { rule -> rule.then.firstOrNull { it.kind == "page" && slate.mine(it) }?.let { rule to it.page } }
            ?.takeIf { (rule, target) -> board.pages.any { it.id == target } && "${rule.id} ${holding[rule.id]?.since}" != released }
        turning?.let {
            back = it.first.back
            turnedBy = "${it.first.id} ${holding[it.first.id]?.since}"
        }
        val next = turn(listOfNotNull(turning?.let { Rule(HELD, "", it.second) }), if (turning == null) "" else HELD, false, page, shown, back)
        shown = next.shown
        coming = next.goTo
    }
}

@Composable
fun RuleDim() {
    switching?.let { next ->
        Box(Modifier.fillMaxSize().padding(24.dp), Alignment.BottomCenter) {
            Row(Modifier.clip(ControlShape).background(LocalPalette.current.raised).padding(12.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Line("Switching to ${next.page}")
                TextButton("Stay", onClick = next.stay)
                TextButton("Go now", strong = true, onClick = next.go)
            }
        }
    }
    if (dimming.isEmpty() || woken.containsAll(dimming)) return
    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.88f)).clickable(remember { MutableInteractionSource() }, null) { woken = dimming })
}

class RulesSheet : Sheet("Rules", wide = true) {
    override val topics = listOf("rules")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val state by slate.link.topics.routines.rules.value.collectAsStateWithLifecycle()
        val known = state ?: return Text("Waiting for the PC", color = palette.muted)
        Text("The PC watches what you choose, and your devices or the PC do the rest.", color = palette.muted)
        TextButton(if (known.paused == null) "Pause all for an hour" else "Resume the rules", Modifier.fillMaxWidth(), if (known.paused == null) "pause" else "play") { slate.act("rules.pause") }
        val (profiles, rules) = known.rules.partition { it.`when` == null }
        val holding = known.holding.map { it.id }.toSet()
        @Composable
        fun row(rule: PcRule) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Column(Modifier.weight(1f).clickable { sheets.open(RuleSheet(rule)) }.padding(vertical = 4.dp)) {
                    Line(if (rule.id in holding) "${rule.name}, on now" else rule.name)
                    Text(rule.says, color = palette.muted, style = Type.small, maxLines = 3)
                    rule.blocked?.let { Text(it, color = palette.ink, style = Type.small) }
                    rule.ran?.let { ran ->
                        Text(
                            listOfNotNull("Last ran ${DateUtils.getRelativeTimeSpanString(ran.at, slate.link.pcNow(), DateUtils.MINUTE_IN_MILLIS)}: ${ran.why}", ran.failed).joinToString(". "),
                            color = palette.muted, style = Type.small, maxLines = 3,
                        )
                    }
                }
                if (rule.`when` == null) {
                    GlyphButton(if (rule.id in holding) "pause" else "play", if (rule.id in holding) "End ${rule.name}" else "Start ${rule.name}", active = rule.id in holding) { slate.act("rules.toggle") { put("id", rule.id) } }
                } else {
                    Choice(if (rule.on) "On" else "Off", rule.on) { slate.act("rules.enable") { put("id", rule.id) } }
                }
            }
        }
        if (rules.isNotEmpty()) Heading("When this happens")
        rules.forEach { row(it) }
        TextButton("Add a rule", Modifier.fillMaxWidth(), "plus") { sheets.open(RuleSheet(PcRule(`when` = PcCondition("app")))) }
        TextButton("Start from a ready rule", Modifier.fillMaxWidth(), "sparkle") { sheets.open(PresetSheet()) }
        Heading("Profiles you switch on and off")
        profiles.forEach { row(it) }
        TextButton("Add a profile", Modifier.fillMaxWidth(), "plus") { sheets.open(RuleSheet(PcRule(name = "Focus"))) }
    }
}

private class PresetSheet : Sheet("Ready rules") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        asked("The PC has no ready rules") { slate.listed<PcRule>("rules.presets") }?.forEach { preset ->
            Choice(preset.name, null, Modifier.fillMaxWidth()) {
                sheets.back()
                sheets.open(RuleSheet(preset))
            }
        }
    }
}

class RuleSheet(private val start: PcRule) : Sheet(if (start.id.isEmpty()) "New rule" else start.name, wide = true) {
    private var rule by mutableStateOf(start)
    override val unsaved get() = rule != start

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val state by slate.link.topics.routines.rules.value.collectAsStateWithLifecycle()
        val devices = state?.devices.orEmpty()
        val send = { act: String -> slate.act(act) { put("id", rule.id) } }
        TextBox(rule.name, "Name") { rule = rule.copy(name = it) }
        val condition = rule.`when`
        if (condition != null) {
            Heading("When")
            asked("The PC listed no conditions") { slate.listed<ConditionKind>("rules.kinds") }?.let { kinds ->
                ConditionEditor(condition, kinds, 0) { rule = rule.copy(`when` = it) }
            }
        }
        Heading(if (condition == null) "When switched on" else "Do")
        StepList(rule.then, devices) { rule = rule.copy(then = it) }
        Heading(if (condition == null) "When switched off" else "When it ends")
        StepList(rule.after, devices) { rule = rule.copy(after = it) }
        if (condition != null) {
            Heading("Only after it has been true for")
            Options(listOf(0L, 5L, 15L, 60L, 300L, 600L, 1800L), rule.hold, { if (it == 0L) "No wait" else if (it < 60) "$it s" else "${it / 60} min" }) { rule = rule.copy(hold = it) }
            Heading("Then wait before running again")
            Options(listOf(0L, 1L, 5L, 15L, 60L), rule.rest, { if (it == 0L) "No pause" else "$it min" }) { rule = rule.copy(rest = it) }
            Heading("After it stops being true")
            Options(listOf(null, 0L, 60L, 600L), rule.keep, { if (it == null) "Automatic" else if (it == 0L) "Ends at once" else "Stays ${it / 60} min" }) { rule = rule.copy(keep = it) }
        }
        if (rule.then.any { it.kind == "page" || (it.run as? JsonObject)?.get("act") == JsonPrimitive("pushed.set") }) {
            Heading("When it ends, pages and set values")
            Options(listOf(true, false), rule.back, { if (it) "Are undone" else "Stay" }) { rule = rule.copy(back = it) }
        }
        TextButton("Save", Modifier.fillMaxWidth(), strong = true) {
            slate.scope.launch {
                if (slate.perform("rules.save") { put("rule", wire.encodeToJsonElement(PcRule.serializer(), rule)) }) sheets.back()
            }
        }
        if (rule.id.isNotEmpty()) {
            TextButton(if (rule == start) "Test now" else "Save and test", Modifier.fillMaxWidth(), "play") {
                slate.scope.launch {
                    if (rule == start || slate.perform("rules.save") { put("rule", wire.encodeToJsonElement(PcRule.serializer(), rule)) }) send("rules.test")
                }
            }
            TextButton("Move up, so it wins over others", Modifier.fillMaxWidth(), "arrowUp") {
                slate.act("rules.move") {
                    put("id", rule.id)
                    put("by", -1)
                }
            }
            TextButton("Move down", Modifier.fillMaxWidth(), "arrowDown") {
                slate.act("rules.move") {
                    put("id", rule.id)
                    put("by", 1)
                }
            }
            HoldButton("Hold to delete", Modifier.fillMaxWidth(), "trash") {
                send("rules.remove")
                sheets.back()
            }
        }
    }
}

@Composable
private fun ConditionEditor(condition: PcCondition, kinds: List<ConditionKind>, depth: Int, onChange: (PcCondition?) -> Unit) {
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    if (condition.group) {
        Options(listOf("all", "any"), condition.kind, { if (it == "all") "All of these" else "Any of these" }) { onChange(condition.copy(kind = it)) }
        Column(Modifier.padding(start = 16.dp), Arrangement.spacedBy(8.dp)) {
            condition.of.forEachIndexed { index, child ->
                key(condition.of.size, index) {
                    ConditionEditor(child, kinds, depth + 1) { changed ->
                        val of = if (changed == null) condition.of.filterIndexed { at, _ -> at != index } else condition.of.mapIndexed { at, old -> if (at == index) changed else old }
                        onChange(if (of.size == 1) of.first() else condition.copy(of = of))
                    }
                }
            }
            TextButton("Add a condition", Modifier.fillMaxWidth(), "plus") { onChange(condition.copy(of = condition.of + PcCondition("app"))) }
            TextButton("Add a group", Modifier.fillMaxWidth(), "plus") {
                onChange(condition.copy(of = condition.of + PcCondition(if (condition.kind == "all") "any" else "all", of = listOf(PcCondition("app"), PcCondition("app")))))
            }
            Choice("Turn it around (not)", condition.not, Modifier.fillMaxWidth()) { onChange(condition.copy(not = !condition.not)) }
        }
        return
    }
    val kind = kinds.firstOrNull { it.id == condition.kind }
    TextButton(kind?.title ?: "Choose", Modifier.fillMaxWidth()) {
        sheets.open(KindSheet(kinds) { onChange(PcCondition(it.id, op = it.ops.firstOrNull().orEmpty(), value = it.value, not = condition.not)) })
    }
    if (kind == null) return
    if (kind.name.isNotEmpty()) TextBox(condition.name, kind.name) { onChange(condition.copy(name = it)) }
    if (kind.ops.isNotEmpty()) {
        Options(kind.ops, condition.op, { mapOf(">" to "Above", "<" to "Below", ">=" to "At least", "<=" to "At most", "=" to "Equal to", "!=" to "Not equal to", "on" to "On", "stale" to "Not updated for")[it] ?: it }) { op ->
            onChange(condition.copy(op = op, value = if (kind.value != null) condition.value else condition.arg.toDoubleOrNull()?.takeIf { op !in WORDED }))
        }
    }
    if (kind.value != null) {
        NumberBox(condition.value, kind.unit) { onChange(condition.copy(value = it)) }
    } else if (kind.ops.isNotEmpty() && condition.op != "on") {
        TextBox(condition.value?.let(::plain) ?: condition.arg, if (condition.op == "stale") "Seconds" else kind.arg) { typed ->
            val number = typed.toDoubleOrNull()?.takeIf { condition.op !in WORDED }
            onChange(condition.copy(value = number, arg = typed))
        }
    } else if (kind.arg.isNotEmpty() && kind.ops.isEmpty()) {
        TextBox(condition.arg, kind.arg) { onChange(condition.copy(arg = it)) }
    }
    if (kind.ops.isNotEmpty() && condition.op !in WORDED && condition.op != "stale") {
        Text("Release at, so it does not flicker (optional)", color = palette.muted, style = Type.small)
        NumberBox(condition.release, kind.unit) { onChange(condition.copy(release = it)) }
    }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        Choice("Turn it around (not)", condition.not, Modifier.weight(1f)) { onChange(condition.copy(not = !condition.not)) }
        if (depth == 0) Choice("Add another", null, Modifier.weight(1f)) { onChange(PcCondition("all", of = listOf(condition, PcCondition("app")))) }
        else GlyphButton("trash", "Remove this condition") { onChange(null) }
    }
}

private fun plain(number: Double) = if (number % 1.0 == 0.0) "${number.toLong()}" else "$number"

@Composable
private fun NumberBox(value: Double?, unit: String, onChange: (Double?) -> Unit) {
    var typed by remember { mutableStateOf(value?.let(::plain).orEmpty()) }
    TextBox(typed, if (unit.isEmpty()) "Number" else "Number, $unit", keyboard = KeyboardType.Decimal) {
        typed = it
        onChange(it.toDoubleOrNull())
    }
}

private class KindSheet(private val kinds: List<ConditionKind>, private val onPick: (ConditionKind) -> Unit) : Sheet("When") {
    @Composable
    override fun ColumnScope.Content() {
        val sheets = LocalSheets.current
        kinds.forEach { kind ->
            Choice(kind.title, null, Modifier.fillMaxWidth()) {
                onPick(kind)
                sheets.back()
            }
        }
    }
}

@Composable
fun StepList(steps: List<PcStep>, devices: List<RuleDevice>, onChange: (List<PcStep>) -> Unit) {
    val sheets = LocalSheets.current
    val pages = LocalSlate.current.store.board.collectAsStateWithLifecycle().value.pages
    steps.forEachIndexed { index, step ->
        val change = { next: PcStep -> onChange(steps.mapIndexed { at, old -> if (at == index) next else old }) }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Line(step.words, Modifier.weight(1f))
            GlyphButton("trash", "Remove ${step.words}") { onChange(steps.filterIndexed { at, _ -> at != index }) }
        }
        if (step.kind == "page") {
            Options(pages.map { it.id }, step.page, { id -> pages.firstOrNull { it.id == id }?.name.orEmpty() }) { id -> change(step.copy(page = id, label = pages.first { it.id == id }.name)) }
        }
        if (step.kind == "message") Options(listOf("quiet", "", "urgent"), step.level, { if (it == "quiet") "Quiet" else if (it == "urgent") "Urgent" else "Normal" }) { change(step.copy(level = it)) }
        if (step.kind in listOf("page", "message", "dim", "sound", "key")) {
            val where = listOf("") + devices.map { it.id } + listOfNotNull("pc".takeIf { step.kind == "sound" })
            Options(where, step.device, { id -> if (id.isEmpty()) "Every device" else if (id == "pc") "This PC" else devices.firstOrNull { it.id == id }?.name ?: "Not paired" }) { change(step.copy(device = it)) }
        }
    }
    TextButton("Add an action", Modifier.fillMaxWidth(), "plus") { sheets.open(StepSheet { onChange(steps + it) }) }
}

private fun stepFor(label: String, action: KeyAction): PcStep {
    if (action is KeyAction.Page) return PcStep("page", label, page = action.page)
    val request = action.request()?.takeIf { readyFor(action)?.sheet == null }
        ?: return PcStep("key", label, key = wire.encodeToJsonElement(KeyAction.serializer(), action))
    return PcStep("run", label, run = JsonObject(request.with + ("act" to JsonPrimitive(request.act))))
}

private enum class Does(val title: String) { ACTION("Action"), APP("App"), WEB("Web pages"), KEYS("Keys"), TEXT("Type text"), PAGE("Page"), SAY("Message"), OTHER("Other") }

private class StepSheet(private val onPick: (PcStep) -> Unit) : Sheet("Add an action", scrolls = false) {
    private var does by mutableStateOf(Does.ACTION)
    private var written by mutableStateOf("")
    private var value by mutableStateOf("")
    override val unsaved get() = written.isNotEmpty()

    @Composable
    override fun ColumnScope.Content() {
        val sheets = LocalSheets.current
        val pages = LocalSlate.current.store.board.collectAsStateWithLifecycle().value.pages
        val pick = { step: PcStep ->
            onPick(step)
            sheets.back()
        }
        Options(Does.entries, does, { it.title }) {
            does = it
            written = ""
        }
        when (does) {
            Does.ACTION -> ActionPicker(null) { pick(stepFor(it.label, it.action)) }
            Does.APP -> AppPicker(null) { pick(stepFor("Open ${it.name}", KeyAction.App(it.id))) }
            Does.WEB -> {
                TextBox(written, "A web address, or several with one on each line", lines = 5) { written = it }
                val links = written.lines().filter(String::isNotBlank)
                Use(links.isNotEmpty()) { pick(stepFor(if (links.size == 1) "Open ${links.first().trim()}" else "Open ${links.size} web pages", KeyAction.Link(links.joinToString("\n")))) }
            }
            Does.KEYS -> {
                HotkeyPicker(written) { written = it }
                Use(written.isNotEmpty()) { pick(stepFor("Press $written", KeyAction.Hotkey(written))) }
            }
            Does.TEXT -> {
                TextBox(written, "Text to type", lines = 5) { written = it }
                Use(written.isNotEmpty()) { pick(stepFor("Type “${written.take(24)}”", KeyAction.Text(written))) }
            }
            Does.PAGE -> Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
                pages.forEach { page -> Choice(page.name, null, Modifier.fillMaxWidth()) { pick(PcStep("page", page.name, page = page.id)) } }
            }
            Does.SAY -> {
                TextBox(written, "Message", lines = 3) { written = it }
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                    TextButton("On devices", Modifier.weight(1f), enabled = written.isNotBlank()) { pick(PcStep("message", text = written)) }
                    TextButton("In Windows", Modifier.weight(1f), enabled = written.isNotBlank()) { pick(PcStep("notify", text = written)) }
                }
            }
            Does.OTHER -> {
                TextButton("Dim the screen", Modifier.fillMaxWidth(), "moon") { pick(PcStep("dim")) }
                TextButton("Play a sound", Modifier.fillMaxWidth(), "bell") { pick(PcStep("sound")) }
                Heading("Set a value for devices to show")
                TextBox(written, "Name of the value") { written = it }
                TextBox(value, "Value") { value = it }
                TextButton("Set it", Modifier.fillMaxWidth(), enabled = written.isNotBlank()) {
                    pick(
                        PcStep(
                            "run",
                            "Set a value",
                            run = buildJsonObject {
                                put("act", "pushed.set")
                                put("key", written)
                                put("value", value)
                            },
                        ),
                    )
                }
            }
        }
    }
}

@Composable
private fun Use(ready: Boolean, onUse: () -> Unit) = TextButton("Use it", Modifier.fillMaxWidth(), strong = true, enabled = ready, onClick = onUse)
