package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.ui.expecting
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.OUTPUT_COMMAND
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.TIME_CHART
import com.projectgraphite.slate.board.TIME_SPAN
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.JobState
import com.projectgraphite.slate.link.PcChoice
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.CommandsSheet
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Figure
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.HoldButton
import com.projectgraphite.slate.ui.JobSheet
import com.projectgraphite.slate.ui.JobsSheet
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.PresentSheet
import com.projectgraphite.slate.ui.ProfilesSheet
import com.projectgraphite.slate.ui.RangeSheet
import com.projectgraphite.slate.ui.RulesSheet
import com.projectgraphite.slate.ui.ScreenTimeSheet
import com.projectgraphite.slate.ui.ServiceSheet
import com.projectgraphite.slate.ui.Sheet
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.ask
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.put

private fun opens(label: String, icon: String, sheet: String, make: Sheet) =
    Ready("Routines", label, icon, does("routine.sheet", "sheet" to JsonPrimitive(sheet)), sheet = make)

private fun press(label: String, icon: String, keys: String) =
    Ready("Presentation", label, icon, does("keys", "keys" to JsonPrimitive(keys)))

private fun desktop(label: String, icon: String, to: String) =
    Ready("Desktops", label, icon, does("desktop.go", "to" to JsonPrimitive(to)))

val routinesKeys by lazy {
    listOf(
        Ready("Routines", "Pause rules", "pause", does("rules.pause"), topics = { listOf(routines.rules) }) {
            val state by link.topics.routines.rules.value.collectAsStateWithLifecycle()
            if (state?.paused != null) Face(on = true, label = "Resume rules", icon = "play", note = "Paused") else null
        },
        opens("Jobs and servers", "play", "jobs", JobsSheet()),
        opens("Layouts, screens and power", "windows", "profiles", ProfilesSheet()),
        opens("Your commands", "keyboard", "commands", CommandsSheet()),
        opens("Computer time", "clock", "time", ScreenTimeSheet()),
        opens("Presentation remote", "monitor", "present", PresentSheet()),
        press("Next slide", "next", "right"),
        press("Previous slide", "previous", "left"),
        press("Start slide show", "play", "f5"),
        press("Black screen", "moon", "b"),
        press("End slide show", "close", "esc"),
        desktop("Next desktop", "forward", "next"),
        desktop("Previous desktop", "back", "previous"),
        desktop("New desktop", "plus", "new"),
        desktop("Close desktop", "close", "close"),
    )
}

private fun JsonObject.word(key: String) = (this[key] as? JsonPrimitive)?.contentOrNull

fun routineReady(action: KeyAction.Do, label: String = "", group: String = "Routines", icon: String = "sparkle"): Ready? {
    val name = action.with.word("name") ?: action.with.word("number") ?: return null
    val title = label.ifEmpty { name }
    return when (action.act) {
        "routine.range" -> Ready(group, title, icon, action, sheet = RangeSheet(name))
        "command" -> Ready(group, title, icon, action, careful = (action.with["confirm"] as? JsonPrimitive)?.booleanOrNull == true, topics = { listOf(routines.outputs) }) {
            val outputs by link.topics.routines.outputs.value.collectAsStateWithLifecycle()
            outputs?.commands?.firstOrNull { it.name == name }?.let { command ->
                Face(on = command.on == true || command.running, note = command.value?.let(::tidy) ?: "Failed".takeIf { command.ok == false })
            }
        }
        "job.toggle", "job.restart", "job.open" -> Ready(group, title, icon, action, topics = { listOf(routines.jobs) }) {
            val jobs by link.topics.routines.jobs.value.collectAsStateWithLifecycle()
            val job = jobs?.jobs?.firstOrNull { it.name == name }
            if (job != null && action.act == "job.toggle") Face(on = job.running, note = job.words(), since = job.since.takeIf { job.running }) else null
        }
        "winservice.toggle" -> Ready(group, title, icon, action, topics = { listOf(routines.jobs) }) {
            val jobs by link.topics.routines.jobs.value.collectAsStateWithLifecycle()
            jobs?.services?.firstOrNull { it.name == name }?.let { Face(on = it.state == "running", note = it.state.replaceFirstChar(Char::uppercase)) }
        }
        "rules.toggle" -> Ready(group, title, icon, action, topics = { listOf(routines.rules) }) {
            val state by link.topics.routines.rules.value.collectAsStateWithLifecycle()
            if (state?.held?.any { it.name == name } == true) Face(on = true, note = "On") else null
        }
        "powerplan.set" -> Ready(group, title, icon, action, topics = { listOf(routines.profiles) }) {
            val profiles by link.topics.routines.profiles.value.collectAsStateWithLifecycle()
            if (profiles?.plans?.any { it.active && it.name == name } == true) Face(on = true) else null
        }
        "desktop.go" -> Ready(group, title, icon, action, topics = { listOf(routines.profiles) }) {
            val profiles by link.topics.routines.profiles.value.collectAsStateWithLifecycle()
            if (profiles?.desktop?.at == name.toIntOrNull()) Face(on = true) else null
        }
        "project.open", "layout.apply", "display.apply" -> Ready(group, title, icon, action)
        else -> null
    }
}

