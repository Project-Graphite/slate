package com.projectgraphite.slate.ui

import com.projectgraphite.slate.widgets.is24Hour
import android.app.TimePickerDialog
import android.app.DatePickerDialog
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.calendar.Event
import com.projectgraphite.slate.calendar.agenda
import com.projectgraphite.slate.calendar.callLink
import com.projectgraphite.slate.calendar.countdown
import com.projectgraphite.slate.calendar.mapLink
import com.projectgraphite.slate.calendar.plain
import com.projectgraphite.slate.calendar.span
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.EventDetails
import com.projectgraphite.slate.link.Link
import com.projectgraphite.slate.link.StrataCalendar
import com.projectgraphite.slate.link.StrataEntry
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.CalendarSources
import com.projectgraphite.slate.widgets.clockFormat
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.put
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.YearMonth
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.TextStyle
import java.time.temporal.ChronoUnit
import java.util.Locale

private const val MONTHS = 2_400
private val longDay = DateTimeFormatter.ofPattern("EEEE d MMMM")
private val repeats = listOf("" to "Never", "FREQ=DAILY" to "Daily", "FREQ=WEEKLY" to "Weekly", "FREQ=MONTHLY" to "Monthly", "FREQ=YEARLY" to "Yearly")

private val StrataCalendar?.canWrite get() = this?.strata == "on" && writable
const val READ_ONLY = "The Strata token can only read. Make one with items:write and connect it on the PC, under Mods."

suspend fun Link.details(entry: StrataEntry): EventDetails = wire.decodeFromJsonElement(
    EventDetails.serializer(),
    act("agenda.details") {
        put("kind", entry.kind)
        entry.itemId?.let { put("id", it) }
        entry.calendarId?.let { put("calendarId", it) }
        entry.uid?.let { put("uid", it) }
    },
)

@Composable
fun rememberDetails(event: Event?): EventDetails? {
    val slate = LocalSlate.current
    val details by produceState<EventDetails?>(null, event?.strata) {
        value = try {
            event?.strata?.let { slate.link.details(it) }
        } catch (_: ActionFailed) {
            null
        }
    }
    return details
}

@Composable
private fun rememberChange(): Pair<Boolean, (String, Int, JsonObjectBuilder.() -> Unit) -> Unit> {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    return busy to { action, leave, build ->
        if (!busy) {
            busy = true
            scope.launch {
                if (slate.perform(action, build)) repeat(leave) { sheets.back() }
                busy = false
            }
        }
    }
}

@Composable
private fun Dot(colour: Int?) = Box(Modifier.size(8.dp).background(colour?.let(::Color) ?: LocalPalette.current.muted, CircleShape))

@Composable
private fun Stepper(text: String, name: String, onPick: (() -> Unit)? = null, onStep: (Long) -> Unit) = Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
    GlyphButton("back", "Earlier $name") { onStep(-1) }
    Box(Modifier.weight(1f).then(if (onPick == null) Modifier else Modifier.heightIn(min = 48.dp).clip(ControlShape).clickable(onClick = onPick)), Alignment.Center) { Line(text, style = Type.strong) }
    GlyphButton("forward", "Later $name") { onStep(1) }
}

