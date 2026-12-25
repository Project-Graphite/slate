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
    fun `the microphone moves with how loud someone speaks`() {
        assertEquals(0f, loudness(ShortArray(4), 4))
        assertEquals(0f, loudness(shortArrayOf(9_000), 0))
        assertEquals(0.25f, loudness(shortArrayOf(1_024, -1_024, 1_024, -1_024, 30_000), 4), 0.01f)
        assertEquals(1f, loudness(ShortArray(4) { Short.MIN_VALUE }, 4))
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

    @Test
    fun `only a number that was not said is worth showing after a command`() {
        assertEquals("Speakers is at 40%", Hearing.Done("louder", "Speakers is at 40%").news)
        assertEquals("Alarm at 07:30", Hearing.Done("wake me at half past seven", "Alarm at 07:30").news)
        assertNull(Hearing.Done("volume 30", "Volume 30%").news)
        assertNull(Hearing.Done("set an alarm for 7:30", "Alarm at 07:30").news)
        assertNull(Hearing.Done("next", "Next song").news)
    }
}
