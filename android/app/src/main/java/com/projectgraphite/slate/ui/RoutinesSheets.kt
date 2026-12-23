package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.CommandState
import com.projectgraphite.slate.tools.span
import com.projectgraphite.slate.widgets.DayBars
import com.projectgraphite.slate.widgets.StateRow
import com.projectgraphite.slate.widgets.lasted
import com.projectgraphite.slate.widgets.tidy
import com.projectgraphite.slate.widgets.words
import kotlinx.serialization.json.put
import kotlin.math.roundToInt

@Composable
private fun Output(lines: List<String>) {
    lines.forEach { Text(it, style = Type.small.copy(fontFamily = FontFamily.Monospace)) }
}

class JobsSheet : Sheet("Jobs", wide = true) {
    override val topics = listOf("jobs")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val state by slate.link.topics.routines.jobs.value.collectAsStateWithLifecycle()
        val known = state ?: return Text("Waiting for the PC", color = palette.muted)
        if (known.jobs.isEmpty() && known.services.isEmpty() && known.projects.isEmpty()) {
            Text("Add jobs, servers, Windows services and projects in Slate on the PC, under Mods.", color = palette.muted)
        }
        if (known.jobs.isNotEmpty()) Heading("Jobs and servers")
        known.jobs.forEach { job -> StateRow(job.name, job.words(), job.running, job.state == "failed") { sheets.open(JobSheet(job.id, job.name)) } }
        if (known.services.isNotEmpty()) Heading("Windows services")
        known.services.forEach { service -> StateRow(service.name, service.state.replaceFirstChar(Char::uppercase), service.state == "running", service.state == "missing") { sheets.open(ServiceSheet(service.id, service.name)) } }
        if (known.projects.isNotEmpty()) Heading("Projects")
        known.projects.forEach { project ->
            TextButton("Open ${project.name}", Modifier.fillMaxWidth(), "folder") { slate.act("project.open") { put("id", project.id) } }
        }
    }
}

class JobSheet(private val id: String, name: String) : Sheet(name, wide = true) {
    override val topics = listOf("jobs")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val state by slate.link.topics.routines.jobs.value.collectAsStateWithLifecycle()
        val job = state?.jobs?.firstOrNull { it.id == id } ?: return Text("This job is gone", color = palette.muted)
        val send = { act: String -> slate.act(act) { put("id", id) } }
        Line(job.words(), style = Type.headline, color = if (job.state == "failed") palette.danger else palette.ink)
        if (job.running) {
            HoldButton("Hold to stop", Modifier.fillMaxWidth(), "power") { send("job.stop") }
            HoldButton("Hold to restart", Modifier.fillMaxWidth(), "refresh") { send("job.restart") }
        } else {
            TextButton("Start", Modifier.fillMaxWidth(), "play", strong = true) { send("job.start") }
        }
        if (job.web) TextButton("Open in the browser on the PC", Modifier.fillMaxWidth(), "link") { send("job.open") }
        Heading("Last lines")
        if (job.lines.isEmpty()) Text("Nothing yet", color = palette.muted)
        Output(job.lines)
    }
}

class ServiceSheet(private val id: String, name: String) : Sheet(name) {
    override val topics = listOf("jobs")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val state by slate.link.topics.routines.jobs.value.collectAsStateWithLifecycle()
        val service = state?.services?.firstOrNull { it.id == id } ?: return Text("This service is gone", color = palette.muted)
        val send = { act: String -> slate.act(act) { put("id", id) } }
        Line(service.state.replaceFirstChar(Char::uppercase), style = Type.headline)
        if (service.state == "stopped") TextButton("Start", Modifier.fillMaxWidth(), "play", strong = true) { send("winservice.start") }
        if (service.state == "running") {
            HoldButton("Hold to stop", Modifier.fillMaxWidth(), "power") { send("winservice.stop") }
            HoldButton("Hold to restart", Modifier.fillMaxWidth(), "refresh") { send("winservice.restart") }
        }
    }
}

