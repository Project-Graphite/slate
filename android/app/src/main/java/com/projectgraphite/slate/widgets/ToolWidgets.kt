package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.expecting
import com.projectgraphite.slate.link.LinkState
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.runtime.DisposableEffect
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
import androidx.compose.ui.graphics.Color
import androidx.compose.runtime.remember
import androidx.compose.foundation.horizontalScroll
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
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.TIMER_SHOWS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.tools.Countdown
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
import java.time.LocalDate
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.projectgraphite.slate.link.Clocks
import com.projectgraphite.slate.ui.PcAway
import com.projectgraphite.slate.ui.Sheet
import com.projectgraphite.slate.ui.clocks
import com.projectgraphite.slate.ui.pcData
import com.projectgraphite.slate.ui.rememberPcNow
import kotlinx.coroutines.delay
import kotlinx.serialization.json.put

@Composable
fun TimerWidget(tile: Tile) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val kept = clocks()
    val on = { id: String, action: String -> slate.pad(action) { put("id", id) } }
    val timed = @Composable { title: String, detail: Sheet, content: @Composable (Clocks) -> Unit ->
        Card(title = title, detail = detail) {
            if (kept == null) Hint("Waiting for the PC")
            else Column(Modifier.fillMaxSize()) {
                Box(Modifier.weight(1f)) { content(kept) }
                PcAway()
            }
        }
    }
    when (tile[TIMER_SHOWS]) {
        "pomodoro" -> timed("Pomodoro", TimeSheet(TimeTool.POMODORO)) {
            val session = it.pomodoro
            val now = rememberPcNow(if (session.running) 250 else 60_000)
            Counter(span(session.remaining(now) + 999), session.remaining(now).toFloat() / session.length, session.title, session.running, !session.idle, { _ -> slate.pad("pomodoro.toggle") }) { slate.pad("pomodoro.reset") }
        }
        "stopwatch" -> timed("Stopwatch", TimeSheet(TimeTool.STOPWATCH)) {
            val watch = it.stopwatch
            val now = rememberPcNow(if (watch.running) 250 else 60_000)
            Counter(span(watch.total(now)), null, watch.laps.takeIf { laps -> laps.isNotEmpty() }?.let { laps -> "Lap ${laps.size + 1}" }, watch.running, !watch.running && watch.before > 0, { _ -> slate.pad("stopwatch.toggle") }) { slate.pad("stopwatch.reset") }
        }
        "date" -> timed("Days until", TimeSheet(TimeTool.DATES)) {
            val today = LocalDate.now().toEpochDay()
            val next = it.dates.filter { date -> date.day >= today }.minByOrNull { date -> date.day }
            if (next == null) Hint("Tap to add a date")
            else Column(Modifier.fillMaxSize()) {
                Figure(if (next.day == today) "Today" else "${next.day - today}", Modifier.weight(1f).fillMaxWidth(), if (next.day == today) "" else if (next.day - today == 1L) "day" else "days")
                Line(next.name)
                Line(daysLeft(next.day), style = Type.small, color = palette.muted)
            }
        }
        "alarm" -> timed("Alarm", TimeSheet(TimeTool.ALARMS)) { NextAlarm(it.alarms) }
        "meeting" -> timed("Meeting", MeetingSheet(tile.id)) {
            val watch = it.meetings[tile.id] ?: Stopwatch(minutes = tile.minutes)
            val now = rememberPcNow(if (watch.running) 250 else 60_000)
            val length = watch.minutes * 60_000L
            val left = length - watch.total(now)
            Counter(
                if (left >= 0) span(left + 999) else "+${span(-left)}",
                (left.toFloat() / length).coerceAtLeast(0f),
                if (left >= 0) null else "Over time",
                watch.running,
                watch.total(now) > 0,
                { _ -> slate.meeting("toggle", tile, watch.minutes) },
                if (left >= 0) palette.ink else palette.danger,
            ) { on(tile.id, "meeting.reset") }
        }
        else -> timed("Timer", TimeSheet(TimeTool.TIMERS)) {
            val found = it.timers.firstOrNull { timer -> timer.id == tile.id }
            val timer = found ?: Countdown(tile.id, millis = tile.minutes * 60_000L)
            val now = rememberPcNow(if (timer.running) 250 else 60_000)
            val presets = tile[TIMER_PRESETS].split(',').mapNotNull { text -> text.trim().toIntOrNull()?.takeIf { minutes -> minutes in 1..1_440 } }
            val start = { millis: Long? ->
                slate.pad("timer.start") {
                    put("id", tile.id)
                    millis?.let { length -> put("millis", length) }
                }
            }
            val (going, expect) = expecting(timer.running)
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(6.dp)) {
                if (timer.idle && !going && presets.isNotEmpty()) Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), Arrangement.spacedBy(6.dp)) {
                    presets.forEach { minutes ->
                        TextButton("$minutes") {
                            expect(true) {
                                start(minutes * 60_000L)
                                true
                            }
                        }
                    }
                }
                Box(Modifier.weight(1f)) {
                    Counter(span(timer.remaining(now) + 999), timer.remaining(now).toFloat() / timer.millis, null, going, !timer.idle, { counting ->
                        if (counting) on(tile.id, "timer.pause") else start(timer.millis.takeIf { found == null })
                    }) { on(tile.id, "timer.reset") }
                }
            }
        }
    }
}

