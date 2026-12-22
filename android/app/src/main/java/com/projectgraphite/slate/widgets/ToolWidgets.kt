package com.projectgraphite.slate.widgets

import java.time.format.DateTimeFormatter
import java.time.ZoneId
import java.time.Instant
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.MeetingSheet
import com.projectgraphite.slate.tools.Stopwatch
import com.projectgraphite.slate.tools.Alarm
import com.projectgraphite.slate.board.TIMER_PRESETS
import com.projectgraphite.slate.board.NOTE_SIZE
import com.projectgraphite.slate.board.NOTE_ALIGN
import com.projectgraphite.slate.Slate
import androidx.compose.ui.unit.sp
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.graphics.Color
import androidx.compose.runtime.remember
import androidx.compose.foundation.horizontalScroll
import android.provider.AlarmClock
import android.content.Intent
import android.content.Context
import android.content.ActivityNotFoundException
import android.app.AlarmManager
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.TIMER_SHOWS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.tools.Countdown
import com.projectgraphite.slate.tools.change
import com.projectgraphite.slate.tools.span
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Figure
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.NotesSheet
import com.projectgraphite.slate.ui.SHOWN_NOTE
import com.projectgraphite.slate.ui.TimeSheet
import com.projectgraphite.slate.ui.TimeTool
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.alarmDays
import com.projectgraphite.slate.ui.daysLeft
import com.projectgraphite.slate.ui.rememberTick
import java.time.LocalDate

@Composable
private fun rememberNow(running: Boolean): Long {
    val tick = rememberTick(if (running) 250 else 60_000)
    return maxOf(tick, System.currentTimeMillis())
}

@Composable
fun TimerWidget(tile: Tile) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val board by slate.store.board.collectAsStateWithLifecycle()
    val tools = board.tools
    when (tile[TIMER_SHOWS]) {
        "pomodoro" -> Card(title = "Pomodoro", detail = TimeSheet(TimeTool.POMODORO)) {
            val session = tools.pomodoro
            val now = rememberNow(session.running)
            Counter(span(session.remaining(now) + 999), session.remaining(now).toFloat() / session.length(), session.phase.title, session.running, !session.idle, {
                slate.change { it.copy(pomodoro = if (session.running) session.halt(System.currentTimeMillis()) else session.start(System.currentTimeMillis())) }
            }) { slate.change { it.copy(pomodoro = session.reset()) } }
        }
        "stopwatch" -> Card(title = "Stopwatch", detail = TimeSheet(TimeTool.STOPWATCH)) {
            val watch = tools.stopwatch
            val now = rememberNow(watch.running)
            Counter(span(watch.total(now)), null, watch.laps.takeIf { it.isNotEmpty() }?.let { "Lap ${it.size + 1}" }, watch.running, !watch.running && watch.before > 0, {
                slate.change { it.copy(stopwatch = if (watch.running) watch.stop(System.currentTimeMillis()) else watch.start(System.currentTimeMillis())) }
            }) { slate.change { it.copy(stopwatch = com.projectgraphite.slate.tools.Stopwatch()) } }
        }
        "date" -> Card(title = "Days until", detail = TimeSheet(TimeTool.DATES)) {
            val today = LocalDate.now().toEpochDay()
            val next = tools.dates.filter { it.day >= today }.minByOrNull { it.day }
            if (next == null) Hint("Tap to add a date")
            else Column(Modifier.fillMaxSize()) {
                Figure("${next.day - today}", Modifier.weight(1f).fillMaxWidth(), "days")
                Line(next.name)
                Line(daysLeft(next.day), style = Type.small, color = palette.muted)
            }
        }
        "alarm" -> Card(title = "Alarm", detail = TimeSheet(TimeTool.ALARMS)) { NextAlarm(tools.alarms) }
        "meeting" -> Card(title = "Meeting", detail = MeetingSheet(tile.id)) {
            val watch = tools.desk.meetings[tile.id] ?: Stopwatch()
            val now = rememberNow(watch.running)
            val length = tile.minutes * 60_000L
            val left = length - watch.total(now)
            val set = { edit: Stopwatch -> slate.change { it.copy(desk = it.desk.copy(meetings = it.desk.meetings + (tile.id to edit))) } }
            Counter(
                if (left >= 0) span(left + 999) else "+${span(-left)}",
                (left.toFloat() / length).coerceAtLeast(0f),
                if (left >= 0) null else "Over time",
                watch.running,
                watch.total(now) > 0,
                { set(if (watch.running) watch.stop(System.currentTimeMillis()) else watch.start(System.currentTimeMillis())) },
                if (left >= 0) palette.ink else palette.danger,
            ) { set(Stopwatch()) }
        }
        else -> Card(title = "Timer", detail = TimeSheet(TimeTool.TIMERS)) {
            val timer = tools.timers.firstOrNull { it.id == tile.id } ?: Countdown(tile.id, millis = tile.minutes * 60_000L)
            val now = rememberNow(timer.running)
            val presets = tile[TIMER_PRESETS].split(',').mapNotNull { it.trim().toIntOrNull()?.takeIf { minutes -> minutes in 1..1_440 } }
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(6.dp)) {
                if (timer.idle && presets.isNotEmpty()) Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), Arrangement.spacedBy(6.dp)) {
                    presets.forEach { minutes -> TextButton("$minutes") { slate.change { it.with(Countdown(tile.id, timer.name, minutes * 60_000L).start(System.currentTimeMillis())) } } }
                }
                Box(Modifier.weight(1f)) {
                    Counter(span(timer.remaining(now) + 999), timer.remaining(now).toFloat() / timer.millis, null, timer.running, !timer.idle, {
                        slate.change { it.with(if (timer.running) timer.pause(System.currentTimeMillis()) else timer.start(System.currentTimeMillis())) }
                    }) { slate.change { it.with(timer.reset()) } }
                }
            }
        }
    }
}

