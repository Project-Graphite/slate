package com.projectgraphite.slate.ui

import android.Manifest
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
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
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.calendar.Details
import com.projectgraphite.slate.calendar.DeviceCalendar
import com.projectgraphite.slate.calendar.Draft
import com.projectgraphite.slate.calendar.Event
import com.projectgraphite.slate.calendar.Guest
import com.projectgraphite.slate.calendar.agenda
import com.projectgraphite.slate.calendar.countdown
import com.projectgraphite.slate.calendar.mapLink
import com.projectgraphite.slate.calendar.meetingLink
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.FeedEntry
import com.projectgraphite.slate.link.StrataCalendar
import com.projectgraphite.slate.link.StrataEntry
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.CalendarSources
import com.projectgraphite.slate.widgets.clockFormat
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.YearMonth
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.TextStyle
import java.time.temporal.WeekFields
import java.util.Locale

private const val MONTHS = 2_400
private val longDay = DateTimeFormatter.ofPattern("EEEE d MMMM")

private val StrataCalendar?.canWrite get() = this?.strata == "on" && writable
private const val READ_ONLY = "The Strata token can only read. On the PC, disconnect Strata, make a token that can change items and connect it."

@Composable
private fun rememberWriter(): (suspend () -> String) -> Unit {
    val slate = LocalSlate.current
    var waiting by remember { mutableStateOf<(suspend () -> String)?>(null) }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed ->
        val work = waiting
        if (allowed && work != null) slate.tell(work) else slate.notify("Allow Calendar for Slate in Android's settings")
    }
    return { work ->
        if (slate.calendar.mayWrite()) slate.tell(work)
        else {
            waiting = work
            permission.launch(Manifest.permission.WRITE_CALENDAR)
        }
    }
}

@Composable
private fun Dot(colour: Int?) = Box(Modifier.size(8.dp).background(colour?.let(::Color) ?: LocalPalette.current.muted, CircleShape))

@Composable
private fun Stepper(text: String, name: String, onStep: (Long) -> Unit) = Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
    GlyphButton("back", "Earlier $name") { onStep(-1) }
    Box(Modifier.weight(1f), Alignment.Center) { Line(text, style = Type.strong) }
    GlyphButton("forward", "Later $name") { onStep(1) }
}

