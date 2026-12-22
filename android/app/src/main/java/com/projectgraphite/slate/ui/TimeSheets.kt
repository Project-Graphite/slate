package com.projectgraphite.slate.ui

import com.projectgraphite.slate.widgets.openClock
import com.projectgraphite.slate.widgets.is24Hour
import android.provider.AlarmClock
import android.Manifest
import android.app.Activity
import android.app.DatePickerDialog
import android.app.TimePickerDialog
import android.os.Build
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.newId
import com.projectgraphite.slate.tools.Alarm
import com.projectgraphite.slate.tools.Countdown
import com.projectgraphite.slate.tools.Phase
import com.projectgraphite.slate.tools.Ring
import com.projectgraphite.slate.tools.Until
import com.projectgraphite.slate.tools.change
import com.projectgraphite.slate.tools.mayBeExact
import com.projectgraphite.slate.tools.quiet
import com.projectgraphite.slate.tools.span
import com.projectgraphite.slate.tools.words
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.TextStyle
import java.util.Locale

enum class TimeTool(val title: String) { TIMERS("Timers"), POMODORO("Pomodoro"), STOPWATCH("Stopwatch"), DATES("Dates"), ALARMS("Alarms") }

fun daysLeft(day: Long, today: Long = LocalDate.now().toEpochDay()) = when (val left = day - today) {
    0L -> "Today"
    1L -> "Tomorrow"
    -1L -> "Yesterday"
    else -> if (left > 0) "In $left days" else "${-left} days ago"
}

fun alarmTime(alarm: Alarm) = String.format(Locale.ROOT, "%02d:%02d", alarm.hour, alarm.minute)

fun alarmDays(alarm: Alarm) = if (alarm.days.isEmpty()) "Once" else if (alarm.days.size == 7) "Every day" else
    alarm.days.sorted().joinToString(", ") { it.getDisplayName(TextStyle.SHORT, Locale.getDefault()) }

class TimeSheet(start: TimeTool = TimeTool.TIMERS) : Sheet("Time") {
    private var tool by mutableStateOf(start)

    @Composable
    override fun ColumnScope.Content() {
        Options(TimeTool.entries, tool, { it.title }) { tool = it }
        when (tool) {
            TimeTool.TIMERS -> Timers()
            TimeTool.POMODORO -> PomodoroContent()
            TimeTool.STOPWATCH -> StopwatchContent()
            TimeTool.DATES -> Dates()
            TimeTool.ALARMS -> Alarms()
        }
    }
}

@Composable
private fun Timers() {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val board by slate.store.board.collectAsStateWithLifecycle()
    val now = rememberTick(1_000)
    val tiles = board.tiles.associateBy { it.id }
    board.tools.timers.forEach { timer ->
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            val name = timer.name.ifEmpty { tiles[timer.id]?.name?.ifEmpty { null } ?: "Timer" }
            TextButton("$name  ${span(timer.remaining(maxOf(now, System.currentTimeMillis())) + 999)}", Modifier.weight(1f)) { sheets.open(TimerSheet(timer.id)) }
            if (timer.running) GlyphButton("pause", "Pause $name") { slate.change { it.with(timer.pause(System.currentTimeMillis())) } }
            else GlyphButton("play", "Start $name") { slate.change { it.with(timer.start(System.currentTimeMillis())) } }
            GlyphButton("refresh", "Reset $name", enabled = !timer.idle) { slate.change { it.with(timer.reset()) } }
        }
    }
    TextButton("Add a timer", Modifier.fillMaxWidth(), "plus") {
        val added = Countdown(newId(), "Timer ${board.tools.timers.size + 1}", 5 * 60_000L)
        slate.change { it.with(added) }
        sheets.open(TimerSheet(added.id))
    }
}

class TimerSheet(private val id: String) : Sheet("Timer") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val timer = board.tools.timers.firstOrNull { it.id == id } ?: return
        val set = { edit: Countdown -> slate.change { it.with(edit) } }
        TextBox(timer.name, "Name") { set(timer.copy(name = it)) }
        Heading("Length")
        var minutes by remember { mutableStateOf("${timer.millis / 60_000}") }
        var seconds by remember { mutableStateOf("${timer.millis / 1_000 % 60}") }
        val length = { m: String, s: String ->
            val millis = ((m.toLongOrNull() ?: 0) * 60 + (s.toLongOrNull() ?: 0)) * 1_000
            if (millis > 0) set(timer.copy(millis = millis, endsAt = 0, left = 0))
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextBox(minutes, "Minutes", Modifier.weight(1f), keyboard = KeyboardType.Number) {
                minutes = it.filter(Char::isDigit).take(4)
                length(minutes, seconds)
            }
            TextBox(seconds, "Seconds", Modifier.weight(1f), keyboard = KeyboardType.Number) {
                seconds = it.filter(Char::isDigit).take(2)
                length(minutes, seconds)
            }
        }
        Heading("When it ends, the tablet")
        Options(listOf(true, false), timer.sound, { if (it) "Sounds" else "Stays quiet" }) { set(timer.copy(sound = it)) }
        Heading("The PC")
        Options(listOf(false, true), timer.tell, { if (it) "Shows a notice" else "Shows nothing" }) { set(timer.copy(tell = it)) }
        Heading("And then")
        TextButton(timer.then?.words() ?: "Do nothing more", Modifier.fillMaxWidth()) { sheets.open(ActionSheet { _, _, action -> set(timer.copy(then = action)) }) }
        if (timer.then != null) TextButton("Do nothing more", Modifier.fillMaxWidth(), "close") { set(timer.copy(then = null)) }
        HoldButton("Hold to delete", Modifier.fillMaxWidth(), "trash") {
            slate.change { it.copy(timers = it.timers - timer) }
            sheets.back()
        }
    }
}

