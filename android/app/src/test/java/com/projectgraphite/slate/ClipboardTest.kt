package com.projectgraphite.slate

import com.projectgraphite.slate.link.Clipboard
import com.projectgraphite.slate.link.fitsName
import com.projectgraphite.slate.link.fitsSnippet
import com.projectgraphite.slate.link.wire
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ClipboardTest {
    private fun read(json: String) = wire.decodeFromString(Clipboard.serializer(), json)

    @Test
    fun whatIsCopiedIsSaidPlainly() {
        val text = read("""{"private":false,"text":"\n  One\ntwo","length":10,"picture":null,"other":false,"snippets":[{"name":"a","text":"b"}]}""")
        assertEquals("One", text.summary)
        assertTrue(text.savable)
        assertEquals("b", text.snippets.single().text)
        assertEquals("Private, not shown", read("""{"private":true,"text":null}""").summary)
        assertEquals("A picture", read("""{"picture":4294967295}""").summary)
        assertEquals("Files or other data", read("""{"other":true}""").summary)
        assertEquals("Nothing copied", read("{}").summary)
    }

    @Test
    fun snippetsKeepToWhatThePcAccepts() {
        assertFalse(fitsName("  "))
        assertTrue(fitsName(" sign-off "))
        assertFalse(fitsName("a".repeat(61)))
        assertFalse(fitsSnippet(""))
        assertTrue(fitsSnippet("a".repeat(20_000)))
        assertFalse(fitsSnippet("a".repeat(20_001)))
        assertFalse(Clipboard(text = "a", length = 20_001).savable)
    }
}