class MonthSheet(private val start: LocalDate? = null, private val numbered: Boolean = false) : Sheet("Calendar", wide = true, scrolls = false) {
    override val topics = listOf("calendar")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val scope = rememberCoroutineScope()
        val strata by slate.link.topics.calendar.value.collectAsStateWithLifecycle()
        val today = LocalDate.now()
        val weeks = LocalUnits.current.weeks()
        val pager = rememberPagerState(MONTHS / 2 + ((start ?: today).let { (it.year - today.year) * 12 + it.monthValue - today.monthValue })) { MONTHS }
        val monthAt = { page: Int -> YearMonth.from(today).plusMonths(page - MONTHS / 2L) }
        val month = monthAt(pager.currentPage)
        var picked by remember { mutableStateOf(start ?: today) }
        val selected = if (YearMonth.from(picked) == month) picked else if (month == YearMonth.from(today)) today else month.atDay(1)
        val loaded = remember { mutableStateMapOf<YearMonth, List<Event>>() }
        val grid: @Composable (Modifier) -> Unit = { place ->
            Column(place) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    GlyphButton("back", "Month before") { scope.launch { pager.animateScrollToPage(pager.currentPage - 1) } }
                    Box(Modifier.weight(1f), Alignment.Center) { Line(DateTimeFormatter.ofPattern("MMMM yyyy").format(month), style = Type.headline) }
                    TextButton("Today") {
                        picked = today
                        scope.launch { pager.animateScrollToPage(MONTHS / 2) }
                    }
                    GlyphButton("forward", "Month after") { scope.launch { pager.animateScrollToPage(pager.currentPage + 1) } }
                }
                Row(Modifier.fillMaxWidth()) {
                    if (numbered) Box(Modifier.widthIn(min = 28.dp))
                    (0L..6L).forEach { day ->
                        Box(Modifier.weight(1f), Alignment.Center) {
                            Line(today.with(weeks.dayOfWeek(), 1).plusDays(day).dayOfWeek.getDisplayName(TextStyle.SHORT, Locale.getDefault()), style = Type.small, color = palette.muted)
                        }
                    }
                }
                HorizontalPager(pager, Modifier.weight(1f).fillMaxWidth()) { page ->
                    val shown = monthAt(page)
                    val first = shown.atDay(1).with(weeks.dayOfWeek(), 1)
                    LaunchedEffect(shown, strata) {
                        val known = strata ?: return@LaunchedEffect
                        val last = first.plusDays(41)
                        val held = first >= today.minusDays(37) && last <= today.plusDays(44) &&
                            (known.strata != "on" || known.from?.let { it <= "$first" && "$last" < known.to.orEmpty() } == true)
                        val found = if (held) known else try {
                            val more = slate.link.act("agenda.range") {
                                put("from", "$first")
                                put("to", "${last.plusDays(1)}")
                            }
                            wire.decodeFromJsonElement(StrataCalendar.serializer(), more)
                        } catch (_: ActionFailed) {
                            known
                        }
                        loaded[shown] = agenda(found)
                    }
                    Column(Modifier.fillMaxSize()) {
                        (0L..5L).forEach { week ->
                            val monday = first.plusWeeks(week)
                            Row(Modifier.weight(1f).fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                                if (numbered) Line("${monday.get(weeks.weekOfWeekBasedYear())}", Modifier.widthIn(min = 28.dp), Type.small, palette.faint)
                                (0L..6L).forEach { offset ->
                                    val day = monday.plusDays(offset)
                                    val chosen = day == selected
                                    Column(
                                        Modifier.weight(1f).fillMaxHeight().padding(2.dp).clip(ControlShape)
                                            .background(if (chosen) palette.ink else if (day == today) palette.raised else Color.Transparent)
                                            .clickable {
                                                picked = day
                                                if (YearMonth.from(day) != shown) scope.launch { pager.animateScrollToPage(page + if (day < shown.atDay(1)) -1 else 1) }
                                            },
                                        Arrangement.spacedBy(2.dp, Alignment.CenterVertically),
                                        Alignment.CenterHorizontally,
                                    ) {
                                        Line("${day.dayOfMonth}", style = Type.strong, color = if (chosen) palette.onInk else if (YearMonth.from(day) == shown) palette.ink else palette.faint)
                                        Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                                            loaded[shown].orEmpty().filter { it.covers(day) }.take(3).forEach { Dot(it.colour) }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        val dayList: @Composable (Modifier) -> Unit = { place ->
            Column(place, Arrangement.spacedBy(8.dp)) {
                Line(longDay.format(selected), style = Type.headline)
                val planned = loaded[month].orEmpty().filter { it.covers(selected) }
                LazyColumn(Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (planned.isEmpty()) item { Line("Nothing is planned", color = palette.muted) }
                    items(planned) { event ->
                        val clock = clockFormat()
                        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                            Dot(event.colour)
                            Choice(event.title, null, Modifier.weight(1f), if (event.allDay) "All day" else "${clock.format(event.starts)} to ${clock.format(event.ends)}") { sheets.open(EventSheet(event)) }
                        }
                    }
                }
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                    if (strata.canWrite) TextButton("New event", Modifier.weight(1f), "plus") { sheets.open(EventEditor(null, EventDetails(), selected)) }
                    if (strata.canWrite) TextButton("New task", Modifier.weight(1f), "check") { sheets.open(TaskEditor(null, selected)) }
                }
                TextButton("Calendars and reminders", Modifier.fillMaxWidth(), "settings") { sheets.open(CalendarSettingsSheet()) }
            }
        }
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
            if (maxWidth < 600.dp) Column(Modifier.fillMaxSize(), Arrangement.spacedBy(12.dp)) {
                grid(Modifier.weight(1.2f).fillMaxWidth())
                dayList(Modifier.weight(1f).fillMaxWidth())
            } else Row(Modifier.fillMaxSize(), Arrangement.spacedBy(20.dp)) {
                grid(Modifier.weight(1.4f).fillMaxHeight())
                dayList(Modifier.weight(1f).fillMaxHeight())
            }
        }
    }
}

class EventSheet(private val event: Event) : Sheet(if (event.task) "Task" else "Event") {
    override val topics = listOf("calendar")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val clock = clockFormat()
        val strata by slate.link.topics.calendar.value.collectAsStateWithLifecycle()
        val now = Instant.ofEpochMilli(rememberTick(30_000)).atZone(ZoneId.systemDefault())
        val entry = event.strata
        val details by produceState<EventDetails?>(null) {
            try {
                value = entry?.let { slate.link.details(it) }
            } catch (error: ActionFailed) {
                slate.notify(error.message.orEmpty(), false)
            }
        }
        val lastDay = if (event.ends > event.starts) event.ends.minusNanos(1) else event.ends
        Text(event.title, style = Type.title)
        Text(
            when {
                event.allDay && lastDay.toLocalDate() > event.starts.toLocalDate() -> "${longDay.format(event.starts)} to ${longDay.format(lastDay)}"
                event.allDay -> "${longDay.format(event.starts)}, all day"
                event.ends.toLocalDate() > event.starts.toLocalDate() -> "${longDay.format(event.starts)} ${clock.format(event.starts)} to ${longDay.format(event.ends)} ${clock.format(event.ends)}"
                event.ends > event.starts -> "${longDay.format(event.starts)}, ${clock.format(event.starts)} to ${clock.format(event.ends)}"
                else -> "${longDay.format(event.starts)}, ${clock.format(event.starts)}"
            },
        )
        Line(countdown(event, now), style = Type.headline)
        val calendar = event.feed?.calendar ?: strata?.calendars?.firstOrNull { it.id == (entry?.calendarId?.let { id -> "followed:$id" } ?: "strata") }?.name
        calendar?.let {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Dot(event.colour)
                Line(if (details?.repeatRule != null) "$it, repeats" else it, color = palette.muted)
            }
        }
        val location = details?.location?.ifEmpty { null } ?: event.location
        val description = plain(event.feed?.notes ?: details?.description.orEmpty())
        val call = event.callLink(details)
        location?.let {
            Text(it)
            TextButton("Open the map on the PC", Modifier.fillMaxWidth(), "pin") { slate.act("link") { put("url", mapLink(it)) } }
        }
        call?.let { TextButton("Join the call on the PC", Modifier.fillMaxWidth(), "camera", strong = true) { slate.act("link") { put("url", it) } } }
        if (description.isNotEmpty()) Text(description, color = palette.muted)
        val page = details?.page ?: event.feed?.link?.takeIf { it != call && it.startsWith("https://") }
        page?.let { TextButton("Open the event on the PC", Modifier.fillMaxWidth(), "monitor") { slate.act("link") { put("url", it) } } }
        val id = entry?.itemId
        when {
            entry == null || entry.kind == "external" -> Text("This calendar can only be read.", color = palette.muted)
            id == null || entry.kind != "event" && entry.kind != "task" -> Text("Change this one in Strata.", color = palette.muted)
            !strata.canWrite -> Text(READ_ONLY, color = palette.muted)
            event.task -> Task(id)
            else -> details?.let { Change(id, it) }
        }
    }