class MonthSheet(private val start: LocalDate? = null, private val numbered: Boolean = false) : Sheet("Calendar", wide = true, scrolls = false) {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val scope = rememberCoroutineScope()
        val strata by slate.link.topics.calendar.value.collectAsStateWithLifecycle()
        val tablet by slate.calendar.events.collectAsStateWithLifecycle()
        val today = LocalDate.now()
        val weeks = WeekFields.of(Locale.getDefault())
        val pager = rememberPagerState(MONTHS / 2 + ((start ?: today).let { (it.year - today.year) * 12 + it.monthValue - today.monthValue })) { MONTHS }
        val monthAt = { page: Int -> YearMonth.from(today).plusMonths(page - MONTHS / 2L) }
        val month = monthAt(pager.currentPage)
        var picked by remember { mutableStateOf(start ?: today) }
        val selected = if (YearMonth.from(picked) == month) picked else if (month == YearMonth.from(today)) today else month.atDay(1)
        val loaded = remember { mutableStateMapOf<YearMonth, List<Event>>() }
        Row(Modifier.weight(1f).fillMaxWidth(), Arrangement.spacedBy(20.dp)) {
            Column(Modifier.weight(1.4f).fillMaxHeight()) {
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
                    if (numbered) Box(Modifier.width(28.dp))
                    (0L..6L).forEach { day ->
                        Box(Modifier.weight(1f), Alignment.Center) {
                            Line(today.with(weeks.dayOfWeek(), 1).plusDays(day).dayOfWeek.getDisplayName(TextStyle.SHORT, Locale.getDefault()), style = Type.small, color = palette.muted)
                        }
                    }
                }
                HorizontalPager(pager, Modifier.weight(1f).fillMaxWidth()) { page ->
                    val shown = monthAt(page)
                    val first = shown.atDay(1).with(weeks.dayOfWeek(), 1)
                    LaunchedEffect(shown, strata, tablet) {
                        val last = first.plusDays(41)
                        val held = strata?.takeIf { it.strata == "on" }
                        val known = held?.from?.let { it <= "$first" && "$last" < held.to.orEmpty() } == true
                        val entries = if (held == null || known) held else try {
                            val more = slate.link.act("agenda.range") {
                                put("from", "$first")
                                put("to", "${last.plusDays(1)}")
                            }
                            StrataCalendar("on", wire.decodeFromJsonElement(ListSerializer(StrataEntry.serializer()), more))
                        } catch (_: ActionFailed) {
                            held
                        }
                        val inWindow = first >= today.minusDays(37) && last <= today.plusDays(44)
                        val withFeeds = if (inWindow) entries else try {
                            val more = slate.link.act("calendars.range") {
                                put("from", "$first")
                                put("to", "${last.plusDays(1)}")
                            }
                            (entries ?: StrataCalendar()).copy(feeds = wire.decodeFromJsonElement(ListSerializer(FeedEntry.serializer()), more))
                        } catch (_: ActionFailed) {
                            entries
                        }
                        loaded[shown] = agenda(withFeeds, slate.calendar.between(first, last))
                    }
                    Column(Modifier.fillMaxSize()) {
                        (0L..5L).forEach { week ->
                            val monday = first.plusWeeks(week)
                            Row(Modifier.weight(1f).fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                                if (numbered) Line("${monday.get(weeks.weekOfWeekBasedYear())}", Modifier.width(28.dp), Type.small, palette.faint)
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
            Column(Modifier.weight(1f).fillMaxHeight(), Arrangement.spacedBy(8.dp)) {
                Line(longDay.format(selected), style = Type.headline)
                val planned = loaded[month].orEmpty().filter { it.covers(selected) }
                LazyColumn(Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (planned.isEmpty()) item { Line("Nothing is planned", color = palette.muted) }
                    items(planned) { event ->
                        val clock = clockFormat()
                        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                            Dot(event.colour)
                            Choice(event.title, false, Modifier.weight(1f), if (event.allDay) "All day" else "${clock.format(event.starts)} to ${clock.format(event.ends)}") { sheets.open(EventSheet(event)) }
                        }
                    }
                }
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                    if (tablet != null) TextButton("New event", Modifier.weight(1f), "plus") { sheets.open(EventEditor(null, Details(), selected)) }
                    if (strata.canWrite) TextButton("New task", Modifier.weight(1f), "check") { sheets.open(TaskEditor(null, selected)) }
                }
                TextButton("Calendars and reminders", Modifier.fillMaxWidth(), "settings") { sheets.open(CalendarSettingsSheet()) }
            }
        }
    }
}

private data class Extra(val description: String = "", val location: String = "", val link: String? = null, val guests: List<Guest> = emptyList())

private fun extra(found: JsonElement): Extra {
    val entry = found as? JsonObject ?: return Extra()
    val text = { key: String -> (entry[key] as? kotlinx.serialization.json.JsonPrimitive)?.takeIf { it.isString }?.content.orEmpty() }
    return Extra(
        text("description"),
        text("location"),
        text("meetingUrl").ifEmpty { null },
        (entry["guests"])?.jsonArray?.map { it.jsonObject }?.map { Guest(it["name"]?.jsonPrimitive?.content.orEmpty(), it["response"]?.jsonPrimitive?.content.orEmpty().replaceFirstChar(Char::uppercase)) }.orEmpty(),
    )
}

class EventSheet(private val event: Event) : Sheet(if (event.task) "Task" else "Event") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val clock = clockFormat()
        val strata by slate.link.topics.calendar.value.collectAsStateWithLifecycle()
        val write = rememberWriter()
        val now = Instant.ofEpochMilli(rememberTick(30_000)).atZone(ZoneId.systemDefault())
        val details by produceState<Details?>(null) { event.device?.let { value = slate.calendar.details(it) } }
        val more by produceState(Extra()) {
            val entry = event.strata ?: return@produceState
            try {
                value = extra(
                    slate.link.act("agenda.details") {
                        put("kind", entry.kind)
                        entry.itemId?.let { put("id", it) }
                        entry.calendarId?.let { put("calendarId", it) }
                        entry.uid?.let { put("uid", it) }
                    },
                )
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
        details?.calendar?.let {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Dot(it.colour)
                Line(if (details?.repeats == true) "${it.name}, repeats" else it.name, color = palette.muted)
            }
        }
        val location = details?.location?.ifEmpty { null } ?: more.location.ifEmpty { null } ?: event.location
        val description = details?.description?.ifEmpty { null } ?: event.feed?.notes ?: more.description
        val call = details?.link ?: more.link ?: meetingLink(location.orEmpty(), description, event.feed?.link.orEmpty())
        event.feed?.let { Line(it.calendar, color = palette.muted) }
        location?.let {
            Text(it)
            TextButton("Open the map on the PC", Modifier.fillMaxWidth(), "pin") { slate.act("link") { put("url", mapLink(it)) } }
        }
        call?.let { TextButton("Join the call on the PC", Modifier.fillMaxWidth(), "camera", strong = true) { slate.act("link") { put("url", it) } } }
        if (description.isNotEmpty()) Text(description, color = palette.muted)
        val guests = details?.guests?.ifEmpty { null } ?: more.guests
        if (guests.isNotEmpty()) {
            Heading("Guests")
            guests.forEach { Line("${it.name}, ${it.response.lowercase()}") }
        }
        val device = event.device
        val found = details
        val calendar = found?.calendar
        if (device != null && found != null && calendar != null) {
            found.answer?.let { answer ->
                Heading("Are you going")
                Options(listOf(1, 4, 2), answer, { if (it == 1) "Yes" else if (it == 4) "Maybe" else "No" }) { status ->
                    write { slate.calendar.answer(device, calendar.account, status) }
                    sheets.back()
                }
            }
            if (calendar.writable) Change(found, calendar, write)
            else Hint("This calendar can only be read")
        }
        val entry = event.strata
        val id = entry?.itemId
        if (event.task && id != null) Task(id, strata)
        else if (entry != null) Hint("Change this one in Strata")
        event.feed?.let { feed ->
            feed.link?.takeIf { it != call && it.startsWith("https://") }?.let { link -> TextButton("Open the event on the PC", Modifier.fillMaxWidth(), "monitor") { slate.act("link") { put("url", link) } } }
            Hint("This calendar can only be read")
        }
    }

