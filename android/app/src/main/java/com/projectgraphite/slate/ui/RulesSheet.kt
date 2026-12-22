package com.projectgraphite.slate.ui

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
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.link.ConditionKind
import com.projectgraphite.slate.link.PcCondition
import com.projectgraphite.slate.link.PcRule
import com.projectgraphite.slate.link.PcStep
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.tools.Rule
import com.projectgraphite.slate.tools.Shown
import com.projectgraphite.slate.tools.change
import com.projectgraphite.slate.tools.request
import com.projectgraphite.slate.tools.turn
import com.projectgraphite.slate.widgets.readyFor
import com.projectgraphite.slate.widgets.run
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

private const val FRESH = 30_000L
private const val HELD = "held"

private var dimming by mutableStateOf<Set<String>>(emptySet())
private var woken by mutableStateOf<Set<String>>(emptySet())

private class Acted(val since: Long, val rule: PcRule)

private fun Slate.perform(steps: List<PcStep>, goTo: (String) -> Unit) = steps.forEach { step ->
    when (step.kind) {
        "message" -> notify(step.text)
        "key" -> step.key?.let { run(wire.decodeFromJsonElement(KeyAction.serializer(), it), goTo) }
    }
}

@Composable
fun RuleDriver(board: Board, here: String, editing: Boolean, goTo: (String) -> Unit) {
    val slate = LocalSlate.current
    val state by slate.link.topics.routines.rules.value.collectAsStateWithLifecycle()
    val acted = remember { mutableMapOf<String, Acted>() }
    var shown by remember { mutableStateOf<Shown?>(null) }
    var back by remember { mutableStateOf(true) }
    val page by rememberUpdatedState(here)
    LaunchedEffect(state != null, board.tools.rules) {
        if (state == null || board.tools.rules.isEmpty()) return@LaunchedEffect
        val adopted = slate.perform("rules.adopt") {
            put("back", board.tools.comeBack)
            put(
                "rules",
                buildJsonArray {
                    board.tools.rules.forEach { rule ->
                        add(
                            buildJsonObject {
                                put("program", rule.program)
                                put("title", rule.title)
                                put("page", rule.page)
                            },
                        )
                    }
                },
            )
        }
        if (adopted) slate.change { it.copy(rules = emptyList()) }
    }
    LaunchedEffect(state?.holding, editing) {
        val known = state ?: return@LaunchedEffect
        if (editing) return@LaunchedEffect
        val since = known.holding.associate { it.id to it.since }
        acted.entries.filter { since[it.key] != it.value.since }.toList().forEach { (id, was) ->
            acted.remove(id)
            slate.perform(was.rule.after, goTo)
            was.rule.after.lastOrNull { it.kind == "page" }?.let { goTo(it.page) }
        }
        known.held.forEach { rule ->
            val at = since.getValue(rule.id)
            if (acted.put(rule.id, Acted(at, rule))?.since != at && slate.link.pcNow() - at < FRESH) slate.perform(rule.then, goTo)
        }
        dimming = known.held.filter { rule -> rule.then.any { it.kind == "dim" } }.map { "${it.id} ${since[it.id]}" }.toSet()
        val turning = known.held.firstNotNullOfOrNull { rule -> rule.then.firstOrNull { it.kind == "page" }?.let { rule to it.page } }
            ?.takeIf { (_, target) -> board.pages.any { it.id == target } }
        turning?.let { back = it.first.back }
        val next = turn(listOfNotNull(turning?.let { Rule(HELD, "", it.second) }), if (turning == null) "" else HELD, false, page, shown, back)
        shown = next.shown
        next.goTo?.let(goTo)
    }
}

@Composable
fun RuleDim() {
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
        Text("The PC watches what you choose, and the tablet or the PC does the rest.", color = palette.muted)
        TextButton(if (known.paused == null) "Pause all for an hour" else "Resume the rules", Modifier.fillMaxWidth(), if (known.paused == null) "pause" else "play") { slate.act("rules.pause") }
        val (profiles, rules) = known.rules.partition { it.`when` == null }
        val holding = known.holding.map { it.id }.toSet()
        @Composable
        fun row(rule: PcRule) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Column(Modifier.weight(1f).clickable { sheets.open(RuleSheet(rule)) }.padding(vertical = 4.dp)) {
                    Line(if (rule.id in holding) "${rule.name}, on now" else rule.name)
                    Text(rule.says, color = palette.muted, style = Type.small, maxLines = 3)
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
        Heading("Profiles you switch on and off")
        profiles.forEach { row(it) }
        TextButton("Add a profile", Modifier.fillMaxWidth(), "plus") { sheets.open(RuleSheet(PcRule(name = "Focus"))) }
    }
}