@Composable
fun routineChoices(every: Long): List<Ready> {
    val found = kept("routine", every) { ask<PcChoice>("routine.choices") }
    return found.mapNotNull { routineReady(KeyAction.Do(it.act, it.with), it.label, it.group, it.icon) } +
        (1..4).mapNotNull { routineReady(KeyAction.Do("desktop.go", buildJsonObject { put("number", it) }), "Desktop $it", "Desktops", "windows") }
}

fun tidy(number: Double) = if (number % 1.0 == 0.0) "${number.toLong()}" else "$number"

fun lasted(seconds: Long) = when {
    seconds < 60 -> "$seconds s"
    seconds < 3_600 -> "${seconds / 60} min"
    else -> "${seconds / 3_600} h ${seconds / 60 % 60} min"
}

fun JobState.words() = when (state) {
    "running" -> if (server) if (open == true) "Up on $port" else if (port != null) "Starting" else "Running" else "Running"
    "done" -> "Done in ${lasted((took ?: 0) / 1_000)}"
    "failed" -> "Failed after ${lasted((took ?: 0) / 1_000)}"
    "stopped" -> "Stopped"
    else -> if (open == true) "Port $port is busy" else "Not started"
}

@Composable
fun RoutinesWidgets(tile: Tile, preferences: Preferences) {
    when (tile.kind) {
        Kind.RULES -> RulesWidget()
        Kind.OUTPUT -> OutputWidget(tile)
        Kind.SCREEN_TIME -> ScreenTimeWidget(tile)
        Kind.JOBS -> JobsWidget()
        else -> Unit
    }
}

@Composable
private fun RulesWidget() {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val state by slate.link.topics.routines.rules.value.collectAsStateWithLifecycle()
    Card(title = "Rules", detail = RulesSheet()) {
        val known = state ?: return@Card Hint("Waiting for the PC")
        if (known.rules.isEmpty()) return@Card Hint("Tap to add a rule, or add one in Slate on the PC, under Routines")
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
            LazyColumn(Modifier.weight(1f).fillMaxWidth()) {
                if (known.held.isEmpty()) item { Text(if (known.paused != null) "Paused" else "No rule holds now", color = palette.muted, style = Type.small) }
                items(known.held, { it.id }) { rule ->
                    Column(Modifier.fillMaxWidth().heightIn(min = 40.dp)) {
                        Line(rule.name, style = Type.strong)
                        Line(rule.says, style = Type.small, color = palette.muted)
                    }
                }
            }
            val (paused, expect) = expecting(known.paused != null)
            TextButton(if (paused) "Resume" else "Pause for an hour", Modifier.fillMaxWidth(), if (paused) "play" else "pause") { expect(!paused) { slate.perform("rules.pause") } }
        }
    }
}