class CommandsSheet : Sheet("Your commands", wide = true) {
    override val topics = listOf("outputs")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val outputs by slate.link.topics.routines.outputs.value.collectAsStateWithLifecycle()
        val known = outputs ?: return Text("Waiting for the PC", color = palette.muted)
        if (known.commands.isEmpty()) Text("Add a command in Slate on the PC, under Commands.", color = palette.muted)
        known.commands.forEach { command ->
            Heading(listOfNotNull(command.name, command.value?.let(::tidy), command.on?.let { if (it) "on" else "off" }).joinToString(", ") { tr(it) })
            if (command.range != null) {
                TextButton("Choose a number", Modifier.fillMaxWidth(), "dashboard") { sheets.open(RangeSheet(command.name)) }
            } else {
                Run(command)
            }
            Output(command.lines.takeLast(8))
        }
    }

    @Composable
    private fun Run(command: CommandState) {
        val slate = LocalSlate.current
        val run = { slate.act("command") { put("name", command.name) } }
        if (command.confirm) HoldButton("Hold to run", Modifier.fillMaxWidth(), "play", run)
        else TextButton(if (command.running) "Running" else "Run", Modifier.fillMaxWidth(), "play", enabled = !command.running) { run() }
    }
}

class RangeSheet(private val name: String) : Sheet(name) {
    override val topics = listOf("outputs")
    private var chosen by mutableStateOf<Int?>(null)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val outputs by slate.link.topics.routines.outputs.value.collectAsStateWithLifecycle()
        val command = outputs?.commands?.firstOrNull { it.name == name }
        val (low, high, step) = command?.range ?: return Text("This command takes no number", color = LocalPalette.current.muted)
        val width = (high - low).coerceAtLeast(1e-9)
        val percent = chosen ?: command.value?.let { ((it - low) / width * 100).roundToInt().coerceIn(0, 100) } ?: 0
        val number = (low + width * percent / 100).let { if (step > 0) low + ((it - low) / step).roundToInt() * step else it }.coerceIn(low, high)
        val shown = (number * 1_000).roundToInt() / 1_000.0
        Line(tidy(shown), style = Type.headline)
        Slide(percent, false, name, Modifier.fillMaxWidth()) { chosen = it }
        TextButton("Run with ${tidy(shown)}", Modifier.fillMaxWidth(), "play", strong = true) {
            slate.act("routine.run") {
                put("name", name)
                put("value", shown)
            }
        }
    }
}

class ProfilesSheet : Sheet("Layouts, screens and power", wide = true) {
    override val topics = listOf("profiles", "rules")
    private var layout by mutableStateOf("")
    private var screens by mutableStateOf("")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val profiles by slate.link.topics.routines.profiles.value.collectAsStateWithLifecycle()
        val known = profiles ?: return Text("Waiting for the PC", color = palette.muted)
        val send = { act: String, name: String -> slate.act(act) { put("name", name) } }
        if (known.trial != null) {
            Text("The screens changed. They go back by themselves unless you keep them.", color = palette.danger)
            TextButton("Keep these screens", Modifier.fillMaxWidth(), strong = true) { slate.act("display.keep") }
            TextButton("Go back now", Modifier.fillMaxWidth(), "back") { slate.act("display.back") }
        }
        TextButton("Focus and meeting profiles", Modifier.fillMaxWidth(), "sparkle") { sheets.open(RulesSheet()) }
        Heading("Window layouts")
        known.layouts.forEach { saved ->
            Saved(saved.name, "${saved.windows} windows", "layout", send)
        }
        Keeping(layout, "Name for where the windows are now", { layout = it }) {
            send("layout.save", layout)
            layout = ""
        }
        Heading("Screens")
        known.displays.forEach { saved ->
            Saved(saved.name, saved.screens.joinToString(", ") { tr("${it.width} x ${it.height} at ${it.hertz} Hz") }, "display", send)
        }
        Keeping(screens, "Name for the screens as they are now", { screens = it }) {
            send("display.save", screens)
            screens = ""
        }
        Heading("Power plan")
        known.plans.forEach { plan -> Choice(plan.name, plan.active, Modifier.fillMaxWidth()) { send("powerplan.set", plan.name) } }
        val desktop = known.desktop
        Heading(if (desktop == null) "Desktops" else "Desktop ${desktop.at} of ${desktop.count}")
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            listOf("previous" to "Previous", "next" to "Next", "new" to "New").forEach { (to, label) ->
                TextButton(label, Modifier.weight(1f)) { slate.act("desktop.go") { put("to", to) } }
            }
        }
        if (desktop != null && desktop.count > 1) {
            Options((1..desktop.count).toList(), desktop.at, { "$it" }) { number -> slate.act("desktop.go") { put("number", number) } }
            HoldButton("Hold to close this desktop", Modifier.fillMaxWidth(), "close") { slate.act("desktop.go") { put("to", "close") } }
        }
    }

    @Composable
    private fun Saved(name: String, about: String, family: String, send: (String, String) -> Unit) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Choice(name, null, Modifier.weight(1f), about) { send("$family.apply", name) }
            HoldButton("Hold to delete", icon = "trash") { send("$family.remove", name) }
        }
    }

    @Composable
    private fun Keeping(name: String, hint: String, onType: (String) -> Unit, onSave: () -> Unit) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            TextBox(name, hint, Modifier.weight(1f), onChange = onType)
            TextButton("Save", enabled = name.isNotBlank(), onClick = onSave)
        }
    }
}

