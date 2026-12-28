package com.projectgraphite.slate

import com.projectgraphite.slate.board.Results
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class NoticeTest {
    @Test
    fun `a card stays long enough to be read whatever is saved`() {
        assertEquals(6_000, readingTime("The PC is away", worked = false, least = 2))
        assertEquals(6_000, readingTime("Discord: Sam", worked = null, least = 2))
        assertEquals(3_000, readingTime("Copied", worked = true, least = 2))
        assertEquals(10_000, readingTime("Copied", worked = true, least = 10))
        assertEquals(9_200, readingTime("a".repeat(120), worked = false, least = 2))
        assertEquals(15_000, readingTime("a".repeat(900), worked = null, least = 2))
    }

    @Test
    fun `what worked follows the setting and what did not always shows`() {
        val shown = { worked: Boolean? -> Results.entries.filter { Notice("Text", worked).pops(it, emptyList(), emptyList()) } }
        assertEquals(listOf(Results.TABLET, Results.BOTH), shown(true))
        assertEquals(Results.entries, shown(false))
        assertEquals(Results.entries, shown(null))
    }

    @Test
    fun `the same text shows once and comes back later`() {
        val first = Notice("Connect to the PC to make changes", false, popped = true, at = 50_000)
        val again = { at: Long -> first.copy(popped = false, at = at) }
        assertFalse(again(90_000).pops(Results.PC, listOf(first), listOf(first)))
        assertFalse(again(59_000).pops(Results.PC, listOf(first), emptyList()))
        assertTrue(again(60_000).pops(Results.PC, listOf(first, again(59_000)), emptyList()))
        assertTrue(Notice("Changes need Steam", false, at = 51_000).pops(Results.PC, listOf(first), listOf(first)))
    }
}
