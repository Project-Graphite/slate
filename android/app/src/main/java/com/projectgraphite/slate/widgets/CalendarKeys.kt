package com.projectgraphite.slate.widgets

import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.calendar.mapLink
import com.projectgraphite.slate.calendar.meetingLink
import java.time.Instant
import java.time.ZoneId
import kotlinx.serialization.json.JsonPrimitive
import com.projectgraphite.slate.ui.rememberTick

val calendarKeys = listOf(
    Ready("Calendar", "Next event", "calendar", does("link", "url" to JsonPrimitive("https://calendar.google.com"), "about" to JsonPrimitive("next")), topics = { listOf(calendar) }) {
        val events = rememberAgenda()
        val lead by calendar.lead.collectAsStateWithLifecycle()
        val clock = clockFormat()
        val now = Instant.ofEpochMilli(rememberTick(30_000)).atZone(ZoneId.systemDefault())
        val next = remember(events, now) { events.firstOrNull { !it.allDay && !it.task && it.ends > now && it.starts < now.plusDays(7) } }
        next?.let {
            val running = it.starts <= now
            val day = if (it.starts.toLocalDate() == now.toLocalDate()) "" else "${it.starts.dayOfWeek.name.take(3).lowercase().replaceFirstChar(Char::uppercase)} "
            Face(
                on = running || it.starts <= now.plusMinutes(lead.coerceAtLeast(0).toLong()),
                label = "$day${clock.format(it.starts)} ${it.title}",
                since = it.starts.toInstant().toEpochMilli().takeIf { running },
                tap = (meetingLink(it.location.orEmpty()) ?: it.location?.let(::mapLink))?.let(KeyAction::Link),
            )
        }
    },
)
