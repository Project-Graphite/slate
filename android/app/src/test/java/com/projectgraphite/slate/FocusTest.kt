package com.projectgraphite.slate

import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.TIMER_SHOWS
import com.projectgraphite.slate.board.candidates
import com.projectgraphite.slate.board.decodeBoard
import com.projectgraphite.slate.board.defaultBoard
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.tools.Held
import com.projectgraphite.slate.tools.Phase
import com.projectgraphite.slate.tools.Pomodoro
import com.projectgraphite.slate.tools.whileFocused
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class FocusTest {
    @Test
    fun aFocusWithAnOpenEndCountsUpAndOneWithALengthCountsDown() {
        val long = Pomodoro().begun(50, 1_000)
        assertTrue(long.running)
        assertEquals("50:00", long.reading(1_000))
        assertEquals(20 * 60_000L, long.passed(1_000 + 20 * 60_000L))
        val open = Pomodoro().begun(0, 1_000)
        assertTrue(open.running && open.open)
        assertEquals("0:00", open.reading(1_000))
        assertEquals("20:00", open.reading(1_000 + 20 * 60_000L))
        assertEquals("5:00", open.copy(since = 0, left = 5 * 60_000L).reading(9_000_000))
        assertTrue(open.ended().idle && long.ended().idle)
    }

    @Test
    fun messagesWaitOnlyWhileAFocusRuns() {
        val focus = Pomodoro().begun(25, 0)
        assertTrue(focus.quiet(1))
        assertFalse(focus.quiet(25 * 60_000L))
        assertFalse(focus.copy(endsAt = 0, left = 60_000).quiet(1))
        assertFalse(focus.copy(phase = Phase.BREAK).quiet(1))
        assertTrue(Pomodoro().begun(0, 1).quiet(900 * 60_000L))
    }

    @Test
    fun whatWaitedIsToldOnceAlsoAfterARestart() {
        val file = File.createTempFile("focus", ".json").apply { delete() }
        Held(file).run {
            keep("Mail\nAnna wrote")
            keep("The mouse is low")
            keep("Mail\nAnna wrote")
        }
        val news = Held(file).take()
        assertEquals("The mouse is low\nMail, Anna wrote", whileFocused(news)!!.text)
        assertEquals(emptyList<String>(), Held(file).take())
        assertNull(whileFocused(emptyList()))
    }

    @Test
    fun aLongListIsCutToTheNewestAndSaysSo() {
        val card = whileFocused((1..9).map { "Message $it" })!!
        assertEquals((4..9).map { "Message $it" } + "And 3 earlier", card.text.lines())
        assertTrue(card.lasts)
    }

    @Test
    fun aPomodoroWidgetBecomesTheFocusWidget() {
        val timer = """"kind":"TIMER","x":0,"y":0,"w":3,"h":4"""
        val tiles = """{$timer,"id":"p","name":"Deep","options":{"shows":"pomodoro","text":"115","presets":"5"}},{$timer,"id":"t","options":{"shows":"stopwatch"}},{"kind":"STACK","x":4,"y":0,"stack":[{$timer,"id":"s","options":{"shows":"pomodoro"}}]}"""
        val (focus, watch, stack) = decodeBoard("""{"pages":[{"name":"Home","tiles":[$tiles]}]}""").pages.single().tiles
        assertEquals(Kind.FOCUS, focus.kind)
        assertEquals("p" to "Deep", focus.id to focus.name)
        assertEquals(mapOf("text" to "115"), focus.options)
        assertEquals(Kind.TIMER to "stopwatch", watch.kind to watch[TIMER_SHOWS])
        assertEquals(listOf(Kind.FOCUS), stack.stack.map { it.kind })
    }

    @Test
    fun aRunningFocusIsTheClockInUse() {
        val topics = Topics()
        topics.accept("timers", Json.parseToJsonElement("""{"pomodoro":{"since":5,"length":0}}"""))
        assertEquals(Kind.FOCUS, topics.candidates(defaultBoard()).first().tile.kind)
        topics.accept("timers", Json.parseToJsonElement("""{"pomodoro":{"length":1500000}}"""))
        assertFalse(topics.candidates(defaultBoard()).any { it.tile.kind == Kind.FOCUS })
    }
}