    @Composable
    private fun Change(id: String, details: EventDetails) {
        val sheets = LocalSheets.current
        val (_, change) = rememberChange()
        val series = details.repeatRule != null
        val shift = { days: Int, minutes: Int ->
            change("strata.shift", 1) {
                put("id", id)
                put("days", days)
                put("minutes", minutes)
            }
        }
        if (!series) {
            Heading("Move later")
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                if (!event.allDay) {
                    TextButton("15 min", Modifier.weight(1f)) { shift(0, 15) }
                    TextButton("1 hour", Modifier.weight(1f)) { shift(0, 60) }
                }
                TextButton("1 day", Modifier.weight(1f)) { shift(1, 0) }
                TextButton("1 week", Modifier.weight(1f)) { shift(7, 0) }
            }
        }
        TextButton(if (series) "Edit every time" else "Edit", Modifier.fillMaxWidth(), "edit") { sheets.open(EventEditor(id, details, event.starts.toLocalDate())) }
        TextButton("Guests", Modifier.fillMaxWidth(), "plus") { sheets.open(GuestSheet(id)) }
        HoldButton(if (series) "Hold to delete every time" else "Hold to delete", Modifier.fillMaxWidth(), "trash") { change("strata.delete", 1) { put("id", id) } }
    }

    @Composable
    private fun Task(id: String) {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val scope = rememberCoroutineScope()
        val (_, change) = rememberChange()
        var done by remember { mutableStateOf(false) }
        if (done) TextButton("Open it again", Modifier.fillMaxWidth(), "refresh") {
            scope.launch { if (slate.perform("strata.reopen") { put("id", id) }) done = false }
        }
        else TextButton("Mark done", Modifier.fillMaxWidth(), "check", strong = true) {
            scope.launch { if (slate.perform("strata.done") { put("id", id) }) done = true }
        }
        Heading("Move to")
        val time = event.starts.takeIf { !event.allDay }?.let { DateTimeFormatter.ofPattern("HH:mm").format(it) }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            listOf("Today" to 0L, "Tomorrow" to 1L, "In a week" to 7L).forEach { (name, days) ->
                TextButton(name, Modifier.weight(1f)) {
                    change("strata.move", 1) {
                        put("id", id)
                        put("date", "${LocalDate.now().plusDays(days)}")
                        time?.let { put("time", it) }
                    }
                }
            }
        }
        TextButton("Change the title, day or time", Modifier.fillMaxWidth(), "edit") { sheets.open(TaskEditor(event, event.starts.toLocalDate())) }
        HoldButton("Hold to delete", Modifier.fillMaxWidth(), "trash") { change("strata.delete", 1) { put("id", id) } }
    }
}