class RuleSheet(start: PcRule) : Sheet(if (start.id.isEmpty()) "New rule" else start.name, wide = true) {
    private var rule by mutableStateOf(start)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val kinds by produceState(emptyList<ConditionKind>()) { value = slate.ask("rules.kinds") }
        val send = { act: String -> slate.act(act) { put("id", rule.id) } }
        TextBox(rule.name, "Name") { rule = rule.copy(name = it) }
        val condition = rule.`when`
        if (condition != null) {
            Heading("When")
            ConditionEditor(condition, kinds, 0) { rule = rule.copy(`when` = it) }
        }
        Heading(if (condition == null) "When switched on" else "Do")
        StepList(rule.then) { rule = rule.copy(then = it) }
        Heading(if (condition == null) "When switched off" else "When it ends")
        StepList(rule.after) { rule = rule.copy(after = it) }
        if (condition != null) {
            Heading("Only after it has been true for")
            Options(listOf(0L, 5L, 15L, 60L, 300L), rule.hold, { if (it == 0L) "No wait" else if (it < 60) "$it s" else "${it / 60} min" }) { rule = rule.copy(hold = it) }
            Heading("Then rest for")
            Options(listOf(0L, 1L, 5L, 15L, 60L), rule.rest, { if (it == 0L) "No rest" else "$it min" }) { rule = rule.copy(rest = it) }
        }
        if (rule.then.any { it.kind == "page" }) {
            Heading("When it ends, the page")
            Options(listOf(true, false), rule.back, { if (it) "Goes back" else "Stays" }) { rule = rule.copy(back = it) }
        }
        TextButton("Save", Modifier.fillMaxWidth(), strong = true) {
            slate.scope.launch {
                if (slate.perform("rules.save") { put("rule", wire.encodeToJsonElement(PcRule.serializer(), rule)) }) sheets.back()
            }
        }
        if (rule.id.isNotEmpty()) {
            TextButton("Try it for five seconds", Modifier.fillMaxWidth(), "play") { send("rules.test") }
            TextButton("Move up, so it wins over others", Modifier.fillMaxWidth(), "arrowUp") {
                slate.act("rules.move") {
                    put("id", rule.id)
                    put("by", -1)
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
                ConditionEditor(child, kinds, depth + 1) { changed ->
                    val of = if (changed == null) condition.of.filterIndexed { at, _ -> at != index } else condition.of.mapIndexed { at, old -> if (at == index) changed else old }
                    onChange(if (of.size == 1) of.first() else condition.copy(of = of))
                }
            }
            TextButton("Add a condition", Modifier.fillMaxWidth(), "plus") { onChange(condition.copy(of = condition.of + PcCondition("app"))) }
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
        Options(kind.ops, condition.op, { mapOf(">" to "Above", "<" to "Below", ">=" to "At least", "<=" to "At most", "=" to "Equal to", "on" to "On")[it] ?: it }) { onChange(condition.copy(op = it)) }
    }
    if (kind.value != null) {
        NumberBox(condition.value, kind.unit) { onChange(condition.copy(value = it)) }
    } else if (kind.ops.isNotEmpty() && condition.op != "on") {
        TextBox(condition.value?.let(::plain) ?: condition.arg, kind.arg) { typed ->
            val number = typed.toDoubleOrNull()?.takeIf { condition.op != "=" }
            onChange(condition.copy(value = number, arg = typed))
        }
    } else if (kind.arg.isNotEmpty() && kind.ops.isEmpty()) {
        TextBox(condition.arg, kind.arg) { onChange(condition.copy(arg = it)) }
    }
    if (kind.ops.isNotEmpty() && condition.op != "on" && condition.op != "=") {
        Text("Release at, so it does not flicker (optional)", color = palette.muted, style = Type.small)
        NumberBox(condition.release, kind.unit) { onChange(condition.copy(release = it)) }
    }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        Choice("Turn it around (not)", condition.not, Modifier.weight(1f)) { onChange(condition.copy(not = !condition.not)) }
        if (depth == 0) Choice("Add another", false, Modifier.weight(1f)) { onChange(PcCondition("all", of = listOf(condition, PcCondition("app")))) }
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
            Choice(kind.title, false, Modifier.fillMaxWidth()) {
                onPick(kind)
                sheets.back()
            }
        }
    }
}

@Composable
private fun StepList(steps: List<PcStep>, onChange: (List<PcStep>) -> Unit) {
    val sheets = LocalSheets.current
    steps.forEachIndexed { index, step ->
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Line(step.words, Modifier.weight(1f))
            GlyphButton("trash", "Remove ${step.words}") { onChange(steps.filterIndexed { at, _ -> at != index }) }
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

private class StepSheet(private val onPick: (PcStep) -> Unit) : Sheet("Do what") {
    private var text by mutableStateOf("")

    @Composable
    override fun ColumnScope.Content() {
        val sheets = LocalSheets.current
        val pick = { step: PcStep ->
            onPick(step)
            sheets.back()
        }
        TextButton("A page or any key action", Modifier.fillMaxWidth(), "sparkle") {
            sheets.open(
                ActionSheet { label, _, action ->
                    onPick(stepFor(label, action))
                },
            )
        }
        TextButton("Dim the tablet", Modifier.fillMaxWidth(), "moon") { pick(PcStep("dim")) }
        Heading("Or say something")
        TextBox(text, "Message", lines = 3) { text = it }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton("On the tablet", Modifier.weight(1f), enabled = text.isNotBlank()) { pick(PcStep("message", text = text)) }
            TextButton("On the PC", Modifier.weight(1f), enabled = text.isNotBlank()) { pick(PcStep("notify", text = text)) }
        }
    }
}