private enum class Slides(val title: String, val start: String) { POWERPOINT("PowerPoint", "f5"), GOOGLE("Google Slides", "ctrl+f5"), PDF("PDF", "ctrl+l") }

class PresentSheet : Sheet("Presentation remote") {
    private var slides by mutableStateOf(Slides.POWERPOINT)
    private var since by mutableLongStateOf(0)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val press = { keys: String -> slate.act("keys") { put("keys", keys) } }
        Text("Keys go to the app in front on the PC.", color = LocalPalette.current.muted)
        Options(Slides.entries, slides, { it.title }) { slides = it }
        TextButton("Next slide", Modifier.fillMaxWidth(), "next", strong = true) { press("right") }
        TextButton("Previous slide", Modifier.fillMaxWidth(), "previous") { press("left") }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton("Start", Modifier.weight(1f), "play") {
                press(slides.start)
                since = System.currentTimeMillis()
            }
            TextButton("Black", Modifier.weight(1f), "moon") { press(if (slides == Slides.PDF) "." else "b") }
            TextButton("End", Modifier.weight(1f), "close") { press("esc") }
        }
        Heading("Timer")
        val now = rememberTick(1_000)
        Line(span(if (since == 0L) 0 else (now - since).coerceAtLeast(0)), style = Type.headline)
        TextButton(if (since == 0L) "Start the timer" else "Reset the timer", Modifier.fillMaxWidth(), "clock") { since = if (since == 0L) System.currentTimeMillis() else 0 }
    }
}

class ScreenTimeSheet : Sheet("Computer time") {
    override val topics = listOf("screentime")
    private var week by mutableStateOf(false)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val state by slate.link.topics.routines.screenTime.value.collectAsStateWithLifecycle()
        val known = state ?: return Text("Waiting for the PC", color = palette.muted)
        if (!known.on) Text("It is off. Turn it on in Slate on the PC, under Routines. It stays on the PC.", color = palette.muted)
        Options(listOf(false, true), week, { if (it) "Last 7 days" else "Today" }) { week = it }
        val apps = if (week) known.week else known.today
        Line(lasted(apps.sumOf { it.seconds }), style = Type.headline)
        DayBars(known.days)
        apps.forEach { app ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Line(app.app, Modifier.weight(1f))
                Line(lasted(app.seconds), style = Type.small, color = palette.muted)
            }
        }
        HoldButton("Hold to clear", Modifier.fillMaxWidth(), "trash") { slate.act("screentime.clear") }
    }
}
