package com.projectgraphite.slate

import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.MOD_FILTERS
import com.projectgraphite.slate.board.MOD_WIDGET
import com.projectgraphite.slate.board.decodeBoard
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.plan
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.BarsRow
import com.projectgraphite.slate.link.ChooseRow
import com.projectgraphite.slate.link.HeadRow
import com.projectgraphite.slate.link.LineRow
import com.projectgraphite.slate.link.ModView
import com.projectgraphite.slate.link.NumbersRow
import com.projectgraphite.slate.link.TextRow
import com.projectgraphite.slate.link.VoiceAnswer
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.link.WriteRow
import com.projectgraphite.slate.link.filtersOf
import com.projectgraphite.slate.link.pressReply
import com.projectgraphite.slate.link.read
import com.projectgraphite.slate.link.understood
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.link.written
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class ModTest {
    private fun view(said: String) = wire.decodeFromString<ModView>(said)

    private fun titles(view: ModView, filters: String) = view.shown(filtersOf(filters)).map {
        when (it) {
            is HeadRow -> it.head
            is LineRow -> it.title
            else -> "?"
        }
    }

    @Test
    fun everyRowIsReadAndWhatIsUnknownIsLeftOut() {
        val topics = Topics()
        topics.accept(
            "mod.coding-agents.sessions",
            wire.parseToJsonElement(
                """{"note":"2 working","later":true,"rows":[
                    {"head":"Now"},{"title":"Slate","bar":0.5,"press":{"id":1},"buttons":[{"title":"Stop","hold":true,"later":1}],"later":1},
                    {"text":"a","as":"diff"},{"numbers":[{"name":"Today","value":3},{"name":"Week","value":"12 M"}]},
                    {"bars":[{"name":"Mon","value":12.5,"said":"12.5 M"}]},{"write":{"hint":"Say","press":1}},
                    {"choose":{"id":"q","from":[{"id":"a","title":"A"}],"own":true}},
                    {"sparkline":[1,2]},{"title":{"not":"text"}},7,null
                ],"buttons":[{"title":"Refresh","press":"r"}]}""",
            ),
        )
        val read = topics.view("coding-agents/sessions").value.value!!
        assertEquals(
            listOf(HeadRow::class, LineRow::class, TextRow::class, NumbersRow::class, BarsRow::class, WriteRow::class, ChooseRow::class),
            read.shown(emptyMap()).map { it::class },
        )
        assertEquals("diff", (read.shown(emptyMap())[2] as TextRow).look)
        assertEquals("Refresh", read.buttons.single().title)
        topics.reset()
        assertNull(topics.view("coding-agents/sessions").value.value)
    }

    @Test
    fun aFilterKeepsItsOwnRowsAndThoseOfNobody() {
        val read = view("""{"rows":[{"title":"A","of":{"agent":"claude"}},{"title":"B","of":{"agent":"codex"}},{"title":"C"}]}""")
        assertEquals(listOf("A", "B", "C"), titles(read, ""))
        assertEquals(listOf("A", "C"), titles(read, "agent=claude"))
        assertEquals(mapOf("agent" to "claude", "kind" to "a=b"), filtersOf("agent=claude&kind=a=b&empty=&odd"))
        assertEquals("agent=claude&project=slate", written(mapOf("agent" to "claude", "project" to "slate")))
    }

    @Test
    fun aHeadingThatNothingFollowsIsLeftOut() {
        val read = view("""{"rows":[{"head":"Empty"},{"head":"Claude"},{"title":"A","of":{"agent":"claude"}},{"head":"Codex"},{"title":"B","of":{"agent":"codex"}},{"head":"End"}]}""")
        assertEquals(listOf("Claude", "A", "Codex", "B"), titles(read, ""))
        assertEquals(listOf("Claude", "A"), titles(read, "agent=claude"))
    }

    @Test
    fun aReplyToAPressCanSayReplaceAndClose() {
        val reply = pressReply(wire.parseToJsonElement("""{"say":"Stopped","view":{"title":"Done"},"close":true}"""))
        assertEquals(listOf("Stopped", "Done", true), listOf(reply.say, reply.view?.title, reply.close))
        assertNull(pressReply(wire.parseToJsonElement("null")).view)
        assertNull(pressReply(wire.parseToJsonElement("\"Sent\"")).say)
    }

    @Test
    fun aNoticeThatCannotBeReadLeavesTheOthers() {
        val topics = Topics()
        topics.accept("asking", wire.parseToJsonElement("""{"asking":[{"id":7,"mod":"coding-agents","title":"Allow?","quiet":true},{"title":"No id"}]}"""))
        assertEquals(listOf("coding-agents/7"), topics.asking.value.value!!.notices.map { it.name })
    }

    @Test
    fun whatCannotBeReadIsNothingInsteadOfAnError() {
        listOf("null", "{}", """[{"not":"text"}]""").forEach { assertNull(wire.parseToJsonElement(it).understood<List<String>>()) }
        assertThrows(ActionFailed::class.java) { wire.parseToJsonElement("null").read<ModView>() }
        assertEquals("", wire.parseToJsonElement("""{"then":[],"maybe":[{"say":"lights"}],"text":null}""").read<VoiceAnswer>().text)
    }

    @Test
    fun theWidgetsThatBecameModsStayWhereTheyWere() {
        val tiles = """[
            {"kind":"AGENTS","x":0,"y":0,"w":8,"h":8,"name":"Mine","options":{"agent":"claude","recent":"1","look":"outline"}},
            {"kind":"LIMITS","x":8,"y":0,"w":4,"h":4,"options":{"agent":"all"}},
            {"kind":"STACK","x":12,"y":0,"stack":[{"kind":"TOKENS","x":0,"y":0}]}
        ]"""
        val (agents, limits, stack) = decodeBoard("""{"pages":[{"name":"Home","tiles":$tiles}]}""").pages.single().tiles
        assertEquals(listOf(Kind.MOD, Kind.MOD, Kind.MOD), listOf(agents, limits, stack.stack.single()).map { it.kind })
        assertEquals(listOf("coding-agents/sessions", "coding-agents/limits", "lattice/tokens"), listOf(agents, limits, stack.stack.single()).map { it[MOD_WIDGET] })
        assertEquals(listOf(8, 8, 4, 4), listOf(agents.w, agents.h, limits.w, limits.h))
        assertEquals("Mine", agents.name)
        assertEquals("agent=claude", agents[MOD_FILTERS])
        assertEquals("", limits[MOD_FILTERS])
        assertEquals(setOf("widget", "filters", "look"), agents.options.keys)
    }

    @Test
    fun aWidgetSavedAtItsOldDefaultSizeKeepsIt() {
        val tiles = """[{"kind":"AGENTS","x":0,"y":0},{"kind":"LIMITS","x":8,"y":0},{"kind":"TOKENS","x":8,"y":4}]"""
        val read = decodeBoard("""{"pages":[{"name":"Home","tiles":$tiles}]}""").pages.single().tiles
        assertEquals(listOf(8 to 8, 4 to 4, 4 to 4), read.map { it.w to it.h })
    }

    @Test
    fun aModTileIsWatchedByItsOwnTopic() {
        val tile = decodeBoard("""{"pages":[{"name":"Home","tiles":[{"kind":"AGENTS","x":0,"y":0}]}]}""").pages.single().tiles
        assertTrue(Topics().plan(tile, slow = false).keys.containsAll(setOf("mods", "mod.coding-agents.sessions")))
    }
}
