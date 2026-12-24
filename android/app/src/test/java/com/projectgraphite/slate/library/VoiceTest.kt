package com.projectgraphite.slate.library

import com.projectgraphite.slate.link.VoiceAnswer
import com.projectgraphite.slate.link.VoiceCommand
import com.projectgraphite.slate.link.VoiceGuess
import com.projectgraphite.slate.link.VoiceState
import com.projectgraphite.slate.link.wire
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class VoiceTest {
    @Test
    fun `the device's own English is tried first`() {
        assertEquals(listOf("en-AU", "en-GB", "en-US"), englishes("en-AU"))
        assertEquals(listOf("en-US", "en-GB"), englishes("en-US"))
        assertEquals(listOf("en-GB", "en-US"), englishes("ar-EG"))
    }

    @Test
    fun `what is said after a pause joins what came before`() {
        assertEquals(listOf("call Sam", "call some"), continued(emptyList(), listOf("call Sam", "call some")))
        assertEquals(listOf("remind me to call Sam"), continued(listOf("remind me to", "remind me two"), listOf("call Sam")))
        assertEquals(listOf("next song"), continued(listOf("next song"), emptyList()))
    }

    @Test
    fun `the shortcut is shown only when it works`() {
        assertEquals("Ctrl + Alt + V", VoiceState(keys = "ctrl+alt+v").shortcut)
        assertNull(VoiceState(keys = "ctrl+alt+v", trouble = "taken").shortcut)
        assertNull(VoiceState().shortcut)
    }

    @Test
    fun `an answer says what was done, what is asked or what is near`() {
        val done = wire.decodeFromString<VoiceAnswer>("""{"text":"show agents","did":"Agents","then":[{"kind":"page","label":"Agents","text":"","level":"","page":"p2","device":"","run":null,"key":null}]}""")
        assertEquals("p2", done.then.single().page)
        assertNull(done.sure)
        assertEquals("Shut down the PC", wire.decodeFromString<VoiceAnswer>("""{"text":"shut down","sure":"Shut down the PC"}""").sure)
        val near = wire.decodeFromString<VoiceAnswer>("""{"text":"lights","maybe":[{"name":"Lights on","say":"lights on"},{"name":"Set the volume","say":"volume {number}"}]}""")
        assertEquals(listOf(true, false), near.maybe.map(VoiceGuess::whole))
    }

    @Test
    fun `the commands of the PC are read and a new one is sent whole`() {
        val state = wire.decodeFromString<VoiceState>("""{"commands":[{"id":"next","group":"Music and sound","name":"Next song","on":true,"say":["next","skip"],"then":[{"kind":"run","run":{"act":"media.next"}}],"ask":false,"own":false,"changed":false}],"heard":[{"at":5,"text":"next","did":"Next song","failed":null}],"quiet":true,"keyword":"slate","slots":[{"slot":"{number}","about":"A number"}]}""")
        assertEquals("“next”  “skip”", state.commands.single().quoted)
        assertFalse(state.commands.single().own)
        assertEquals("slate", state.keyword)
        val sent = wire.encodeToString(VoiceCommand.serializer(), VoiceCommand(say = listOf("good night"), then = state.commands.single().then))
        assertTrue(""""say":["good night"]""" in sent && """"act":"media.next"""" in sent)
    }
}