fun Slate.meeting(action: String, tile: Tile, minutes: Int) = pad("meeting.$action") {
    put("id", tile.id)
    put("minutes", minutes)
    put("name", tile.name)
}

@Composable
private fun Counter(text: String, share: Float?, note: String?, running: Boolean, resettable: Boolean, onRun: (Boolean) -> Unit, color: Color = LocalPalette.current.ink, onReset: () -> Unit) {
    val (going, toggle) = expecting(running)
    val (live, reset) = expecting(resettable)
    Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
        Figure(text, Modifier.weight(1f).fillMaxWidth(), color = color)
        if (note != null) Line(note, style = Type.small, color = LocalPalette.current.muted)
        if (share != null) Bar(share, Modifier.fillMaxWidth().height(4.dp))
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            GlyphButton(if (going) "pause" else "play", if (going) "Pause" else "Start") {
                toggle(!going) {
                    onRun(going)
                    true
                }
            }
            GlyphButton("refresh", "Reset", enabled = live) {
                reset(false) {
                    onReset()
                    true
                }
            }
        }
    }
}

@Composable
private fun NextAlarm(alarms: List<Alarm>) {
    val palette = LocalPalette.current
    val next = alarms.filter { it.on }.minByOrNull { it.at }
    if (next == null) return Hint("No alarm is on")
    val at = Instant.ofEpochMilli(next.at).atZone(ZoneId.systemDefault())
    Column(Modifier.fillMaxSize()) {
        Figure(clockFormat().format(at), Modifier.weight(1f).fillMaxWidth())
        Line(next.name.ifEmpty { alarmDays(next) }, color = palette.muted)
    }
}

@Composable
fun NoteWidget(tile: Tile) {
    val palette = LocalPalette.current
    val slate = LocalSlate.current
    val note = pcData(slate.link.topics.pad.notes)?.notes?.firstOrNull { it.id == tile.options[SHOWN_NOTE] }
    val style = Type.body.copy(fontSize = tile[NOTE_SIZE].toInt().sp, lineHeight = (tile[NOTE_SIZE].toInt() + 6).sp, textAlign = when (tile[NOTE_ALIGN]) {
        "center" -> TextAlign.Center
        "end" -> TextAlign.End
        else -> TextAlign.Start
    })
    var typed by remember(note?.id) { mutableStateOf<String?>(null) }
    var sent by remember(note?.id) { mutableStateOf<String?>(null) }
    val linked by slate.link.state.collectAsStateWithLifecycle()
    val save = { text: String ->
        note?.let {
            slate.pad("note.save") {
                put("id", it.id)
                put("text", text)
            }
        }
    }
    LaunchedEffect(typed) {
        val text = typed ?: return@LaunchedEffect
        delay(600)
        sent = text
        save(text)
        delay(1_500)
        typed = null
    }
    DisposableEffect(note?.id) { onDispose { typed?.takeIf { it != sent }?.let(save) } }
    Card(
        title = note?.name ?: "Note",
        detail = NotesSheet(tile.id),
        corner = if (note?.checklist == true) ({ Line("${note.items.count { it.done }} / ${note.items.size}", style = Type.small, color = palette.muted) }) else null,
    ) {
        Column(Modifier.fillMaxSize()) {
            if (note != null) PcAway()
            if (note?.checklist == true) {
                if (note.items.isEmpty()) Hint("Tap to add items")
                Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
                    note.items.forEach { item ->
                        val (done, expect) = expecting(item.done, item.id)
                        val tick = rememberPress {
                            expect(!done) {
                                slate.pad("note.item.set") {
                                    put("id", note.id)
                                    put("item", item.id)
                                    put("done", !done)
                                }
                                true
                            }
                        }
                        Row(
                            Modifier.fillMaxWidth().height(48.dp).clickable(onClick = tick),
                            Arrangement.spacedBy(10.dp),
                            Alignment.CenterVertically,
                        ) {
                            Glyph(if (done) "check" else "record", tint = if (done) palette.muted else palette.ink, size = 20.dp)
                            Text(
                                item.text,
                                color = if (done) palette.muted else palette.ink,
                                style = style.copy(textDecoration = if (done) TextDecoration.LineThrough else TextDecoration.None),
                                modifier = Modifier.weight(1f),
                                maxLines = 1,
                            )
                        }
                    }
                }
            } else {
                val text = if (note == null) tile.text else typed ?: note.text
                BasicTextField(
                    text,
                    { entered ->
                        if (note == null) slate.store.changeTile(tile.id) { it.copy(text = entered) }
                        else typed = entered
                    },
                    Modifier.fillMaxWidth().fillMaxHeight(),
                    readOnly = note != null && linked !is LinkState.Connected,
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
}