@Composable
private fun PomodoroContent() {
    val slate = LocalSlate.current
    val board by slate.store.board.collectAsStateWithLifecycle()
    val session = board.tools.pomodoro
    val now = maxOf(rememberTick(1_000), System.currentTimeMillis())
    Figure(span(session.remaining(now) + 999), Modifier.fillMaxWidth().height(110.dp))
    Text(
        if (session.phase == Phase.WORK) "${session.phase.title}, round ${session.round} of ${session.rounds}" else session.phase.title,
        color = LocalPalette.current.muted,
    )
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        TextButton(if (session.running) "Pause" else "Start", Modifier.weight(1f), if (session.running) "pause" else "play", strong = true) {
            slate.change { it.copy(pomodoro = if (session.running) session.halt(System.currentTimeMillis()) else session.start(System.currentTimeMillis())) }
        }
        TextButton("Skip", Modifier.weight(1f), "next") {
            slate.change { tools ->
                val next = session.next(System.currentTimeMillis())
                tools.copy(pomodoro = if (session.running) next else next.halt(System.currentTimeMillis()))
            }
        }
        TextButton("Reset", Modifier.weight(1f), "refresh", enabled = !session.idle || session.phase != Phase.WORK || session.round > 1 || session.step > 0) { slate.change { it.copy(pomodoro = session.reset()) } }
    }
    val set = { edit: com.projectgraphite.slate.tools.Pomodoro -> slate.change { it.copy(pomodoro = edit) } }
    Heading("Your own sequence, used instead of the lengths below")
    TextBox(session.sequence, "25 focus, 5 break, 25, 15 long") { typed -> set(session.copy(sequence = typed, step = 0).reset()) }
    Heading("Focus")
    Options(listOf(15, 25, 45, 50, 90), session.work, { "$it min" }) { set(session.copy(work = it)) }
    Heading("Short break")
    Options(listOf(3, 5, 10), session.pause, { "$it min" }) { set(session.copy(pause = it)) }
    Heading("Long break")
    Options(listOf(10, 15, 20, 30), session.rest, { "$it min" }) { set(session.copy(rest = it)) }
    Heading("Rounds before the long break")
    Options(listOf(2, 3, 4, 6), session.rounds, { "$it" }) { set(session.copy(rounds = it)) }
}

private fun precise(millis: Long) = "${span(millis)}.${millis / 100 % 10}"

@Composable
private fun StopwatchContent() {
    val slate = LocalSlate.current
    val board by slate.store.board.collectAsStateWithLifecycle()
    val watch = board.tools.stopwatch
    val tick = if (watch.running) rememberTick(100) else 0L
    val now = maxOf(tick, System.currentTimeMillis())
    Figure(precise(watch.total(now)), Modifier.fillMaxWidth().height(110.dp))
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        TextButton(if (watch.running) "Stop" else "Start", Modifier.weight(1f), if (watch.running) "pause" else "play", strong = true) {
            slate.change { it.copy(stopwatch = if (watch.running) watch.stop(System.currentTimeMillis()) else watch.start(System.currentTimeMillis())) }
        }
        TextButton("Lap", Modifier.weight(1f), "plus", enabled = watch.running) { slate.change { it.copy(stopwatch = watch.lap(System.currentTimeMillis())) } }
        TextButton("Reset", Modifier.weight(1f), "refresh", enabled = !watch.running && watch.before > 0) { slate.change { it.copy(stopwatch = com.projectgraphite.slate.tools.Stopwatch()) } }
    }
    watch.laps.indices.reversed().forEach { index ->
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            Line("Lap ${index + 1}", color = LocalPalette.current.muted)
            Line("+${precise(watch.laps[index] - watch.laps.getOrElse(index - 1) { 0L })}", color = LocalPalette.current.muted)
            Line(precise(watch.laps[index]))
        }
    }
}