@Composable
private fun Counter(text: String, share: Float?, note: String?, running: Boolean, resettable: Boolean, onRun: () -> Unit, color: Color = LocalPalette.current.ink, onReset: () -> Unit) =
    Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
        Figure(text, Modifier.weight(1f).fillMaxWidth(), color = color)
        if (note != null) Line(note, style = Type.small, color = LocalPalette.current.muted)
        if (share != null) Bar(share, Modifier.fillMaxWidth().height(4.dp))
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            GlyphButton(if (running) "pause" else "play", if (running) "Pause" else "Start", onClick = onRun)
            GlyphButton("refresh", "Reset", enabled = resettable, onClick = onReset)
        }
    }

fun Slate.openClock(context: Context, action: String) {
    if (store.board.value.preferences.kiosk) return notify("This tablet is locked to Slate. Turn off Lock to Slate to open the clock app", false)
    try {
        context.startActivity(Intent(action).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    } catch (_: ActivityNotFoundException) {
        notify("No clock app answers that on this tablet", false)
    }
}

@Composable
private fun NextAlarm(own: List<Alarm>) {
    val slate = LocalSlate.current
    val context = LocalContext.current
    val palette = LocalPalette.current
    val tick = rememberTick(60_000)
    val system = remember(tick, own) { context.getSystemService(AlarmManager::class.java).nextAlarmClock }
    val mine = own.filter { it.on }.minByOrNull { it.at }
    val tablet = system?.takeIf { it.showIntent?.creatorPackage != context.packageName }?.triggerTime
    val next = listOfNotNull(tablet, mine?.at).minOrNull()
    Column(Modifier.fillMaxSize()) {
        if (next == null) Box(Modifier.weight(1f)) { Hint("No alarm is on") }
        else {
            val at = Instant.ofEpochMilli(next).atZone(ZoneId.systemDefault())
            Figure(clockFormat().format(at), Modifier.weight(1f).fillMaxWidth().clickable(onClickLabel = "Open the clock app") { slate.openClock(context, AlarmClock.ACTION_SHOW_ALARMS) })
            Line(
                if (mine != null && mine.at == next) mine.name.ifEmpty { alarmDays(mine) } else DateTimeFormatter.ofPattern("EEEE").format(at) + ", tablet clock",
                color = palette.muted,
            )
        }
        GlyphButton("plus", "Add an alarm in the clock app", Modifier.align(Alignment.End)) { slate.openClock(context, AlarmClock.ACTION_SET_ALARM) }
    }
}

@Composable
fun NoteWidget(tile: Tile) {
    val palette = LocalPalette.current
    val slate = LocalSlate.current
    val board by slate.store.board.collectAsStateWithLifecycle()
    val today = LocalDate.now().toEpochDay()
    rememberTick(60_000)
    val note = board.tools.notes.firstOrNull { it.id == tile.options[SHOWN_NOTE] }?.on(today)
    val style = Type.body.copy(fontSize = tile[NOTE_SIZE].toInt().sp, lineHeight = (tile[NOTE_SIZE].toInt() + 6).sp, textAlign = when (tile[NOTE_ALIGN]) {
        "center" -> TextAlign.Center
        "end" -> TextAlign.End
        else -> TextAlign.Start
    })
    Card(
        title = note?.name ?: "Note",
        detail = NotesSheet(tile.id),
        corner = if (note?.checklist == true) ({ Line("${note.items.count { it.done }} / ${note.items.size}", style = Type.small, color = palette.muted) }) else null,
    ) {
        if (note?.checklist == true) {
            if (note.items.isEmpty()) Hint("Tap to add items")
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
                note.items.forEach { item ->
                    Row(
                        Modifier.fillMaxWidth().height(48.dp).clickable {
                            slate.change { tools -> tools.with(note.copy(items = note.items.map { if (it.id == item.id) it.copy(done = !it.done) else it }, day = today)) }
                        },
                        Arrangement.spacedBy(10.dp),
                        Alignment.CenterVertically,
                    ) {
                        Glyph(if (item.done) "check" else "record", tint = if (item.done) palette.muted else palette.ink, size = 20.dp)
                        Text(
                            item.text,
                            color = if (item.done) palette.muted else palette.ink,
                            style = style.copy(textDecoration = if (item.done) TextDecoration.LineThrough else TextDecoration.None),
                            modifier = Modifier.weight(1f),
                            maxLines = 1,
                        )
                    }
                }
            }
        } else {
            val text = note?.text ?: tile.text
            BasicTextField(
                text,
                { typed ->
                    if (note == null) slate.store.changeTile(tile.id) { it.copy(text = typed) }
                    else slate.change { it.with(note.copy(text = typed)) }
                },
                Modifier.fillMaxWidth().fillMaxHeight(),
                textStyle = style.copy(color = palette.ink),
                cursorBrush = SolidColor(palette.ink),
                decorationBox = { field ->
                    Box {
                        if (text.isEmpty()) Text("Write a note", Modifier.fillMaxWidth(), color = palette.muted, style = style)
                        field()
                    }
                },
            )
        }
    }
}
