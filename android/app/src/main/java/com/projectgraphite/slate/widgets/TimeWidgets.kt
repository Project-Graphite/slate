package com.projectgraphite.slate.widgets

import androidx.compose.ui.graphics.Color
import kotlin.math.roundToInt
import java.time.format.FormatStyle
import com.projectgraphite.slate.ui.LocalUnits
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.board.Units
import com.projectgraphite.slate.board.Hours
import com.projectgraphite.slate.board.MONTH_LIST
import com.projectgraphite.slate.board.CLOCK_WEEK
import com.projectgraphite.slate.board.CLOCK_WEATHER
import com.projectgraphite.slate.board.CLOCK_STATUS
import com.projectgraphite.slate.board.CLOCK_HOURS
import com.projectgraphite.slate.board.CLOCK_DATE_STYLE
import com.projectgraphite.slate.board.CLOCK_ALIGN
import com.projectgraphite.slate.board.CLOCK_BLINK
import com.projectgraphite.slate.board.CITY_NAMES
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.LocalSlate
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.getValue
import androidx.compose.foundation.layout.BoxWithConstraints
import android.content.Context
import com.projectgraphite.slate.board.get
import android.text.format.DateFormat
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.board.DATE
import com.projectgraphite.slate.board.SECONDS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.board.weekNumbers
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.MonthSheet
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Figure
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.WorldSheet
import com.projectgraphite.slate.ui.rememberTick
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.format.TextStyle
import java.time.temporal.ChronoUnit
import java.util.Locale

fun Units.is24Hour(context: Context) = when (hours) {
    Hours.H24 -> true
    Hours.H12 -> false
    Hours.AUTO -> Locale.getDefault().getUnicodeLocaleType("hc")?.let { it == "h23" } ?: DateFormat.is24HourFormat(context)
}

private fun clockPattern(full: Boolean) = DateTimeFormatter.ofPattern(if (full) "HH:mm" else "h:mm")

@Composable
fun clockFormat(): DateTimeFormatter = clockPattern(LocalUnits.current.is24Hour(LocalContext.current))

fun dateFormat(style: String): DateTimeFormatter = when (style) {
    "short" -> DateTimeFormatter.ofPattern("EEE d MMM")
    "full" -> DateTimeFormatter.ofPattern("EEEE d MMMM yyyy")
    "numbers" -> DateTimeFormatter.ofLocalizedDate(FormatStyle.SHORT)
    else -> DateTimeFormatter.ofPattern("EEEE d MMMM")
}

@Composable
fun ClockWidget(tile: Tile, tablet: Power) {
    val palette = LocalPalette.current
    val units = LocalUnits.current
    val now = Instant.ofEpochMilli(rememberTick(if (tile.shows(SECONDS) || tile.shows(CLOCK_BLINK)) 1_000 else 60_000)).atZone(ZoneId.systemDefault())
    val clock = clockPattern(when (tile[CLOCK_HOURS]) {
        "24" -> true
        "12" -> false
        else -> units.is24Hour(LocalContext.current)
    })
    val centred = tile[CLOCK_ALIGN] == "center"
    Card {
        Column(Modifier.fillMaxSize(), horizontalAlignment = if (centred) Alignment.CenterHorizontally else Alignment.Start) {
            Figure(clock.format(now).let { if (tile.shows(CLOCK_BLINK) && now.second % 2 == 1) it.replace(':', '\u2008') else it }, Modifier.weight(1f).fillMaxWidth(), if (tile.shows(SECONDS)) "%02d".format(Locale.ROOT, now.second) else "")
            val date = listOfNotNull(
                if (tile.shows(DATE)) dateFormat(tile[CLOCK_DATE_STYLE]).format(now) else null,
                if (tile.shows(CLOCK_WEEK)) "week ${now.get(units.weeks().weekOfWeekBasedYear())}" else null,
            ).joinToString(", ")
            if (date.isNotEmpty()) Line(date, color = palette.muted)
            if (tile.shows(CLOCK_WEATHER)) ClockWeather()
            if (tile.shows(CLOCK_STATUS)) ClockStatus(tablet)
        }
    }
}

