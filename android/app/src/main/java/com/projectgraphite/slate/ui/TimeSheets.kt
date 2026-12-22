package com.projectgraphite.slate.ui

import com.projectgraphite.slate.widgets.is24Hour
import android.app.Activity
import android.app.DatePickerDialog
import android.app.TimePickerDialog
import android.os.Build
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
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
import com.projectgraphite.slate.tools.Phase
import com.projectgraphite.slate.tools.Ring
import com.projectgraphite.slate.tools.Until
import com.projectgraphite.slate.tools.span
import com.projectgraphite.slate.tools.words
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.link.Clocks
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.tools.Alarm
import com.projectgraphite.slate.tools.Pomodoro
import com.projectgraphite.slate.tools.Stopwatch
import com.projectgraphite.slate.tools.runs
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.add
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import java.time.DayOfWeek
import java.time.LocalDate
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
        PcAway()
        val kept = clocks() ?: return Line("Waiting for the PC", color = LocalPalette.current.muted)
        when (tool) {
            TimeTool.TIMERS -> Timers(kept)
            TimeTool.POMODORO -> PomodoroContent(kept.pomodoro)
            TimeTool.STOPWATCH -> StopwatchContent(kept.stopwatch)
            TimeTool.DATES -> Dates(kept.dates)
            TimeTool.ALARMS -> Alarms(kept)
        }
    }
}

private fun Slate.on(id: String, action: String) = pad(action) { put("id", id) }

@Composable
private fun Timers(kept: Clocks) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val board by slate.store.board.collectAsStateWithLifecycle()
    val now = rememberPcNow(1_000)
    val tiles = board.tiles.associateBy { it.id }
    kept.timers.forEach { timer ->
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            val name = timer.name.ifEmpty { tiles[timer.id]?.name?.ifEmpty { null } ?: "Timer" }
            TextButton("$name  ${span(timer.remaining(now) + 999)}", Modifier.weight(1f)) { sheets.open(TimerSheet(timer.id)) }
            if (timer.running) GlyphButton("pause", "Pause $name") { slate.on(timer.id, "timer.pause") }
            else GlyphButton("play", "Start $name") { slate.on(timer.id, "timer.start") }
            GlyphButton("refresh", "Reset $name", enabled = !timer.idle) { slate.on(timer.id, "timer.reset") }
        }
    }
    TextButton("Add a timer", Modifier.fillMaxWidth(), "plus") {
        val id = newId()
        slate.pad("timer.save") {
            put("id", id)
            put("name", "Timer ${kept.timers.size + 1}")
            put("millis", 5 * 60_000L)
        }
        sheets.open(TimerSheet(id))
    }
}

class TimerSheet(private val id: String) : Sheet("Timer") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        PcAway()
        val timer = clocks()?.timers?.firstOrNull { it.id == id } ?: return
        val save = { build: JsonObjectBuilder.() -> Unit ->
            slate.pad("timer.save") {
                put("id", id)
                build()
            }
        }
        val then = { action: KeyAction? ->
            save {
                put("then", action?.let { wire.encodeToJsonElement(KeyAction.serializer(), it) } ?: JsonNull)
                put("run", action?.runs()?.let(::JsonArray) ?: JsonNull)
            }
        }
        SavedText(timer.name, "Name") { save { put("name", it) } }
        Heading("Length")
        var minutes by remember { mutableStateOf("${timer.millis / 60_000}") }
        var seconds by remember { mutableStateOf("${timer.millis / 1_000 % 60}") }
        val length = { m: String, s: String ->
            val millis = ((m.toLongOrNull() ?: 0) * 60 + (s.toLongOrNull() ?: 0)) * 1_000
            if (millis > 0) save { put("millis", millis) }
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
        Heading("When it ends")
        Options(listOf(true, false), timer.sound, { if (it) "Sounds" else "Stays quiet" }) { save { put("sound", it) } }
        Heading("And then")
        TextButton(timer.then?.words() ?: "Do nothing more", Modifier.fillMaxWidth()) {
            sheets.open(ActionSheet { _, _, action ->
                if (action != null && action.runs() == null && action !is KeyAction.Folder && action !is KeyAction.Tool) slate.notify("That cannot run when a timer ends", false)
                else then(action)
            })
        }
        if (timer.then != null) TextButton("Do nothing more", Modifier.fillMaxWidth(), "close") { then(null) }
        HoldButton("Hold to delete", Modifier.fillMaxWidth(), "trash") {
            slate.on(id, "timer.remove")
            sheets.back()
        }
    }
}

