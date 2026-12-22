package com.projectgraphite.slate

import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.link.NewsItem
import com.projectgraphite.slate.link.Pushed
import com.projectgraphite.slate.link.Websites
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.TouchGate
import com.projectgraphite.slate.widgets.amount
import com.projectgraphite.slate.widgets.converted
import com.projectgraphite.slate.widgets.gaugeFraction
import com.projectgraphite.slate.widgets.newsShown
import com.projectgraphite.slate.widgets.pageFor
import com.projectgraphite.slate.widgets.permitted
import com.projectgraphite.slate.widgets.pushedLook
import com.projectgraphite.slate.widgets.pushedText
import com.projectgraphite.slate.widgets.withScript
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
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
    fun aWidgetOfOnesOwnActsOnceAfterATouchAndOnlyIfListed() {
        var now = 0L
        val gate = TouchGate { now }
        assertFalse(gate.take())
        gate.touch()
        now = 1_000
        assertTrue(gate.take())
        assertFalse(gate.take())
        gate.touch()
        now = 3_000
        assertFalse(gate.take())
        assertTrue(permitted(listOf("sonar.*", "media.toggle"), "sonar.mute"))
        assertFalse(permitted(listOf("sonar.*", "media.toggle"), "media.next"))
        assertFalse(permitted(listOf("sonar.*"), "sonarx.mute"))
        assertFalse(permitted(emptyList(), "media.toggle"))
    }

    @Test
    fun theBridgeComesBeforeThePagesOwnScripts() {
        assertEquals("<!doctype html><script>a()</script>\n<p>", withScript("<!DOCTYPE html>\n<p>", "a()"))
        assertEquals("<!doctype html><script>x=\"<\\/script>\"</script><p>", withScript("<p>", "x=\"</script>\""))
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

    @Test
    fun aPushedValuePicksItsLook() {
        val number = Pushed(value = JsonPrimitive(72.0))
        assertEquals("number", pushedLook(number, "auto"))
        assertEquals("72", pushedText(number))
        assertEquals("gauge", pushedLook(number.copy(max = 100.0), "auto"))
        assertEquals(0.72f, gaugeFraction(number.copy(max = 100.0))!!, 0.001f)
        assertEquals(0.5f, gaugeFraction(Pushed(progress = 50.0))!!, 0.001f)
        assertEquals("light", pushedLook(Pushed(value = JsonPrimitive(true)), "auto"))
        assertEquals("text", pushedLook(Pushed(value = JsonPrimitive("done")), "auto"))
        assertEquals("text", pushedLook(number, "text"))
    }

    @Test
    fun moneyKeepsUsefulDigits() {
        assertEquals("123,457", amount(123_456.7))
        assertEquals("1,234.50", amount(1_234.5))
        assertEquals("1.10", amount(1.1))
        assertEquals("1.0856", amount(1.0856))
        assertEquals("0.00001234", amount(0.00001234))
        assertEquals(2.0, converted(4.0, 4.0, 2.0), 0.0)
    }

    @Test
    fun aSiteThatWasNeverCheckedIsStillRead() {
        val read = wire.decodeFromString(Websites.serializer(), """{"setup":true,"sites":[{"id":"a","name":"x","up":null,"history":null,"since":null,"new":1}]}""")
        assertNull(read.sites.single().up)
    }
}