@Composable
private fun OutputWidget(tile: Tile) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val outputs by slate.link.topics.routines.outputs.value.collectAsStateWithLifecycle()
    val wanted = tile[OUTPUT_COMMAND].trim()
    val command = outputs?.commands?.let { all -> if (wanted.isEmpty()) all.firstOrNull { it.lines.isNotEmpty() || it.value != null } ?: all.firstOrNull() else all.firstOrNull { it.name.equals(wanted, true) } }
    Card(title = command?.name ?: "Command output", detail = CommandsSheet()) {
        if (outputs == null) return@Card Hint("Waiting for the PC")
        if (command == null) return@Card Hint(if (wanted.isEmpty()) "Add a command in Slate on the PC, under Commands" else "There is no command called $wanted")
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
            if (command.lines.isNotEmpty()) {
                LazyColumn(Modifier.weight(1f).fillMaxWidth(), reverseLayout = true) {
                    items(command.lines.asReversed()) { Line(it, style = Type.small.copy(fontFamily = FontFamily.Monospace), color = if (command.ok == false) palette.danger else palette.ink) }
                }
            } else if (command.value != null) {
                Figure(tidy(command.value), Modifier.weight(1f).fillMaxWidth())
            } else {
                Hint("Turn on Show output for it, then run it", Modifier.weight(1f))
            }
            val (running, expect) = expecting(command.running, command.name)
            val run = { expect(true) { slate.perform("command") { put("name", command.name) } } }
            if (command.range != null) Unit
            else if (command.confirm) HoldButton(if (running) "Running" else "Hold to run", Modifier.fillMaxWidth(), "play", run)
            else TextButton(if (running) "Running" else "Run", Modifier.fillMaxWidth(), "play", enabled = !running, onClick = run)
        }
    }
}

@Composable
private fun ScreenTimeWidget(tile: Tile) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val state by slate.link.topics.routines.screenTime.value.collectAsStateWithLifecycle()
    val week = tile[TIME_SPAN] == "week"
    Card(title = if (week) "Computer time, 7 days" else "Computer time today", detail = ScreenTimeSheet()) {
        val known = state ?: return@Card Hint("Waiting for the PC")
        if (!known.on) return@Card Hint("Turn it on in Slate on the PC, under Routines")
        val apps = if (week) known.week else known.today
        if (apps.isEmpty()) return@Card Hint("Nothing recorded yet")
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
            Line(lasted(apps.sumOf { it.seconds }), style = Type.title)
            LazyColumn(Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                items(apps, { it.app }) { app ->
                    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                            Line(app.app, Modifier.weight(1f), Type.small)
                            Line(lasted(app.seconds), style = Type.small, color = palette.muted)
                        }
                        Bar(app.seconds.toFloat() / apps.first().seconds, Modifier.fillMaxWidth().height(4.dp))
                    }
                }
            }
            if (tile.shows(TIME_CHART)) DayBars(known.days)
        }
    }
}

@Composable
fun DayBars(days: List<Long>) {
    val palette = LocalPalette.current
    val most = (days.maxOrNull() ?: 0).coerceAtLeast(1)
    Row(Modifier.fillMaxWidth().height(48.dp), Arrangement.spacedBy(4.dp), Alignment.Bottom) {
        days.forEachIndexed { index, seconds ->
            Box(Modifier.weight(1f).fillMaxHeight(), Alignment.BottomCenter) {
                Box(Modifier.fillMaxWidth().fillMaxHeight((seconds.toFloat() / most).coerceAtLeast(0.04f)).clip(ControlShape).background(if (index == days.lastIndex) palette.accent else palette.outline))
            }
        }
    }
}

@Composable
private fun JobsWidget() {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val state by slate.link.topics.routines.jobs.value.collectAsStateWithLifecycle()
    Card(title = "Jobs", detail = JobsSheet()) {
        val known = state ?: return@Card Hint("Waiting for the PC")
        if (known.jobs.isEmpty() && known.services.isEmpty() && known.projects.isEmpty()) return@Card Hint("Add jobs, services and projects in Slate on the PC, under Mods")
        LazyColumn(Modifier.fillMaxSize()) {
            items(known.jobs, { "job ${it.id}" }) { job ->
                StateRow(job.name, job.words(), job.running, job.state == "failed") { sheets.open(JobSheet(job.id, job.name)) }
            }
            items(known.services, { "service ${it.id}" }) { service ->
                StateRow(service.name, service.state.replaceFirstChar(Char::uppercase), service.state == "running", service.state == "missing") { sheets.open(ServiceSheet(service.id, service.name)) }
            }
            items(known.projects, { "project ${it.id}" }) { project ->
                StateRow(project.name, "Open", false, false) { slate.act("project.open") { put("id", project.id) } }
            }
        }
    }
}

@Composable
fun StateRow(name: String, words: String, lit: Boolean, troubled: Boolean, onClick: () -> Unit) {
    val palette = LocalPalette.current
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(ControlShape).clickable(onClick = onClick), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Box(Modifier.size(8.dp).clip(CircleShape).background(if (troubled) palette.danger else if (lit) palette.accent else palette.outline))
        Line(name, Modifier.weight(1f))
        Line(words, style = Type.small, color = if (troubled) palette.danger else palette.muted)
    }
}
