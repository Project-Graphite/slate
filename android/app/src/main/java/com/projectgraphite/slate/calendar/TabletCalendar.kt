package com.projectgraphite.slate.calendar

import android.Manifest
import android.content.ContentUris
import android.content.ContentValues
import android.content.Context
import android.content.pm.PackageManager
import android.database.ContentObserver
import android.database.Cursor
import android.provider.CalendarContract
import com.projectgraphite.slate.link.ActionFailed
import android.provider.CalendarContract.Attendees
import android.provider.CalendarContract.Calendars
import android.provider.CalendarContract.Events
import android.provider.CalendarContract.Instances
import androidx.core.content.edit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.transform
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.withContext
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZoneOffset

data class DeviceCalendar(val id: Long, val name: String, val account: String, val colour: Int, val writable: Boolean, val primary: Boolean)

data class Guest(val name: String, val response: String)

data class Details(
    val description: String = "",
    val location: String = "",
    val link: String? = null,
    val calendar: DeviceCalendar? = null,
    val repeats: Boolean = false,
    val guests: List<Guest> = emptyList(),
    val answer: Int? = null,
)

data class Draft(
    val title: String,
    val date: LocalDate,
    val minute: Int,
    val minutes: Int,
    val allDay: Boolean,
    val location: String,
    val description: String?,
    val calendar: Long,
) {
    val days get() = maxOf(1, minutes / 1_440)
}

class TabletCalendar(private val context: Context, scope: CoroutineScope) {
    private val saved = context.getSharedPreferences("calendar", Context.MODE_PRIVATE)
    private val allowed = MutableStateFlow(isAllowed())
    private val off = MutableStateFlow(saved.getStringSet("hidden", emptySet()).orEmpty().map(String::toLong).toSet())
    private val ahead = MutableStateFlow(saved.getInt("lead", 10))
    private val ringing = MutableStateFlow(saved.getBoolean("sound", true))
    val hidden: StateFlow<Set<Long>> = off
    val lead: StateFlow<Int> = ahead
    val sound: StateFlow<Boolean> = ringing

    @OptIn(ExperimentalCoroutinesApi::class)
    val events: StateFlow<List<Event>?> = combine(allowed, off, ::Pair)
        .flatMapLatest { (granted, _) ->
            if (granted) changes().conflate().transform {
                val today = LocalDate.now()
                emit(read(today.minusDays(37), today.plusDays(45)))
                delay(2_000)
            }.flowOn(Dispatchers.IO)
            else flowOf(null)
        }
        .stateIn(scope, SharingStarted.WhileSubscribed(5_000), emptyList<Event>().takeIf { allowed.value })

    fun recheck() {
        allowed.value = isAllowed()
    }

    fun show(calendar: Long, shown: Boolean) {
        off.update { if (shown) it - calendar else it + calendar }
        saved.edit { putStringSet("hidden", off.value.map(Long::toString).toSet()) }
    }

    fun remindBefore(minutes: Int) {
        ahead.value = minutes
        saved.edit { putInt("lead", minutes) }
    }

    fun ring(on: Boolean) {
        ringing.value = on
        saved.edit { putBoolean("sound", on) }
    }

    fun mayWrite() = context.checkSelfPermission(Manifest.permission.WRITE_CALENDAR) == PackageManager.PERMISSION_GRANTED

    private fun isAllowed() = context.checkSelfPermission(Manifest.permission.READ_CALENDAR) == PackageManager.PERMISSION_GRANTED

    private fun changes(): Flow<Unit> = callbackFlow {
        val observer = object : ContentObserver(null) {
            override fun onChange(selfChange: Boolean) {
                trySend(Unit)
            }
        }
        context.contentResolver.registerContentObserver(CalendarContract.CONTENT_URI, true, observer)
        trySend(Unit)
        awaitClose { context.contentResolver.unregisterContentObserver(observer) }
    }

    private fun <T> Cursor?.rows(row: (Cursor) -> T): List<T> =
        this?.use { rows -> generateSequence { rows.takeIf { it.moveToNext() } }.map(row).toList() }.orEmpty()

