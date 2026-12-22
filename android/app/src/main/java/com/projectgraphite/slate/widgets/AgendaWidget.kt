package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.board.get
import android.Manifest
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.agendaDays
import com.projectgraphite.slate.board.agendaTasks
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.EventSheet
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.MonthSheet
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.calendar.Event
import com.projectgraphite.slate.calendar.agenda
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberTick
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter

@Composable
fun rememberAgenda(): List<Event> {
    val slate = LocalSlate.current
    val strata by slate.link.topics.calendar.value.collectAsStateWithLifecycle()
    val tablet by slate.calendar.events.collectAsStateWithLifecycle()
    return remember(strata, tablet) { agenda(strata, tablet) }
}

@Composable
fun AgendaWidget(tile: Tile) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val strata by slate.link.topics.calendar.value.collectAsStateWithLifecycle()
    val tablet by slate.calendar.events.collectAsStateWithLifecycle()
    val events = rememberAgenda()
    val now = Instant.ofEpochMilli(rememberTick(60_000)).atZone(ZoneId.systemDefault())
    val today = now.toLocalDate()
    val ahead = tile[agendaDays].toLong()
    val tasks = tile[agendaTasks] == "shown"
    val days = remember(events, now, ahead, tasks) {
        (0L..ahead).map(today::plusDays).associateWith { day -> events.filter { it.covers(day) && it.ends >= now && (tasks || !it.task) } }.filterValues { it.isNotEmpty() }
    }
    Card(title = "Agenda", detail = MonthSheet()) {
        when {
            days.isNotEmpty() -> LazyColumn(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                days.forEach { (day, planned) ->
                    item("$day") { Line(dayName(day, today), Modifier.padding(top = if (day == days.keys.first()) 0.dp else 10.dp), Type.headline, if (day == today) palette.ink else palette.muted) }
                    items(planned) { Planned(it, day, now) }
                }
            }
            tablet == null && strata?.strata != "on" && strata?.feeds.isNullOrEmpty() -> Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(14.dp)) { CalendarSources() }
            else -> Hint("Nothing is planned")
        }
    }
}

private fun dayName(day: LocalDate, today: LocalDate) = when (day) {
    today -> "Today"
    today.plusDays(1) -> "Tomorrow"
    else -> DateTimeFormatter.ofPattern("EEEE d MMMM").format(day)
}

@Composable
private fun Planned(event: Event, day: LocalDate, now: ZonedDateTime) {
    val sheets = LocalSheets.current
    val open = rememberPress { sheets.open(EventSheet(event)) }
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(ControlShape).clickable(onClick = open), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Entry(event, day, now)
    }
}

@Composable
private fun RowScope.Entry(event: Event, day: LocalDate, now: ZonedDateTime) {
    val palette = LocalPalette.current
    val clock = clockFormat()
    val whole = event.allDay || event.starts.toLocalDate() < day && event.ends.toLocalDate() > day
    val running = !event.allDay && event.starts <= now
    Line(
        when {
            whole -> "All day"
            event.starts.toLocalDate() < day -> "Until ${clock.format(event.ends)}"
            else -> clock.format(event.starts)
        },
        Modifier.widthIn(min = 72.dp).alignByBaseline(),
        Type.strong,
        if (running) palette.ink else palette.muted,
    )
    event.colour?.let { Box(Modifier.size(8.dp).background(Color(it), CircleShape)) }
    Column(Modifier.weight(1f).alignByBaseline()) {
        Text(event.title, style = Type.strong, maxLines = 2)
        listOfNotNull(
            "Until ${clock.format(event.ends)}".takeIf { !whole && event.ends > event.starts && event.starts.toLocalDate() == day && event.ends.toLocalDate() == day },
            event.detail,
        ).takeIf { it.isNotEmpty() }?.let { Line(it.joinToString(", "), style = Type.small, color = palette.muted) }
    }
    if (!event.allDay && event.starts.toLocalDate() == day) nearness(event.starts, now)?.let { Line(it, Modifier.alignByBaseline(), Type.small, palette.ink) }
}

private fun nearness(starts: ZonedDateTime, now: ZonedDateTime): String? {
    val minutes = Duration.between(now, starts).toMinutes()
    return when {
        starts <= now -> "Now"
        minutes < 60 -> "In ${minutes + 1} min"
        else -> null
    }
}

@Composable
fun CalendarSources() {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val strata by slate.link.topics.calendar.value.collectAsStateWithLifecycle()
    val tablet by slate.calendar.events.collectAsStateWithLifecycle()
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed ->
        slate.calendar.recheck()
        if (!allowed) slate.notify("Allow Calendar for Slate in Android's settings")
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp), horizontalAlignment = Alignment.Start) {
        Line("Google Calendar", style = Type.headline)
        if (tablet == null) TextButton("Show this device's calendars", icon = "calendar") { permission.launch(Manifest.permission.READ_CALENDAR) }
        else Text("Shows the calendars that are ticked in this device's Google Calendar app.", color = palette.muted)
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Line("Strata", style = Type.headline)
        Text(
            when (strata?.strata) {
                "on" -> if (strata?.writable == true) "Connected through the PC, with the calendars Strata follows."
                else "Connected, but the token can only read. To tick off and add tasks, disconnect Strata on the PC, make a token that can change items and connect it."
                "refused" -> "Strata no longer accepts the token. In Slate's menu on the PC, disconnect Strata and connect it again."
                else -> "In Slate's menu on the PC, choose Connect Strata."
            },
            color = palette.muted,
        )
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Line("Calendar links", style = Type.headline)
        Text("For Outlook, iCloud or any other calendar, add its private ICS link in Slate on the PC, under Connections.", color = palette.muted)
        strata?.problems?.forEach { Text(it, color = palette.danger) }
    }
}