    @Composable
    private fun Change(details: Details, calendar: DeviceCalendar, write: (suspend () -> String) -> Unit) {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val device = event.device ?: return
        val move = { days: Long, minutes: Long ->
            val starts = event.starts.plusDays(days).plusMinutes(minutes)
            val draft = draftOf(event, details, calendar.id).copy(date = starts.toLocalDate(), minute = starts.hour * 60 + starts.minute, description = null)
            write { slate.calendar.change(device, details.repeats, draft) }
            sheets.back()
        }
        Heading(if (details.repeats) "Move this one later" else "Move later")
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            if (!event.allDay) {
                TextButton("15 min", Modifier.weight(1f)) { move(0, 15) }
                TextButton("1 hour", Modifier.weight(1f)) { move(0, 60) }
            }
            TextButton("1 day", Modifier.weight(1f)) { move(1, 0) }
            TextButton("1 week", Modifier.weight(1f)) { move(7, 0) }
        }
        TextButton(if (details.repeats) "Edit this one" else "Edit", Modifier.fillMaxWidth(), "edit") { sheets.open(EventEditor(event, details, event.starts.toLocalDate())) }
        if (details.repeats) HoldButton("Hold to delete this one", Modifier.fillMaxWidth(), "trash") {
            write { slate.calendar.delete(device, true, event.title) }
            sheets.back()
        }
        HoldButton(if (details.repeats) "Hold to delete all of them" else "Hold to delete", Modifier.fillMaxWidth(), "trash") {
            write { slate.calendar.delete(device, false, event.title) }
            sheets.back()
        }
    }

    @Composable
    private fun Task(id: String, strata: StrataCalendar?) {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        var done by remember { mutableStateOf(false) }
        if (!strata.canWrite) return Text(READ_ONLY, color = LocalPalette.current.muted)
        if (done) TextButton("Open it again", Modifier.fillMaxWidth(), "refresh") {
            slate.act("strata.reopen") { put("id", id) }
            done = false
        }
        else TextButton("Mark done", Modifier.fillMaxWidth(), "check", strong = true) {
            slate.act("strata.done") { put("id", id) }
            done = true
        }
        Heading("Move to")
        val time = event.starts.takeIf { !event.allDay }?.let { DateTimeFormatter.ofPattern("HH:mm").format(it) }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            listOf("Today" to 0L, "Tomorrow" to 1L, "In a week" to 7L).forEach { (name, days) ->
                TextButton(name, Modifier.weight(1f)) {
                    slate.act("strata.move") {
                        put("id", id)
                        put("date", "${LocalDate.now().plusDays(days)}")
                        time?.let { put("time", it) }
                    }
                    sheets.back()
                }
            }
        }
        TextButton("Pick a date and time", Modifier.fillMaxWidth(), "calendar") { sheets.open(TaskEditor(event, event.starts.toLocalDate())) }
    }
}

