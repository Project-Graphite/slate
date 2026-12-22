package com.projectgraphite.slate.calendar

import com.projectgraphite.slate.link.StrataCalendar
import com.projectgraphite.slate.link.StrataEntry
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime

data class Event(val title: String, val starts: ZonedDateTime, val ends: ZonedDateTime, val allDay: Boolean, val detail: String? = null) {
    fun covers(day: LocalDate) = starts.toLocalDate() <= day && (if (ends > starts) ends.minusNanos(1) else ends).toLocalDate() >= day
}

fun agenda(strata: StrataCalendar?, tablet: List<Event>?, zone: ZoneId = ZoneId.systemDefault()): List<Event> =
    (strata?.events.orEmpty().map { it.toEvent(zone) } + tablet.orEmpty())
        .distinctBy { Triple(it.title.trim().lowercase(), it.starts.toInstant(), it.allDay) }
        .sortedWith(compareBy({ it.starts.toInstant() }, { !it.allDay }))

private fun StrataEntry.toEvent(zone: ZoneId): Event {
    val starts = if (allDay) LocalDate.parse(start).atStartOfDay(zone) else Instant.parse(start).atZone(zone)
    return Event(
        title = title,
        starts = starts,
        ends = if (allDay) LocalDate.parse(end ?: start).plusDays(1).atStartOfDay(zone) else end?.let { Instant.parse(it).atZone(zone) } ?: starts,
        allDay = allDay,
        detail = when (kind) {
            "event", "external" -> location
            else -> kind.replaceFirstChar(Char::uppercase)
        },
    )
}
