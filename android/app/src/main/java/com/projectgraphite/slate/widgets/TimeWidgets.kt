package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.board.get
import android.os.SystemClock
import android.text.format.DateFormat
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.DATE
import com.projectgraphite.slate.board.SECONDS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.board.weekNumbers
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.MonthSheet
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Figure
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberTick
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.format.TextStyle
import java.time.temporal.ChronoUnit
import java.time.temporal.WeekFields
import java.util.Locale

@Composable
fun clockFormat(): DateTimeFormatter = DateTimeFormatter.ofPattern(if (DateFormat.is24HourFormat(LocalContext.current)) "HH:mm" else "h:mm")

@Composable
fun ClockWidget(tile: Tile) {
    val now = Instant.ofEpochMilli(rememberTick(if (tile.shows(SECONDS)) 1_000 else 60_000)).atZone(ZoneId.systemDefault())
    Card {
        Column(Modifier.fillMaxSize()) {
            Figure(clockFormat().format(now), Modifier.weight(1f).fillMaxWidth(), if (tile.shows(SECONDS)) "%02d".format(Locale.ROOT, now.second) else "")
            if (tile.shows(DATE)) Line(DateTimeFormatter.ofPattern("EEEE d MMMM").format(now), color = LocalPalette.current.muted)
        }
    }
}

@Composable
fun WorldClockWidget(tile: Tile) {
    val here = Instant.ofEpochMilli(rememberTick(60_000)).atZone(ZoneId.systemDefault())
    val clock = clockFormat()
    Card(title = "World clock") {
        if (tile.zones.isEmpty()) Hint("Add cities in edit mode")
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
            tile.zones.forEach { zone ->
                val there = here.withZoneSameInstant(ZoneId.of(zone))
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
                    Line(cityName(zone), Modifier.weight(1f).alignByBaseline())
                    Line(offsetText(here, there), Modifier.alignByBaseline(), Type.small, LocalPalette.current.muted)
                    Line(clock.format(there), Modifier.alignByBaseline(), Type.headline)
                }
            }
        }
    }
}

fun cityName(zone: String) = zone.substringAfterLast('/').replace('_', ' ')

fun offsetText(here: ZonedDateTime, there: ZonedDateTime): String {
    val minutes = (there.offset.totalSeconds - here.offset.totalSeconds) / 60
    val sign = if (minutes < 0) "−" else "+"
    val size = kotlin.math.abs(minutes)
    val hours = if (size % 60 == 0) "$sign${size / 60} h" else "$sign${size / 60}:${"%02d".format(Locale.ROOT, size % 60)} h"
    return when (ChronoUnit.DAYS.between(here.toLocalDate(), there.toLocalDate())) {
        1L -> "$hours, tomorrow"
        -1L -> "$hours, yesterday"
        else -> hours
    }
}

@Composable
fun CalendarWidget(tile: Tile) {
    val palette = LocalPalette.current
    val today = Instant.ofEpochMilli(rememberTick(60_000)).atZone(ZoneId.systemDefault()).toLocalDate()
    val weeks = WeekFields.of(Locale.getDefault())
    val first = today.withDayOfMonth(1).with(weeks.dayOfWeek(), 1)
    val events = rememberAgenda()
    val busy = remember(events, first) { (0L..41L).map(first::plusDays).filter { day -> events.any { it.covers(day) } }.toSet() }
    val numbered = tile[weekNumbers] == "on"
    val sheets = LocalSheets.current
    Card(title = DateTimeFormatter.ofPattern("MMMM yyyy").format(today), detail = MonthSheet(numbered = numbered)) {
        Column(Modifier.fillMaxSize()) {
            Row(Modifier.fillMaxWidth()) {
                if (numbered) Box(Modifier.width(24.dp))
                (0L..6L).forEach { day ->
                    Box(Modifier.weight(1f), Alignment.Center) {
                        Line(first.plusDays(day).dayOfWeek.getDisplayName(TextStyle.NARROW, Locale.getDefault()), style = Type.small, color = palette.muted)
                    }
                }
            }
            generateSequence(first) { it.plusWeeks(1) }.takeWhile { it <= today.with(java.time.temporal.TemporalAdjusters.lastDayOfMonth()) }.forEach { week ->
                Row(Modifier.fillMaxWidth().weight(1f), verticalAlignment = Alignment.CenterVertically) {
                    if (numbered) Line("${week.get(weeks.weekOfWeekBasedYear())}", Modifier.width(24.dp), Type.small, palette.faint)
                    (0L..6L).forEach { day -> week.plusDays(day).let { Day(it, today, it in busy, Modifier.weight(1f).fillMaxHeight().clickable { sheets.open(MonthSheet(it, numbered)) }) } }
                }
            }
        }
    }
}

@Composable
private fun Day(date: LocalDate, today: LocalDate, busy: Boolean, modifier: Modifier) {
    val palette = LocalPalette.current
    Box(modifier, Alignment.Center) {
        Box(Modifier.sizeIn(30.dp, 30.dp, 30.dp, 30.dp).background(if (date == today) palette.ink else palette.surface, CircleShape), Alignment.Center) {
            Line("${date.dayOfMonth}", style = Type.small, color = if (date == today) palette.onInk else if (date.month == today.month) palette.ink else palette.faint)
            if (busy) Box(Modifier.align(Alignment.BottomCenter).padding(bottom = 3.dp).size(4.dp).background(if (date == today) palette.onInk else palette.muted, CircleShape))
        }
    }
}

@Composable
fun TimerWidget(tile: Tile) {
    val timers = LocalSlate.current.timers
    val countdown = timers[tile.id]
    val whole = tile.minutes * 60_000L
    val left = when {
        countdown == null -> whole
        !countdown.running -> countdown.left
        else -> key(tile.id) {
            rememberTick(1_000)
            (countdown.endsAt - SystemClock.elapsedRealtime()).coerceAtLeast(0)
        }
    }
    Card(title = "Timer") {
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(10.dp)) {
            val seconds = (left + 999) / 1_000
            Figure("%d:%02d".format(Locale.ROOT, seconds / 60, seconds % 60), Modifier.weight(1f).fillMaxWidth())
            Bar(left.toFloat() / whole, Modifier.fillMaxWidth().height(4.dp))
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                if (countdown?.running == true) GlyphButton("pause", "Pause") { timers.pause(tile.id) }
                else GlyphButton("play", "Start") { timers.start(tile.id, left) }
                GlyphButton("refresh", "Reset", enabled = countdown != null) { timers.clear(tile.id) }
            }
        }
    }
}

@Composable
fun NoteWidget(tile: Tile) {
    val palette = LocalPalette.current
    val store = LocalSlate.current.store
    var text by rememberSaveable(tile.id) { mutableStateOf(tile.text) }
    Card {
        BasicTextField(
            text,
            {
                text = it
                store.changeTile(tile.id) { known -> known.copy(text = it) }
            },
            Modifier.fillMaxWidth().fillMaxHeight(),
            textStyle = Type.body.copy(color = palette.ink),
            cursorBrush = SolidColor(palette.ink),
            decorationBox = { field ->
                Box {
                    if (text.isEmpty()) Text("Write a note", color = palette.muted, style = Type.body)
                    field()
                }
            },
        )
    }
}
