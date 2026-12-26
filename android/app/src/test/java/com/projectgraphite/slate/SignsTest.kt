package com.projectgraphite.slate

import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Sign
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.board.signals
import com.projectgraphite.slate.link.Topics
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SignsTest {
    private val topics = Topics()

    private fun sign(kind: Kind, topic: String, said: String): Sign? {
        topics.accept(topic, Json.parseToJsonElement(said))
        return topics.signals(kind).single().sign
    }

    @Test
    fun aPageShowsWhatPlaysWorksOrRunsHot() {
        assertEquals(Sign.ON, sign(Kind.MEDIA, "media", """{"playing":true}"""))
        assertNull(sign(Kind.MEDIA, "media", """{"playing":false}"""))
        assertNull(sign(Kind.GRAPH, "stats", """{"cpu":100.0,"cpuTemp":70,"gpu":{"load":100,"temp":70}}"""))
        assertEquals(Sign.CALLS, sign(Kind.GRAPH, "stats", """{"cpuTemp":95}"""))
    }

    @Test
    fun aSignOnlyReadsWhatItsWidgetReads() {
        Kind.entries.forEach { kind ->
            val shown = topics.shows(kind).map { it.key }
            topics.signals(kind).forEach { assertTrue("$kind ${it.topic}", it.topic in shown || kind in setOf(Kind.GRAPH, Kind.PROCESSES)) }
        }
    }
}
