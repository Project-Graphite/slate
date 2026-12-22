package com.projectgraphite.slate.widgets

import android.Manifest
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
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
fun AgendaWidget() {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val strata by slate.link.topics.calendar.value.collectAsStateWithLifecycle()
    val tablet by slate.calendar.events.collectAsStateWithLifecycle()
    val events = rememberAgenda()
    val now = Instant.ofEpochMilli(rememberTick(60_000)).atZone(ZoneId.systemDefault())
    val today = now.toLocalDate()
    val days = remember(events, now) {
        (0L..45L).map(today::plusDays).associateWith { day -> events.filter { it.covers(day) && it.ends >= now } }.filterValues { it.isNotEmpty() }
    }
    Card(title = "Agenda") {
        when {
            days.isNotEmpty() -> LazyColumn(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                days.forEach { (day, planned) ->
                    item("$day") { Line(dayName(day, today), Modifier.padding(top = if (day == days.keys.first()) 0.dp else 10.dp), Type.headline, if (day == today) palette.ink else palette.muted) }
                    items(planned) { Planned(it, day, now) }
                }
            }
            tablet == null && strata?.strata != "on" -> Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(14.dp)) { CalendarSources() }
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
private fun Planned(event: Event, day: LocalDate, now: ZonedDateTime) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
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
        Modifier.width(72.dp).alignByBaseline(),
        Type.strong,
        if (running) palette.ink else palette.muted,
    )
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
        if (tablet == null) TextButton("Show this tablet's calendars", icon = "calendar") { permission.launch(Manifest.permission.READ_CALENDAR) }
        else Text("Shows the calendars that are ticked in this tablet's Google Calendar app.", color = palette.muted)
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Line("Strata", style = Type.headline)
        Text(
            when (strata?.strata) {
                "on" -> "Connected through the PC, with the calendars Strata follows."
                "refused" -> "Strata no longer accepts the token. In Slate's menu on the PC, disconnect Strata and connect it again."
                else -> "In Slate's menu on the PC, choose Connect Strata."
            },
            color = palette.muted,
        )
    }
}
