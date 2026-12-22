package com.projectgraphite.slate.calendar

import com.projectgraphite.slate.link.EventDetails
import com.projectgraphite.slate.link.FeedEntry
import com.projectgraphite.slate.link.StrataCalendar
import com.projectgraphite.slate.link.StrataEntry
import java.net.URLEncoder
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime

data class Event(
    val title: String,
    val starts: ZonedDateTime,
    val ends: ZonedDateTime,
    val allDay: Boolean,
    val detail: String? = null,
    val location: String? = null,
    val colour: Int? = null,
    val strata: StrataEntry? = null,
    val feed: FeedEntry? = null,
) {
    fun covers(day: LocalDate) = starts.toLocalDate() <= day && (if (ends > starts) ends.minusNanos(1) else ends).toLocalDate() >= day

    val task get() = strata?.kind == "task"
}

fun agenda(strata: StrataCalendar?, zone: ZoneId = ZoneId.systemDefault()): List<Event> =
    (strata?.events.orEmpty().map { it.toEvent(zone) } + strata?.feeds.orEmpty().map { it.toEvent(zone) })
        .distinctBy { Triple(it.title.trim().lowercase(), it.starts.toInstant(), it.allDay) }
        .sortedWith(compareBy({ it.starts.toInstant() }, { !it.allDay }))

fun colourOf(text: String?): Int? = text?.removePrefix("#")?.toIntOrNull(16)?.let { it or (0xFF shl 24) }

fun StrataEntry.toEvent(zone: ZoneId): Event {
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
        location = location,
        colour = colourOf(colour),
        strata = this,
    )
}

fun FeedEntry.toEvent(zone: ZoneId): Event {
    val starts = if (allDay) LocalDate.parse(start).atStartOfDay(zone) else Instant.parse(start).atZone(zone)
    return Event(
        title = title,
        starts = starts,
        ends = if (allDay) LocalDate.parse(end ?: start).plusDays(1).atStartOfDay(zone) else end?.let { Instant.parse(it).atZone(zone) } ?: starts,
        allDay = allDay,
        detail = location?.ifEmpty { null } ?: calendar,
        location = location?.ifEmpty { null },
        colour = colourOf(colour),
        feed = this,
    )
}

private val webLink = Regex("""https://[^\s<>"']+""")
private val callHosts = listOf("meet.google.com", "zoom.us", "teams.microsoft.com", "teams.live.com", "webex.com", "whereby.com", "meet.jit.si", "discord.gg", "slack.com/huddle")

fun meetingLink(vararg texts: String): String? {
    val links = texts.flatMap { text -> webLink.findAll(text).map { it.value.trimEnd('.', ',', ')') }.toList() }
    return links.firstOrNull { link -> callHosts.any(link::contains) }
}

fun Event.callLink(details: EventDetails? = null): String? = details?.meetingUrl
    ?: meetingLink(details?.location?.ifEmpty { null } ?: location.orEmpty(), details?.description?.ifEmpty { null } ?: feed?.notes.orEmpty(), feed?.link.orEmpty())

fun mapLink(place: String): String = if (webLink.matches(place)) place else "https://www.google.com/maps/search/?api=1&query=${URLEncoder.encode(place, "UTF-8")}"

private val tags = Regex("<[^>]+>")
private val breaks = Regex("(?i)<br\\s*/?>|</p>|</li>")

fun plain(text: String) = text.replace(breaks, "\n").replace(tags, "").replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&").trim()

fun span(minutes: Long) = when {
    minutes < 60 -> "$minutes min"
    minutes < 1_440 -> "${minutes / 60} h ${minutes % 60} min"
    else -> "${minutes / 1_440} d ${minutes % 1_440 / 60} h"
}

fun countdown(event: Event, now: ZonedDateTime): String = when {
    now >= event.ends && event.ends > event.starts || event.allDay && now >= event.ends -> "Over"
    now >= event.starts -> if (event.allDay || event.ends <= event.starts) "Now" else "Now, ${span((Duration.between(now, event.ends).seconds + 59) / 60)} left"
    else -> "In ${span((Duration.between(now, event.starts).seconds + 59) / 60)}"
}
