package com.projectgraphite.slate

import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.widgets.pageFor
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class WebTest {
    @Test
    fun aPageIsFoundByNameNumberOrStep() {
        val pages = listOf(Page("a", "Home", emptyList()), Page("b", "Stocks", emptyList()), Page("c", "2", emptyList()))
        assertEquals("b", pageFor(pages, "a", "stocks"))
        assertEquals("c", pageFor(pages, "a", "2"))
        assertEquals("c", pageFor(pages, "a", "3"))
        assertEquals("a", pageFor(pages, "c", "next"))
        assertEquals("c", pageFor(pages, "a", "prev"))
        assertNull(pageFor(pages, "a", "nowhere"))
    }

}
