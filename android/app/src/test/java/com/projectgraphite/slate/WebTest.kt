package com.projectgraphite.slate

import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.link.NewsItem
import com.projectgraphite.slate.widgets.newsShown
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

    @Test
    fun newsIsFilteredByKindSourceAndUnread() {
        val items = listOf(
            NewsItem(id = "1", source = "Daily", group = "Work", kind = "feed"),
            NewsItem(id = "2", source = "Hacker News", kind = "hn", read = true),
        )
        assertEquals(listOf("1"), newsShown(items, "feed", "", false).map { it.id })
        assertEquals(listOf("1"), newsShown(items, "all", " work ", false).map { it.id })
        assertEquals(listOf("1"), newsShown(items, "all", "", true).map { it.id })
        assertEquals(2, newsShown(items, "all", "", false).size)
    }
}