@Composable
private fun PomodoroContent(session: Pomodoro) {
    val slate = LocalSlate.current
    val now = rememberPcNow(1_000)
    Figure(span(session.remaining(now) + 999), Modifier.fillMaxWidth().height(110.dp))
    Text(
        if (session.phase == Phase.WORK) "${session.title}, round ${session.round} of ${session.rounds}" else session.title,
        color = LocalPalette.current.muted,
    )
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        TextButton(if (session.running) "Pause" else "Start", Modifier.weight(1f), if (session.running) "pause" else "play", strong = true) { slate.pad("pomodoro.toggle") }
        TextButton("Skip", Modifier.weight(1f), "next") { slate.pad("pomodoro.skip") }
        TextButton("Reset", Modifier.weight(1f), "refresh", enabled = !session.idle || session.phase != Phase.WORK || session.round > 1 || session.step > 0) { slate.pad("pomodoro.reset") }
    }
    val set = { key: String, value: Int -> slate.pad("pomodoro.set") { put(key, value) } }
    Heading("Your own sequence, used instead of the lengths below")
    SavedText(session.sequence, "25 focus, 5 break, 25, 15 long") { typed -> slate.pad("pomodoro.set") { put("sequence", typed) } }
    Heading("Focus")
    Options(listOf(15, 25, 45, 50, 90), session.work, { "$it min" }) { set("work", it) }
    Heading("Short break")
    Options(listOf(3, 5, 10), session.pause, { "$it min" }) { set("pause", it) }
    Heading("Long break")
    Options(listOf(10, 15, 20, 30), session.rest, { "$it min" }) { set("rest", it) }
    Heading("Rounds before the long break")
    Options(listOf(2, 3, 4, 6), session.rounds, { "$it" }) { set("rounds", it) }
}

private fun precise(millis: Long) = "${span(millis)}.${millis / 100 % 10}"

@Composable
private fun StopwatchContent(watch: Stopwatch) {
    val slate = LocalSlate.current
    val now = rememberPcNow(if (watch.running) 100 else 60_000)
    Figure(precise(watch.total(now)), Modifier.fillMaxWidth().height(110.dp))
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        TextButton(if (watch.running) "Stop" else "Start", Modifier.weight(1f), if (watch.running) "pause" else "play", strong = true) { slate.pad("stopwatch.toggle") }
        TextButton("Lap", Modifier.weight(1f), "plus", enabled = watch.running) { slate.pad("stopwatch.lap") }
        TextButton("Reset", Modifier.weight(1f), "refresh", enabled = !watch.running && watch.before > 0) { slate.pad("stopwatch.reset") }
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
private fun Dates(dates: List<Until>) {
    val slate = LocalSlate.current
    val context = LocalContext.current
    var name by remember { mutableStateOf("") }
    dates.sortedBy { it.day }.forEach { date ->
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Line(date.name)
                Line("${daysLeft(date.day)}, ${DateTimeFormatter.ofPattern("d MMMM yyyy").format(LocalDate.ofEpochDay(date.day))}", style = Type.small, color = LocalPalette.current.muted)
            }
            GlyphButton("trash", "Remove ${date.name}") { slate.on(date.id, "date.remove") }
        }
    }
    Heading("Add a date")
    TextBox(name, "What is it") { name = it }
    TextButton("Choose the day", Modifier.fillMaxWidth(), "calendar", enabled = name.isNotBlank()) {
        val today = LocalDate.now()
        DatePickerDialog(context, { _, year, month, day ->
            val added = name.trim()
            slate.pad("date.save") {
                put("name", added)
                put("day", LocalDate.of(year, month + 1, day).toEpochDay())
            }
            name = ""
        }, today.year, today.monthValue - 1, today.dayOfMonth).show()
    }
}