    suspend fun between(from: LocalDate, to: LocalDate): List<Event> = withContext(Dispatchers.IO) { if (allowed.value) read(from, to) else emptyList() }

    private fun read(from: LocalDate, to: LocalDate): List<Event> {
        val zone = ZoneId.systemDefault()
        val columns = arrayOf(
            Instances.TITLE, Instances.BEGIN, Instances.END, Instances.ALL_DAY, Instances.EVENT_LOCATION, Instances.SELF_ATTENDEE_STATUS,
            Instances.EVENT_ID, Instances.CALENDAR_ID, Instances.DISPLAY_COLOR,
        )
        return Instances.query(context.contentResolver, columns, from.atStartOfDay(zone).toInstant().toEpochMilli(), to.plusDays(1).atStartOfDay(zone).toInstant().toEpochMilli())
            .rows { row ->
                if (row.getInt(5) == Attendees.ATTENDEE_STATUS_DECLINED || row.getLong(7) in off.value) null
                else {
                    val allDay = row.getInt(3) == 1
                    val time = { column: Int ->
                        val at = Instant.ofEpochMilli(row.getLong(column))
                        if (allDay) at.atZone(ZoneOffset.UTC).toLocalDate().atStartOfDay(zone) else at.atZone(zone)
                    }
                    val location = row.getString(4)?.takeIf(String::isNotBlank)
                    Event(row.getString(0) ?: "Busy", time(1), time(2), allDay, location, location = location, device = DeviceEvent(row.getLong(6), row.getLong(1)), colour = row.getInt(8))
                }
            }
            .filterNotNull()
    }

    suspend fun calendars(): List<DeviceCalendar> = withContext(Dispatchers.IO) { if (allowed.value) readCalendars() else emptyList() }

    private fun readCalendars(): List<DeviceCalendar> = context.contentResolver.query(
        Calendars.CONTENT_URI,
        arrayOf(Calendars._ID, Calendars.CALENDAR_DISPLAY_NAME, Calendars.ACCOUNT_NAME, Calendars.CALENDAR_COLOR, Calendars.CALENDAR_ACCESS_LEVEL, Calendars.OWNER_ACCOUNT),
        "${Calendars.VISIBLE}=1", null, Calendars.CALENDAR_DISPLAY_NAME,
    ).rows {
        DeviceCalendar(it.getLong(0), it.getString(1).orEmpty(), it.getString(2).orEmpty(), it.getInt(3), it.getInt(4) >= Calendars.CAL_ACCESS_CONTRIBUTOR, it.getString(5) == it.getString(2))
    }

    suspend fun details(event: DeviceEvent): Details = withContext(Dispatchers.IO) {
        val columns = arrayOf(Events.DESCRIPTION, Events.EVENT_LOCATION, Events.CALENDAR_ID, Events.RRULE, Events.SELF_ATTENDEE_STATUS)
        context.contentResolver.query(uri(event.id), columns, null, null, null).rows { row ->
            val calendar = readCalendars().firstOrNull { it.id == row.getLong(2) }
            val guests = context.contentResolver.query(
                Attendees.CONTENT_URI,
                arrayOf(Attendees.ATTENDEE_NAME, Attendees.ATTENDEE_EMAIL, Attendees.ATTENDEE_STATUS),
                "${Attendees.EVENT_ID}=?", arrayOf("${event.id}"), null,
            ).rows { Guest(it.getString(0)?.takeIf(String::isNotBlank) ?: it.getString(1).orEmpty(), response(it.getInt(2))) to it.getString(1) }
            Details(
                description = plain(row.getString(0).orEmpty()),
                location = row.getString(1).orEmpty(),
                link = meetingLink(row.getString(1).orEmpty(), row.getString(0).orEmpty()),
                calendar = calendar,
                repeats = !row.getString(3).isNullOrEmpty(),
                guests = guests.map { it.first },
                answer = row.getInt(4).takeIf { calendar?.writable == true && guests.size > 1 && guests.any { it.second.equals(calendar.account, true) } },
            )
        }.firstOrNull() ?: Details()
    }

