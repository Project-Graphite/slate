package com.projectgraphite.slate

import com.projectgraphite.slate.calendar.Event
import com.projectgraphite.slate.calendar.countdown
import com.projectgraphite.slate.calendar.due
import com.projectgraphite.slate.calendar.mapLink
import com.projectgraphite.slate.calendar.meetingLink
import com.projectgraphite.slate.calendar.plain
import com.projectgraphite.slate.calendar.ringKey
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.time.LocalDate
import java.time.ZoneId

class CalendarTest {
    private val starts = LocalDate.of(2026, 12, 22).atTime(14, 0).atZone(ZoneId.of("Africa/Cairo"))
    private val event = Event("Review", starts, starts.plusHours(1), allDay = false)

    @Test
    fun aReminderRingsOnceWithinItsLeadTime() {
        val at = { minutes: Long -> starts.minusMinutes(minutes).toInstant() }
        assertNull(due(listOf(event), at(11), 10, emptySet()))
        assertEquals(event, due(listOf(event), at(10), 10, emptySet()))
        assertNull(due(listOf(event), at(10), 10, setOf(event.ringKey)))
        assertNull(due(listOf(event), at(-5), 10, emptySet()))
        assertNull(due(listOf(event.copy(allDay = true)), at(5), 10, emptySet()))
    }

    @Test
    fun theCountdownSaysWhatIsLeft() {
        assertEquals("In 1 d 2 h", countdown(event, starts.minusHours(26)))
        assertEquals("In 1 h 30 min", countdown(event, starts.minusMinutes(90)))
        assertEquals("Now, 30 min left", countdown(event, starts.plusMinutes(30)))
        assertEquals("Over", countdown(event, starts.plusHours(1)))
    }

    @Test
    fun aCallLinkIsFoundAndAPlaceBecomesAMap() {
        assertEquals("https://meet.google.com/abc-defg-hij", meetingLink("Room 2", "<a href=\"https://meet.google.com/abc-defg-hij\">Join</a>."))
        assertNull(meetingLink("https://example.com/agenda"))
        assertEquals("https://example.com/map", mapLink("https://example.com/map"))
        assertEquals("https://www.google.com/maps/search/?api=1&query=Room+2%2C+HQ", mapLink("Room 2, HQ"))
        assertEquals("One\ntwo & three", plain("<p>One</p><b>two</b> &amp; three"))
    }
}