@Composable
private fun ClockWeather() {
    val weather by LocalSlate.current.link.topics.weather.value.collectAsStateWithLifecycle()
    val known = weather?.takeIf { it.place != null } ?: return
    Row(Modifier.padding(top = 4.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        Glyph(weatherIcon(known.code, known.day), size = 18.dp)
        Line("${degrees(known.temp)} in ${known.place}", style = Type.small, color = LocalPalette.current.muted)
    }
}

@Composable
private fun ClockStatus(tablet: Power) {
    val link = LocalSlate.current.link
    val state by link.state.collectAsStateWithLifecycle()
    val batteries by link.topics.batteries.value.collectAsStateWithLifecycle()
    val plans by link.topics.plans.value.collectAsStateWithLifecycle()
    Line(
        listOfNotNull(
            (state as? LinkState.Connected)?.pc ?: "PC not connected",
            "device ${tablet.level}%",
            batteries?.filter { !it.hidden && !it.away }?.minByOrNull { it.level }?.let { "${it.label ?: it.name} ${it.level}%" },
            plans?.flatMap { it.windows }?.maxOfOrNull { it.used }?.let { "plan ${it.roundToInt()}%" },
        ).joinToString(", "),
        style = Type.small,
        color = LocalPalette.current.muted,
    )
}

fun cityNames(typed: String) = typed.split(',').mapNotNull { pair ->
    val (city, name) = pair.split('=', limit = 2).takeIf { it.size == 2 } ?: return@mapNotNull null
    city.trim().lowercase() to name.trim()
}.filter { it.second.isNotEmpty() }.toMap()

@Composable
fun WorldClockWidget(tile: Tile) {
    val here = Instant.ofEpochMilli(rememberTick(60_000)).atZone(ZoneId.systemDefault())
    val clock = clockFormat()
    val names = cityNames(tile[CITY_NAMES])
    Card(title = "World clock", detail = WorldSheet(tile.id)) {
        if (tile.zones.isEmpty()) Hint("Add cities in edit mode")
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
            tile.zones.forEach { zone ->
                val there = here.withZoneSameInstant(ZoneId.of(zone))
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
                    Line(names[cityName(zone).lowercase()] ?: cityName(zone), Modifier.weight(1f).alignByBaseline())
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
    val weeks = LocalUnits.current.weeks()
    val first = today.withDayOfMonth(1).with(weeks.dayOfWeek(), 1)
    val strata by LocalSlate.current.link.topics.calendar.value.collectAsStateWithLifecycle()
    val events = rememberAgenda()
    val busy = remember(events, first) { (0L..41L).map(first::plusDays).filter { day -> events.any { it.covers(day) } }.toSet() }
    val numbered = tile[weekNumbers] == "on"
    val sheets = LocalSheets.current
    val listed = tile.shows(MONTH_LIST)
    var picked by remember(today) { mutableStateOf(today) }
    val clock = clockFormat()
    Card(title = DateTimeFormatter.ofPattern("MMMM yyyy").format(today), detail = MonthSheet(numbered = numbered)) {
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val roomy = listed && maxHeight > 300.dp
            Column(Modifier.fillMaxSize()) {
                Row(Modifier.fillMaxWidth()) {
                    if (numbered) Box(Modifier.widthIn(min = 24.dp))
                    (0L..6L).forEach { day ->
                        Box(Modifier.weight(1f), Alignment.Center) {
                            Line(first.plusDays(day).dayOfWeek.getDisplayName(TextStyle.NARROW, Locale.getDefault()), style = Type.small, color = palette.muted)
                        }
                    }
                }
                generateSequence(first) { it.plusWeeks(1) }.takeWhile { it <= today.with(java.time.temporal.TemporalAdjusters.lastDayOfMonth()) }.forEach { week ->
                    Row(Modifier.fillMaxWidth().weight(1f), verticalAlignment = Alignment.CenterVertically) {
                        if (numbered) Line("${week.get(weeks.weekOfWeekBasedYear())}", Modifier.widthIn(min = 24.dp), Type.small, palette.faint)
                        (0L..6L).forEach { day -> week.plusDays(day).let { Day(it, today, it in busy, Modifier.weight(1f).fillMaxHeight().clickable { if (roomy && picked != it) picked = it else sheets.open(MonthSheet(it, numbered)) }) } }
                    }
                }
                if (strata.unconnected) Line(CONNECT, style = Type.small, color = palette.muted)
                else if (roomy && strata == null && events.isEmpty()) Line("Waiting for the PC", style = Type.small, color = palette.muted)
                else if (roomy) {
                    val chosen = events.filter { it.covers(picked) }
                    Line(if (picked == today) "Today" else DateTimeFormatter.ofPattern("EEE d MMM").format(picked), Modifier.padding(top = 6.dp), Type.label, palette.muted)
                    if (chosen.isEmpty()) Line("Nothing that day", style = Type.small, color = palette.faint)
                    chosen.take(3).forEach { Line("${if (it.allDay) "All day" else clock.format(it.starts)}  ${it.title}", style = Type.small) }
                }
            }
        }
    }
}

@Composable
private fun Day(date: LocalDate, today: LocalDate, busy: Boolean, modifier: Modifier) {
    val palette = LocalPalette.current
    Box(modifier, Alignment.Center) {
        Box(Modifier.sizeIn(30.dp, 30.dp, 30.dp, 30.dp).background(if (date == today) palette.ink else Color.Transparent, CircleShape), Alignment.Center) {
            Line("${date.dayOfMonth}", style = Type.small, color = if (date == today) palette.onInk else if (date.month == today.month) palette.ink else palette.faint)
            if (busy) Box(Modifier.align(Alignment.BottomCenter).padding(bottom = 3.dp).size(4.dp).background(if (date == today) palette.onInk else palette.muted, CircleShape))
        }
    }
}