    suspend fun create(draft: Draft): String = write {
        val values = values(draft).apply { put(Events.CALENDAR_ID, draft.calendar) }
        val made = context.contentResolver.insert(Events.CONTENT_URI, values)
        "Added “${draft.title}”".takeIf { made != null && title(ContentUris.parseId(made)) == draft.title }
    }

    suspend fun change(event: DeviceEvent, repeats: Boolean, draft: Draft): String = write {
        val values = values(draft)
        val changed = if (repeats) {
            values.remove(Events.DTEND)
            values.put(Events.DURATION, if (draft.allDay) "P${draft.days}D" else "PT${draft.minutes}M")
            values.put(Events.ORIGINAL_INSTANCE_TIME, event.begin)
            context.contentResolver.insert(ContentUris.withAppendedId(Events.CONTENT_EXCEPTION_URI, event.id), values)?.let(ContentUris::parseId)
        } else event.id.takeIf { context.contentResolver.update(uri(it), values, null, null) == 1 }
        "Saved “${draft.title}”".takeIf { changed != null && title(changed) == draft.title }
    }

    suspend fun delete(event: DeviceEvent, onlyThis: Boolean, title: String): String = write {
        val done = if (onlyThis) context.contentResolver.insert(
            ContentUris.withAppendedId(Events.CONTENT_EXCEPTION_URI, event.id),
            ContentValues().apply {
                put(Events.ORIGINAL_INSTANCE_TIME, event.begin)
                put(Events.STATUS, Events.STATUS_CANCELED)
            },
        ) != null
        else context.contentResolver.delete(uri(event.id), null, null) == 1
        "Deleted “$title”".takeIf { done }
    }

    suspend fun answer(event: DeviceEvent, account: String, status: Int): String = write {
        val changed = context.contentResolver.update(
            Attendees.CONTENT_URI,
            ContentValues().apply { put(Attendees.ATTENDEE_STATUS, status) },
            "${Attendees.EVENT_ID}=? AND ${Attendees.ATTENDEE_EMAIL}=? COLLATE NOCASE",
            arrayOf("${event.id}", account),
        )
        "You answered ${response(status).lowercase()}".takeIf { changed > 0 }
    }

    private suspend fun write(change: () -> String?): String = withContext(Dispatchers.IO) {
        try {
            change() ?: throw ActionFailed(REFUSED)
        } catch (_: SecurityException) {
            throw ActionFailed("Allow Calendar for Slate in Android's settings")
        } catch (_: IllegalArgumentException) {
            throw ActionFailed(REFUSED)
        }
    }

    private fun uri(id: Long) = ContentUris.withAppendedId(Events.CONTENT_URI, id)

    private fun title(id: Long) = context.contentResolver.query(uri(id), arrayOf(Events.TITLE), null, null, null).rows { it.getString(0) }.firstOrNull()

    private fun values(draft: Draft) = ContentValues().apply {
        val zone = if (draft.allDay) ZoneOffset.UTC else ZoneId.systemDefault()
        val starts = draft.date.atStartOfDay(zone).plusMinutes(if (draft.allDay) 0 else draft.minute.toLong())
        val ends = if (draft.allDay) starts.plusDays(draft.days.toLong()) else starts.plus(Duration.ofMinutes(draft.minutes.toLong()))
        put(Events.TITLE, draft.title)
        put(Events.DTSTART, starts.toInstant().toEpochMilli())
        put(Events.DTEND, ends.toInstant().toEpochMilli())
        put(Events.EVENT_TIMEZONE, if (draft.allDay) "UTC" else ZoneId.systemDefault().id)
        put(Events.ALL_DAY, if (draft.allDay) 1 else 0)
        put(Events.EVENT_LOCATION, draft.location)
        draft.description?.let { put(Events.DESCRIPTION, it) }
    }

    private fun response(status: Int) = when (status) {
        Attendees.ATTENDEE_STATUS_ACCEPTED -> "Yes"
        Attendees.ATTENDEE_STATUS_DECLINED -> "No"
        Attendees.ATTENDEE_STATUS_TENTATIVE -> "Maybe"
        else -> "No answer"
    }
}

private const val REFUSED = "Google Calendar did not take the change. Try it in the Calendar app."