@Composable
private fun Dates() {
    val slate = LocalSlate.current
    val context = LocalContext.current
    val board by slate.store.board.collectAsStateWithLifecycle()
    var name by remember { mutableStateOf("") }
    board.tools.dates.sortedBy { it.day }.forEach { date ->
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Line(date.name)
                Line("${daysLeft(date.day)}, ${DateTimeFormatter.ofPattern("d MMMM yyyy").format(LocalDate.ofEpochDay(date.day))}", style = Type.small, color = LocalPalette.current.muted)
            }
            GlyphButton("trash", "Remove ${date.name}") { slate.change { it.copy(dates = it.dates - date) } }
        }
    }
    Heading("Add a date")
    TextBox(name, "What is it") { name = it }
    TextButton("Choose the day", Modifier.fillMaxWidth(), "calendar", enabled = name.isNotBlank()) {
        val today = LocalDate.now()
        DatePickerDialog(context, { _, year, month, day ->
            val added = Until(newId(), name.trim(), LocalDate.of(year, month + 1, day).toEpochDay())
            slate.change { it.copy(dates = it.dates + added) }
            name = ""
        }, today.year, today.monthValue - 1, today.dayOfMonth).show()
    }
}

@Composable
private fun Alarms() {
    val slate = LocalSlate.current
    val context = LocalContext.current
    val sheets = LocalSheets.current
    val board by slate.store.board.collectAsStateWithLifecycle()
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (!granted) slate.notify("Alarms cannot show without notifications. Allow them in Android settings", false)
    }
    LaunchedEffect(Unit) { if (Build.VERSION.SDK_INT >= 33) ask.launch(Manifest.permission.POST_NOTIFICATIONS) }
    val full = LocalUnits.current.is24Hour(context)
    if (!context.mayBeExact()) Text("Android does not let Slate ring on time. Allow alarms and reminders for Slate in Android settings.", color = LocalPalette.current.danger)
    TextButton("Open the tablet's clock app", Modifier.fillMaxWidth(), "clock") { slate.openClock(context, AlarmClock.ACTION_SHOW_ALARMS) }
    TextButton("Add an alarm in the clock app", Modifier.fillMaxWidth(), "plus") { slate.openClock(context, AlarmClock.ACTION_SET_ALARM) }
    board.tools.alarms.sortedBy { it.hour * 60 + it.minute }.forEach { alarm ->
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            TextButton("${alarmTime(alarm)}  ${alarm.name.ifEmpty { alarmDays(alarm) }}", Modifier.weight(1f)) { sheets.open(AlarmSheet(alarm.id)) }
            Choice(if (alarm.on) "On" else "Off", alarm.on) { slate.change { it.with(alarm.copy(at = if (alarm.on) 0 else alarm.after(System.currentTimeMillis(), ZoneId.systemDefault()))) } }
        }
    }
    TextButton("Add an alarm", Modifier.fillMaxWidth(), "plus") {
        pickTime(context, full, 7, 0) { hour, minute ->
            val added = Alarm(newId(), hour, minute)
            slate.change { it.with(added.copy(at = added.after(System.currentTimeMillis(), ZoneId.systemDefault()))) }
        }
    }
}

private fun pickTime(context: android.content.Context, full: Boolean, hour: Int, minute: Int, onPick: (Int, Int) -> Unit) =
    TimePickerDialog(context, { _, h, m -> onPick(h, m) }, hour, minute, full).show()

class AlarmSheet(private val id: String) : Sheet("Alarm") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val context = LocalContext.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val alarm = board.tools.alarms.firstOrNull { it.id == id } ?: return
        val set = { edit: Alarm -> slate.change { it.with(edit.copy(at = edit.after(System.currentTimeMillis(), ZoneId.systemDefault()))) } }
        val full = LocalUnits.current.is24Hour(context)
        TextButton(alarmTime(alarm), Modifier.fillMaxWidth(), "bell") { pickTime(context, full, alarm.hour, alarm.minute) { hour, minute -> set(alarm.copy(hour = hour, minute = minute)) } }
        TextBox(alarm.name, "Name") { name -> slate.change { it.with(alarm.copy(name = name)) } }
        Heading("Repeats on")
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp)) {
            DayOfWeek.entries.forEach { day ->
                Choice(day.getDisplayName(TextStyle.SHORT, Locale.getDefault()), day in alarm.days, Modifier.weight(1f)) {
                    set(alarm.copy(days = if (day in alarm.days) alarm.days - day else alarm.days + day))
                }
            }
        }
        HoldButton("Hold to delete", Modifier.fillMaxWidth(), "trash") {
            slate.change { it.copy(alarms = it.alarms - alarm) }
            sheets.back()
        }
    }
}

class RingSheet(private val ring: Ring) : Sheet(ring.title) {
    @Composable
    override fun ColumnScope.Content() {
        val context = LocalContext.current
        val sheets = LocalSheets.current
        val activity = LocalActivity.current
        LaunchedEffect(activity) { activity?.wake(true) }
        Figure(ring.text, Modifier.fillMaxWidth().height(110.dp))
        TextButton("Stop", Modifier.fillMaxWidth(), "close", strong = true) {
            context.quiet(ring.title)
            activity?.wake(false)
            sheets.back()
        }
    }
}

private fun Activity.wake(on: Boolean) {
    if (Build.VERSION.SDK_INT >= 27) {
        setShowWhenLocked(on)
        setTurnScreenOn(on)
    }
}

