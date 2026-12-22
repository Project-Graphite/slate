package com.projectgraphite.slate

import com.projectgraphite.slate.link.Privacy
import com.projectgraphite.slate.link.wire
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PrivacyTest {
    @Test
    fun anIgnoredAppDoesNotLightTheSign() {
        val privacy = Privacy(mic = listOf("Discord", "Sonar"), muted = false)
        assertEquals(listOf("Discord"), privacy.listening(listOf("Sonar")))
        assertTrue(privacy.heard(listOf("Sonar")))
        assertFalse(privacy.heard(listOf("Sonar", "Discord")))
        assertFalse(privacy.copy(muted = true).heard(emptyList()))
    }

    @Test
    fun aCameraThatCannotBeWatchedIsNotCalledUnused() {
        assertNull(wire.decodeFromString(Privacy.serializer(), """{"mic":[],"camera":null,"muted":null}""").camera)
        assertEquals(emptyList<String>(), wire.decodeFromString(Privacy.serializer(), """{"mic":[],"camera":[],"muted":false}""").camera)
    }
}
