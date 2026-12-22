package com.projectgraphite.slate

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
    fun anEventKnownToStrataAndACalendarLinkIsShownOnce() {
        val feed = FeedEntry("Standup", start = "2026-12-22T09:00:00Z", end = "2026-12-22T09:15:00Z", calendar = "Work")
        val entry = StrataEntry("standup ", "external", start = "2026-12-22T09:00:00.000Z", end = "2026-12-22T09:15:00.000Z")
        val merged = agenda(StrataCalendar("on", listOf(entry), feeds = listOf(feed)), cairo)
        assertEquals(listOf(entry), merged.map { it.strata })
    }

    @Test
    fun wholeDaysComeFirstAndCoverEveryDayTheyLast() {
        val trip = StrataEntry("Trip", allDay = true, start = "2026-12-22", end = "2026-12-24")
        val merged = agenda(strata(StrataEntry("Early", start = "2026-12-21T22:00:00Z"), trip), cairo)
        assertEquals(listOf("Trip", "Early"), merged.map { it.title })
        assertTrue((0L..2L).all { merged[0].covers(day.plusDays(it)) })
        assertFalse(merged[0].covers(day.plusDays(3)))
        assertTrue(merged[1].covers(day))
        assertFalse(merged[1].covers(day.plusDays(1)))
    }

    @Test
    fun aTaskSaysThatItIsOne() = assertEquals("Task", agenda(strata(StrataEntry("Pay", "task", allDay = true, start = "2026-12-22")), cairo).single().detail)

    @Test
    fun calendarLinksJoinTheAgendaWithWholeDays() {
        val feed = FeedEntry("Trip", start = "2026-12-23", end = "2026-12-24", allDay = true, calendar = "Family")
        val event = agenda(StrataCalendar(feeds = listOf(feed)), cairo).single()
        assertTrue(event.covers(LocalDate.parse("2026-12-24")))
        assertFalse(event.covers(LocalDate.parse("2026-12-25")))
        assertEquals("Family", event.detail)
    }
}
