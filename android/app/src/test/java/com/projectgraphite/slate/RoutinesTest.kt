package com.projectgraphite.slate

import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.link.JobState
import com.projectgraphite.slate.link.PcRule
import com.projectgraphite.slate.link.RulesState
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.routineReady
import com.projectgraphite.slate.widgets.words
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class RoutinesTest {
    @Test
    fun rulesFromThePcAreReadAndSentBackWhole() {
        val state = wire.decodeFromString<RulesState>(
            """{"paused":null,"holding":[{"id":"a","since":5}],"rules":[{"id":"a","name":"Meeting","on":true,"when":{"kind":"mic","name":"","value":null,"not":false,"of":[]},"then":[{"kind":"dim","run":null,"key":null}],"after":[],"hold":0,"keep":null,"rest":0,"back":false,"says":"When"}]}""",
        )
        assertEquals("Meeting", state.held.single().name)
        assertEquals("mic", state.rules[0].`when`?.kind)
        val sent = wire.encodeToString(PcRule.serializer(), state.rules[0])
        assertTrue(sent, "\"when\"" in sent && "\"back\":false" in sent)
    }

    @Test
    fun aJobSaysWhereItStands() {
        assertEquals("Up on 3000", JobState("a", "Site", server = true, state = "running", port = 3000, open = true).words())
        assertEquals("Failed after 2 min", JobState("a", "Tests", state = "failed", took = 150_000).words())
        assertEquals("Port 3000 is busy", JobState("a", "Site", port = 3000, open = true).words())
    }

    @Test
    fun aRoutineKeyKnowsWhetherItNeedsAHold() {
        val command = KeyAction.Do("command", buildJsonObject { put("name", "Deploy"); put("confirm", true) })
        assertEquals(true, routineReady(command)?.careful)
        assertNull(routineReady(KeyAction.Do("keys", buildJsonObject { put("keys", "f5") })))
        assertNull(routineReady(KeyAction.Do("command", buildJsonObject { put("other", JsonPrimitive(1)) })))
    }
}