private class GuestSheet(private val id: String) : Sheet("Guests") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val scope = rememberCoroutineScope()
        var changes by remember { mutableIntStateOf(0) }
        var name by remember { mutableStateOf("") }
        var mail by remember { mutableStateOf("") }
        val details by produceState<EventDetails?>(null, changes) {
            try {
                value = slate.link.details(StrataEntry("", start = "", itemId = id))
            } catch (error: ActionFailed) {
                slate.notify(error.message.orEmpty(), false)
            }
        }
        details?.guests?.forEach { guest ->
            Line("${guest.name}, ${if (guest.response == "pending") "no answer" else guest.response}")
            HoldButton("Hold to remove ${guest.name}", Modifier.fillMaxWidth(), "trash") {
                scope.launch {
                    slate.perform("strata.uninvite") {
                        put("id", id)
                        put("guest", guest.id)
                    }
                    changes++
                }
            }
        }
        Heading("Add a guest")
        TextBox(name, "Name") { name = it }
        TextBox(mail, "Email, to be sent an invitation", keyboard = KeyboardType.Email) { mail = it }
        TextButton("Add guest", Modifier.fillMaxWidth(), "plus", enabled = name.isNotBlank()) {
            scope.launch {
                val added = slate.perform("strata.invite") {
                    put("id", id)
                    put("name", name.trim())
                    put("email", mail.trim())
                }
                if (added) {
                    name = ""
                    mail = ""
                    changes++
                }
            }
        }
        Text("Guests answer from their invitation. Strata cannot answer for you.", color = LocalPalette.current.muted)
    }
}

