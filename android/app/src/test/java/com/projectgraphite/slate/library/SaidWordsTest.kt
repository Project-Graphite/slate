package com.projectgraphite.slate.library

import com.projectgraphite.slate.link.VoicePiece
import com.projectgraphite.slate.link.VoiceWords
import com.projectgraphite.slate.link.understood
import com.projectgraphite.slate.link.wire
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SaidWordsTest {
    private val said = listOf(VoicePiece("Tell "), VoicePiece("Project Graphite", heard = "project graph fight"), VoicePiece("'s Sayaban, please."))

    @Test
    fun `a sentence is parted into the words a finger can tap`() {
        val words = said.words()
        assertEquals(listOf("Tell", "Project Graphite's", "Sayaban,", "please."), words.map { it.text })
        assertEquals(listOf(null, "project graph fight", null, null), words.map { it.heard })
        assertEquals("Project Graphite", words[1].wrote?.text)
        assertEquals(emptyList<SaidWord>(), listOf(VoicePiece(" \n")).words())
    }

    @Test
    fun `what was heard is taught without its punctuation`() {
        val words = said.words()
        assertEquals("Sayaban", words.heardIn(2..2))
        assertEquals("project graph fight Sayaban", words.heardIn(1..2))
    }

    @Test
    fun `a tap adds the words beside it and takes them away again`() {
        assertEquals(2..4, (2..2).touched(4))
        assertEquals(1..4, (2..4).touched(1))
        assertEquals(3..4, (2..4).touched(2))
        assertEquals(2..3, (2..4).touched(4))
        assertEquals(3..3, (2..4).touched(3))
        assertEquals(2..2, (2..2).touched(2))
    }

    @Test
    fun `what is typed stays on the panel until the next words and can be mended after`() {
        val typed = wire.parseToJsonElement("""[{"text":"Ask "},{"text":"Siobhan","heard":"Sayaban"}]""").understood<List<VoicePiece>>()
        val spoken = Hearing.Listening(dictates = true).heard("Ask Siobhan", null)
        assertEquals("Ask Siobhan", spoken.words)
        val wrote = spoken.heard("", typed)
        assertEquals(listOf("Ask", "Siobhan"), wrote.typed.words().map { it.text })
        assertEquals(true, wrote.writes)
        assertEquals(true, wrote.heard("", null).writes)
        val next = wrote.heard("And", null)
        assertEquals(false, next.writes)
        assertEquals(typed, next.typed)
    }

    @Test
    fun `the words of the PC are read`() {
        val kept = wire.decodeFromString<VoiceWords>("""{"words":[{"write":"Siobhan","heard":["Sayaban"]}],"typed":[{"at":5,"said":[{"text":"Hi"}]}],"learns":true,"lesson":2,"samples":[{"text":"when","everyday":true}]}""")
        assertEquals(listOf("Sayaban"), kept.words.single().heard)
        assertNull(kept.typed.single().said.single().heard)
        assertEquals(true, kept.samples.single().everyday)
    }
}