private fun draftOf(event: Event, details: Details, calendar: Long) = Draft(
    event.title,
    event.starts.toLocalDate(),
    event.starts.hour * 60 + event.starts.minute,
    if (event.allDay) Duration.between(event.starts.toLocalDate().atStartOfDay(), event.ends.toLocalDate().atStartOfDay()).toDays().toInt() * 1_440 else Duration.between(event.starts, event.ends).toMinutes().toInt(),
    event.allDay,
    details.location,
    details.description,
    calendar,
)

@Composable
private fun TimeSteppers(minute: Int, onChange: (Int) -> Unit) {
    val text = clockFormat().format(LocalDate.now().atStartOfDay().plusMinutes(minute.toLong()))
    val suffix = DateTimeFormatter.ofPattern("a").format(LocalDate.now().atStartOfDay().plusMinutes(minute.toLong()))
    val shown = if (android.text.format.DateFormat.is24HourFormat(androidx.compose.ui.platform.LocalContext.current)) text else "$text $suffix"
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        Box(Modifier.weight(1f)) { Stepper(shown, "hour") { onChange(Math.floorMod(minute + it.toInt() * 60, 1_440)) } }
        Box(Modifier.weight(1f)) { Stepper("${minute % 60} min past", "quarter hour") { onChange(Math.floorMod(minute + it.toInt() * 15, 1_440)) } }
    }
}

class EventEditor(private val event: Event?, private val details: Details, private val day: LocalDate) : Sheet(if (event == null) "New event" else "Edit event") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val write = rememberWriter()
        val calendars by produceState<List<DeviceCalendar>>(emptyList()) { value = slate.calendar.calendars().filter { it.writable } }
        var draft by remember {
            mutableStateOf(
                if (event != null) draftOf(event, details, details.calendar?.id ?: 0)
                else Draft("", day, ((LocalDateTime.now().hour + 1) % 24) * 60, 60, false, "", "", 0),
            )
        }
        val calendar = draft.calendar.takeIf { it != 0L } ?: (calendars.firstOrNull { it.primary } ?: calendars.firstOrNull())?.id
        TextBox(draft.title, "Title") { draft = draft.copy(title = it) }
        Stepper(longDay.format(draft.date), "day") { draft = draft.copy(date = draft.date.plusDays(it)) }
        Stepper(DateTimeFormatter.ofPattern("MMMM yyyy").format(draft.date), "month") { draft = draft.copy(date = draft.date.plusMonths(it)) }
        Options(listOf(false, true), draft.allDay, { if (it) "All day" else "At a time" }) { draft = draft.copy(allDay = it, minutes = if (it) 1_440 else 60) }
        if (draft.allDay) Stepper(if (draft.days == 1) "1 day" else "${draft.days} days", "end") { draft = draft.copy(minutes = maxOf(1, draft.days + it.toInt()) * 1_440) }
        else {
            TimeSteppers(draft.minute) { draft = draft.copy(minute = it) }
            Stepper("Lasts ${com.projectgraphite.slate.calendar.span(draft.minutes.toLong())}", "end") { draft = draft.copy(minutes = maxOf(15, draft.minutes + it.toInt() * 15)) }
        }
        TextBox(draft.location, "Place or link") { draft = draft.copy(location = it) }
        TextBox(draft.description.orEmpty(), "Notes", lines = 4) { draft = draft.copy(description = it) }
        if (event == null) {
            Heading("Calendar")
            calendars.forEach { Choice(it.name, it.id == calendar, Modifier.fillMaxWidth(), it.account) { draft = draft.copy(calendar = it.id) } }
            if (calendars.isEmpty()) Hint("No calendar on this tablet can be changed")
        }
        TextButton("Save", Modifier.fillMaxWidth(), "check", strong = true, enabled = draft.title.isNotBlank() && calendar != null) {
            val saved = draft.copy(title = draft.title.trim(), calendar = calendar ?: return@TextButton, description = draft.description?.takeIf { event == null || it != details.description })
            val device = event?.device
            write { if (device == null) slate.calendar.create(saved) else slate.calendar.change(device, details.repeats, saved) }
            sheets.back()
            if (event != null) sheets.back()
        }
    }
}