@Composable
private fun TimeSteppers(minute: Int, onChange: (Int) -> Unit) {
    val text = clockFormat().format(LocalDate.now().atStartOfDay().plusMinutes(minute.toLong()))
    val suffix = DateTimeFormatter.ofPattern("a").format(LocalDate.now().atStartOfDay().plusMinutes(minute.toLong()))
    val context = LocalContext.current
    val full = LocalUnits.current.is24Hour(context)
    val shown = if (full) text else "$text $suffix"
    val pick = { TimePickerDialog(context, { _, hour, past -> onChange(hour * 60 + past) }, minute / 60, minute % 60, full).show() }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        Box(Modifier.weight(1f)) { Stepper(shown, "hour", pick) { onChange(Math.floorMod(minute + it.toInt() * 60, 1_440)) } }
        Box(Modifier.weight(1f)) { Stepper("${minute % 60} min past", "quarter hour", pick) { onChange(Math.floorMod(minute + it.toInt() * 15, 1_440)) } }
    }
}

@Composable
private fun DaySteppers(date: LocalDate, onChange: (LocalDate) -> Unit) {
    val context = LocalContext.current
    val pick = { DatePickerDialog(context, { _, year, month, day -> onChange(LocalDate.of(year, month + 1, day)) }, date.year, date.monthValue - 1, date.dayOfMonth).show() }
    Stepper(longDay.format(date), "day", pick) { onChange(date.plusDays(it)) }
    Stepper(DateTimeFormatter.ofPattern("MMMM yyyy").format(date), "month", pick) { onChange(date.plusMonths(it)) }
}

private fun clockText(minute: Int) = "%02d:%02d".format(Locale.ROOT, minute / 60, minute % 60)

private fun minuteOf(time: String) = LocalTime.parse(time).toSecondOfDay() / 60

class EventEditor(private val id: String?, private val details: EventDetails, private val day: LocalDate) : Sheet(if (id == null) "New event" else "Edit event") {
    override val topics = listOf("calendar")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val (busy, change) = rememberChange()
        val strata by slate.link.topics.calendar.value.collectAsStateWithLifecycle()
        val started = details.startsOn?.let(LocalDate::parse) ?: day
        val extraDays = details.endsOn?.let { ChronoUnit.DAYS.between(started, LocalDate.parse(it)).toInt() } ?: 0
        val startMinute = details.startTime?.let(::minuteOf)
        var title by remember { mutableStateOf(details.title) }
        var date by remember { mutableStateOf(if (id == null && started == LocalDate.now() && LocalDateTime.now().hour == 23) started.plusDays(1) else started) }
        var allDay by remember { mutableStateOf(id != null && startMinute == null) }
        var minute by remember { mutableIntStateOf(startMinute ?: ((LocalDateTime.now().hour + 1) % 24) * 60) }
        var length by remember { mutableIntStateOf(if (id == null) 60 else details.endTime?.let { extraDays * 1_440 + minuteOf(it) - (startMinute ?: 0) } ?: 0) }
        var days by remember { mutableIntStateOf(extraDays + 1) }
        var location by remember { mutableStateOf(details.location) }
        var notes by remember { mutableStateOf(details.description) }
        var meeting by remember { mutableStateOf(details.meetingUrl.orEmpty()) }
        var repeat by remember { mutableStateOf(details.repeatRule.orEmpty()) }
        TextBox(title, "Title") { title = it }
        DaySteppers(date) { date = it }
        Options(listOf(false, true), allDay, { if (it) "All day" else "At a time" }) {
            allDay = it
            if (!it && length == 0) length = 60
        }
        if (allDay) Stepper(if (days == 1) "1 day" else "$days days", "end") { days = (days + it.toInt()).coerceIn(1, 31) }
        else {
            TimeSteppers(minute) { minute = it }
            Stepper(if (length == 0) "No end time" else "Lasts ${span(length.toLong())}", "end") { length = maxOf(15, length + it.toInt() * 15) }
            details.timeZone?.takeIf { it != ZoneId.systemDefault().id }?.let { Text("Times are in $it.", color = LocalPalette.current.muted) }
        }
        TextBox(location, "Place") { location = it }
        TextBox(meeting, "Call link, starting with https://", keyboard = KeyboardType.Uri) { meeting = it }
        TextBox(notes, "Notes", lines = 4) { notes = it }
        Heading("Repeats")
        val choices = if (repeats.any { it.first == repeat }) repeats else repeats + (repeat to "As it is")
        Options(choices, choices.first { it.first == repeat }, { it.second }) { repeat = it.first }
        val targets = strata?.goesTo.orEmpty()
        if (id == null && targets.isNotEmpty()) {
            Heading("New events go to")
            targets.forEach { target -> Choice(target.name, target.default, Modifier.fillMaxWidth()) { slate.act("strata.default") { put("id", target.id) } } }
        }
        TextButton("Save", Modifier.fillMaxWidth(), "check", strong = true, enabled = title.isNotBlank() && !busy) {
            change("strata.event", if (id == null) 1 else 2) {
                id?.let { put("id", it) }
                put("title", title.trim())
                put("date", "$date")
                if (allDay) put("endDate", "${date.plusDays(days - 1L)}")
                else {
                    put("time", clockText(minute))
                    put("endDate", "${date.plusDays((minute + length) / 1_440L)}")
                    if (length > 0) put("endTime", clockText((minute + length) % 1_440))
                }
                put("location", location)
                if (notes != details.description) put("notes", notes)
                if (meeting != details.meetingUrl.orEmpty()) put("meetingUrl", meeting)
                if (repeat != details.repeatRule.orEmpty()) put("repeat", repeat)
                if (id == null) put("zone", ZoneId.systemDefault().id)
            }
        }
    }
}

