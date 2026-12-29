package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.ui.Chips
import com.projectgraphite.slate.ui.Steps
import com.projectgraphite.slate.ui.Switched
import com.projectgraphite.slate.ui.Titled
import com.projectgraphite.slate.ui.onThePc
import com.projectgraphite.slate.ui.Mend
import com.projectgraphite.slate.ui.Mending
import com.projectgraphite.slate.board.get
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
import com.projectgraphite.slate.board.agendaShows
import com.projectgraphite.slate.board.agendaTasks
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.EventSheet
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.MonthSheet
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.calendar.Event
import com.projectgraphite.slate.calendar.agenda
import com.projectgraphite.slate.calendar.colourOf
import com.projectgraphite.slate.link.PcCalendar
import com.projectgraphite.slate.ui.Choice
import com.projectgraphite.slate.ui.READ_ONLY
import kotlinx.serialization.json.put
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberTick
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter

const val CONNECT = "No calendar is connected"

val PcCalendar?.unconnected get() = this != null && state == "off" && calendars.isEmpty()

@Composable
fun rememberAgenda(): List<Event> {
    val source by LocalSlate.current.link.topics.calendar.value.collectAsStateWithLifecycle()
    return remember(source) { agenda(source) }
}

@Composable
fun AgendaWidget(tile: Tile) {
    if (tile[agendaShows] == "next" || tile.h < 2 || tile.w < 3) return NextUpWidget(tile)
    val palette = LocalPalette.current
    val source by LocalSlate.current.link.topics.calendar.value.collectAsStateWithLifecycle()
    val events = rememberAgenda()
    val now = Instant.ofEpochMilli(rememberTick(60_000)).atZone(ZoneId.systemDefault())
    val today = now.toLocalDate()
    val ahead = tile[agendaDays].toLong()
    val tasks = tile[agendaTasks] == "shown"
    val days = remember(events, now, ahead, tasks) {
        (0L..ahead).map(today::plusDays).associateWith { day -> events.filter { (tasks || !it.task) && if (it.task && it.ends < now) day == today else it.covers(day) && it.ends >= now } }.filterValues { it.isNotEmpty() }
    }
    val problem = source?.problems?.firstOrNull()
    Card(title = "Agenda", detail = MonthSheet()) {
        when {
            days.isNotEmpty() -> LazyColumn(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                problem?.let { item("problem") { Line(it, style = Type.small, color = palette.muted) } }
                days.forEach { (day, planned) ->
                    item("$day") { Line(dayName(day, today), Modifier.padding(top = if (day == days.keys.first()) 0.dp else 10.dp), Type.headline, if (day == today) palette.ink else palette.muted) }
                    items(planned) { Planned(it, day, now) }
                }
            }
            source.unconnected -> Mend(CONNECT, onThePc("calendar"))
            source == null -> Hint("Waiting for the PC")
            else -> Hint(problem ?: "Nothing scheduled")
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
    val overdue = event.task && event.ends < now
    Line(
        when {
            overdue -> "Overdue"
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
    if (!overdue && !event.allDay && event.starts.toLocalDate() == day) nearness(event.starts, now)?.let { Line(it, Modifier.alignByBaseline(), Type.small, palette.ink) }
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
    val source by slate.link.topics.calendar.value.collectAsStateWithLifecycle()
    val known = source ?: return Text("Waiting for the PC", color = palette.muted)
    val leads = listOf(-1, 0, 5, 10, 15, 30, 60)
    val said = { minutes: Int -> if (minutes < 0) "Off" else if (minutes == 0) "At start" else "$minutes min" }
    Titled("Reminder", said(known.lead)) { Steps("Reminder", leads.map { "$it" to said(it) }, leads.indexOf(known.lead)) { slate.act("calendar.lead") { put("minutes", it.toInt()) } } }
    if (known.lead >= 0) Switched("Reminder sound", known.sound) { slate.act("calendar.sound") { put("on", it) } }
    if (known.calendars.isNotEmpty()) Titled("Calendars") {
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            known.calendars.forEach { calendar ->
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                    val colours = known.colours.map { it.first() }
                    Box(
                        Modifier.size(48.dp).clip(ControlShape).clickable(onClickLabel = "Change the colour of ${calendar.name}") {
                            slate.act("calendar.colour") {
                                put("calendar", calendar.id)
                                put("colour", colours[(colours.indexOf(calendar.colour.orEmpty()) + 1) % colours.size])
                            }
                        },
                        Alignment.Center,
                    ) { Box(Modifier.size(16.dp).background(colourOf(calendar.colour)?.let(::Color) ?: palette.muted, CircleShape)) }
                    Choice(calendar.name, calendar.shown, Modifier.weight(1f), calendar.about.ifEmpty { null }) {
                        slate.act("calendar.show") {
                            put("calendar", calendar.id)
                            put("shown", !calendar.shown)
                        }
                    }
                }
            }
        }
    }
    if (known.goesTo.isNotEmpty()) Titled("New events go to") {
        Chips { known.goesTo.forEach { target -> Choice(target.name, target.default) { slate.act("agenda.default") { put("id", target.id) } } } }
    }
    if (known.state == "on" && !known.writable) Text(READ_ONLY, color = palette.muted)
    if (known.state == "off") Mending(CONNECT, onThePc("calendar"))
    Text("For Outlook, iCloud or any other calendar, add its private ICS link in Slate on the PC, under Mods.", color = palette.muted)
    known.problems.forEach { Text(it, color = palette.danger) }
}