class TaskEditor(private val task: Event?, private val day: LocalDate) : Sheet(if (task == null) "New task" else "Move task") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        var title by remember { mutableStateOf("") }
        var date by remember { mutableStateOf(day) }
        var minute by remember { mutableStateOf(task?.takeIf { !it.allDay }?.let { it.starts.hour * 60 + it.starts.minute }) }
        if (task == null) TextBox(title, "Title") { title = it }
        else Text(task.title, style = Type.headline)
        Stepper(longDay.format(date), "day") { date = date.plusDays(it) }
        Stepper(DateTimeFormatter.ofPattern("MMMM yyyy").format(date), "month") { date = date.plusMonths(it) }
        Options(listOf(false, true), minute != null, { if (it) "At a time" else "Any time" }) { minute = if (it) 9 * 60 else null }
        minute?.let { TimeSteppers(it) { picked -> minute = picked } }
        TextButton("Save", Modifier.fillMaxWidth(), "check", strong = true, enabled = task != null || title.isNotBlank()) {
            val id = task?.strata?.itemId
            slate.act(if (task == null) "strata.create" else "strata.move") {
                if (id == null) put("title", title.trim()) else put("id", id)
                put("date", "$date")
                minute?.let { put("time", "%02d:%02d".format(Locale.ROOT, it / 60, it % 60)) }
            }
            sheets.back()
            if (task != null) sheets.back()
        }
    }
}

class CalendarSettingsSheet : Sheet("Calendars and reminders") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val hidden by slate.calendar.hidden.collectAsStateWithLifecycle()
        val lead by slate.calendar.lead.collectAsStateWithLifecycle()
        val sound by slate.calendar.sound.collectAsStateWithLifecycle()
        val tablet by slate.calendar.events.collectAsStateWithLifecycle()
        val calendars by produceState<List<DeviceCalendar>>(emptyList(), tablet == null) { value = slate.calendar.calendars() }
        Heading("Remind before an event")
        Options(listOf(-1, 0, 5, 10, 30), lead, { if (it < 0) "Off" else if (it == 0) "At start" else "$it min" }, onChoose = slate.calendar::remindBefore)
        Heading("Reminder sound")
        Options(listOf(true, false), sound, { if (it) "On" else "Off" }, onChoose = slate.calendar::ring)
        if (calendars.isNotEmpty()) Heading("Shown calendars")
        calendars.forEach {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Dot(it.colour)
                Choice(it.name, it.id !in hidden, Modifier.weight(1f), it.account) { slate.calendar.show(it.id, it.id in hidden) }
            }
        }
        CalendarSources()
    }
}

@Composable
fun ReminderBanner() {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val clock = clockFormat()
    val ringing by slate.reminders.ringing.collectAsStateWithLifecycle()
    val event = ringing ?: return
    val now = Instant.ofEpochMilli(rememberTick(15_000)).atZone(ZoneId.systemDefault())
    val call by produceState<String?>(null, event) { value = meetingLink(event.location.orEmpty()) ?: event.device?.let { slate.calendar.details(it).link } }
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