@Composable
private fun Alarms(kept: Clocks) {
    val slate = LocalSlate.current
    val context = LocalContext.current
    val sheets = LocalSheets.current
    val full = LocalUnits.current.is24Hour(context)
    kept.alarms.sortedBy { it.hour * 60 + it.minute }.forEach { alarm ->
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            TextButton("${alarmTime(alarm)}  ${alarm.name.ifEmpty { alarmDays(alarm) }}", Modifier.weight(1f)) { sheets.open(AlarmSheet(alarm.id)) }
            Choice(if (alarm.on) "On" else "Off", alarm.on) {
                slate.pad("alarm.on") {
                    put("id", alarm.id)
                    put("on", !alarm.on)
                }
            }
        }
    }
    TextButton("Add an alarm", Modifier.fillMaxWidth(), "plus") {
        pickTime(context, full, 7, 0) { hour, minute ->
            slate.pad("alarm.save") {
                put("hour", hour)
                put("minute", minute)
            }
        }
    }
    Heading("Wake this PC for alarms")
    Options(listOf(false, true), kept.wake, { if (it) "Yes" else "No" }) { wake -> slate.pad("alarm.wake") { put("on", wake) } }
    kept.wakeProblem?.let { Text(it, color = LocalPalette.current.danger) }
    if (kept.missed.isNotEmpty()) Heading("Missed")
    kept.missed.asReversed().forEach { ring ->
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Line("${ring.title}. ${ring.text}", Modifier.weight(1f))
            GlyphButton("close", "Clear ${ring.title}") { slate.on(ring.id, "ring.stop") }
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
        PcAway()
        val alarm = clocks()?.alarms?.firstOrNull { it.id == id } ?: return
        val save = { build: JsonObjectBuilder.() -> Unit ->
            slate.pad("alarm.save") {
                put("id", id)
                build()
            }
        }
        val full = LocalUnits.current.is24Hour(context)
        TextButton(alarmTime(alarm), Modifier.fillMaxWidth(), "bell") {
            pickTime(context, full, alarm.hour, alarm.minute) { hour, minute ->
                save {
                    put("hour", hour)
                    put("minute", minute)
                }
            }
        }
        SavedText(alarm.name, "Name") { save { put("name", it) } }
        Heading("Repeats on")
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp)) {
            DayOfWeek.entries.forEach { day ->
                Choice(day.getDisplayName(TextStyle.SHORT, Locale.getDefault()), day in alarm.days, Modifier.weight(1f)) {
                    val days = if (day in alarm.days) alarm.days - day else alarm.days + day
                    save { putJsonArray("days") { days.forEach { add(it.name) } } }
                }
            }
        }
        HoldButton("Hold to delete", Modifier.fillMaxWidth(), "trash") {
            slate.on(id, "alarm.remove")
            sheets.back()
        }
    }
}

class RingSheet(private val ring: Ring) : Sheet(ring.title) {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val activity = LocalActivity.current
        val ringing = clocks()?.ringing.orEmpty().any { it.id == ring.id }
        val close = {
            slate.hush(ring.id)
            activity?.wake(false)
            sheets.back()
        }
        LaunchedEffect(activity) { activity?.wake(true) }
        LaunchedEffect(ringing) { if (!ringing) close() }
        Figure(ring.text, Modifier.fillMaxWidth().height(110.dp))
        TextButton("Stop", Modifier.fillMaxWidth(), "close", strong = true) {
            slate.on(ring.id, "ring.stop")
            close()
        }
        if (ring.from == "alarm") TextButton("Snooze for 10 minutes", Modifier.fillMaxWidth(), "moon") {
            slate.on(ring.id, "ring.snooze")
            close()
        }
        if (ring.from == "timer") TextButton("Start again", Modifier.fillMaxWidth(), "refresh") {
            slate.on(ring.id, "ring.again")
            close()
        }
    }
}

private fun Activity.wake(on: Boolean) {
    if (Build.VERSION.SDK_INT >= 27) {
        setShowWhenLocked(on)
        setTurnScreenOn(on)
    }
}
