package com.projectgraphite.slate

import com.projectgraphite.slate.calendar.Event
import com.projectgraphite.slate.calendar.agenda
import com.projectgraphite.slate.link.FeedEntry
import com.projectgraphite.slate.link.StrataCalendar
import com.projectgraphite.slate.link.StrataEntry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDate
import java.time.ZoneId

class AgendaTest {
    private val cairo = ZoneId.of("Africa/Cairo")
    private val day = LocalDate.of(2026, 12, 22)

    private fun strata(vararg entries: StrataEntry) = StrataCalendar("on", entries.toList())

    @Test
    fun anEventKnownToGoogleAndStrataIsShownOnce() {
        val google = Event("Standup", day.atTime(11, 0).atZone(cairo), day.atTime(11, 15).atZone(cairo), allDay = false)
        val merged = agenda(strata(StrataEntry("standup ", "external", start = "2026-12-22T09:00:00.000Z", end = "2026-12-22T09:15:00.000Z")), listOf(google), cairo)
        assertEquals(1, merged.size)
        assertEquals(google.starts, merged.single().starts)
    }

    @Test
    fun wholeDaysComeFirstAndCoverEveryDayTheyLast() {
        val trip = StrataEntry("Trip", allDay = true, start = "2026-12-22", end = "2026-12-24")
        val merged = agenda(strata(StrataEntry("Early", start = "2026-12-21T22:00:00Z"), trip), null, cairo)
        assertEquals(listOf("Trip", "Early"), merged.map { it.title })
        assertTrue((0L..2L).all { merged[0].covers(day.plusDays(it)) })
        assertFalse(merged[0].covers(day.plusDays(3)))
        assertTrue(merged[1].covers(day))
        assertFalse(merged[1].covers(day.plusDays(1)))
    }

    @Test
    fun aTaskSaysThatItIsOne() = assertEquals("Task", agenda(strata(StrataEntry("Pay", "task", allDay = true, start = "2026-12-22")), null, cairo).single().detail)

    @Test
    fun calendarLinksJoinTheAgendaWithWholeDays() {
        val feed = FeedEntry("Trip", start = "2026-12-23", end = "2026-12-24", allDay = true, calendar = "Family")
        val event = agenda(StrataCalendar(feeds = listOf(feed)), null, cairo).single()
        assertTrue(event.covers(LocalDate.parse("2026-12-24")))
        assertFalse(event.covers(LocalDate.parse("2026-12-25")))
        assertEquals("Family", event.detail)
    }
}
