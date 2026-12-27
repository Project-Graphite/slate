package com.projectgraphite.slate

import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.link.Film
import com.projectgraphite.slate.tools.Couch
import com.projectgraphite.slate.tools.fills
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CouchTest {
    @Test
    fun itOpensByItselfOnlyOnceItWasChosen() = assertFalse(Preferences().couchOpens)

    @Test
    fun aFilmThatStartsOpensItAndTheEndClosesIt() {
        val watching = Couch().starts()
        assertTrue(watching.open && watching.itself)
        assertEquals(watching, watching.starts())
        assertEquals(Couch(), watching.ends())
    }

    @Test
    fun closedByHandItStaysClosedUntilTheNextFilm() {
        val closed = Couch().starts().turned(false)
        assertFalse(closed.starts().open)
        assertTrue(closed.ends().starts().open)
    }

    @Test
    fun openedByHandItStaysOpenAfterTheFilm() {
        assertTrue(Couch().turned(true).starts().ends().open)
        assertTrue(Couch().starts().turned(false).turned(true).ends().open)
    }

    @Test
    fun aPauseNeitherOpensNorClosesIt() {
        assertEquals(true, Film("Netflix", full = true).fills())
        assertEquals(true, Film("VLC", full = true, playing = true).fills())
        assertNull(Film("VLC", full = true, playing = false).fills())
        assertEquals(false, Film("VLC", playing = true).fills())
        assertEquals(false, null.fills())
    }

    @Test
    fun whatAPlayerHasNoKeyForIsNamed() {
        assertEquals(listOf("subtitles", "the next episode"), Film("Netflix", back = 10, forward = 10).lacks)
        assertEquals(emptyList<String>(), Film("VLC", back = 10, forward = 10, subtitles = true, next = true).lacks)
    }
}