class TaskEditor(private val task: Event?, private val day: LocalDate) : Sheet(if (task == null) "New task" else "Change task") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val scope = rememberCoroutineScope()
        val was = task?.takeIf { !it.allDay }?.let { it.starts.hour * 60 + it.starts.minute }
        var title by remember { mutableStateOf(task?.title.orEmpty()) }
        var date by remember { mutableStateOf(day) }
        var minute by remember { mutableStateOf(was) }
        var busy by remember { mutableStateOf(false) }
        TextBox(title, "Title") { title = it }
        DaySteppers(date) { date = it }
        Options(listOf(false, true), minute != null, { if (it) "At a time" else "Any time" }) { minute = if (it) 9 * 60 else null }
        minute?.let { TimeSteppers(it) { picked -> minute = picked } }
        TextButton("Save", Modifier.fillMaxWidth(), "check", strong = true, enabled = title.isNotBlank() && !busy) {
            busy = true
            val id = task?.strata?.itemId
            val due: JsonObjectBuilder.() -> Unit = {
                put("date", "$date")
                minute?.let { put("time", clockText(it)) }
            }
            scope.launch {
                val saved = if (id == null) slate.perform("strata.create") {
                    put("title", title.trim())
                    due()
                } else {
                    val renamed = title.trim() == task.title || slate.perform("strata.rename") {
                        put("id", id)
                        put("title", title.trim())
                    }
                    renamed && (date == day && minute == was || slate.perform("strata.move") {
                        put("id", id)
                        due()
                    })
                }
                if (saved) repeat(if (task == null) 1 else 2) { sheets.back() }
                busy = false
            }
        }
    }
}

class CalendarSettingsSheet : Sheet("Calendars and reminders") {
    override val topics = listOf("calendar")

    @Composable
    override fun ColumnScope.Content() = CalendarSources()
}

@Composable
fun ReminderBanner() {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val clock = clockFormat()
    val ringing by slate.reminders.ringing.collectAsStateWithLifecycle()
    val event = ringing.firstOrNull() ?: return
    val now = Instant.ofEpochMilli(rememberTick(15_000)).atZone(ZoneId.systemDefault())
    val call = event.callLink(rememberDetails(event))
    LaunchedEffect(event) {
        delay(Duration.between(Instant.now(), event.starts.toInstant()).toMillis() + 300_000)
        slate.reminders.dismiss()
    }
    Row(Modifier.fillMaxWidth().background(palette.ink).padding(horizontal = 24.dp, vertical = 16.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Glyph("bell", tint = palette.onInk, size = 32.dp)
        Column(Modifier.weight(1f)) {
            Line(event.title, style = Type.title, color = palette.onInk)
            Line(listOfNotNull("${countdown(event, now)}, ${clock.format(event.starts)}", event.location).joinToString(", "), style = Type.strong, color = palette.onInk)
        }
        call?.let { link -> TextButton("Join on the PC", icon = "camera") { slate.act("link") { put("url", link) } } }
        TextButton("Dismiss", onClick = slate.reminders::dismiss)
    }
}
