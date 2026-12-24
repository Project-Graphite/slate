package com.projectgraphite.slate.library

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ExtraScreenTest {
    private fun packet(vararg bytes: Int) = ByteArray(bytes.size) { bytes[it].toByte() }

    @Test
    fun aNewPlayerWaitsForAPictureThatStandsAlone() {
        assertTrue(startsAfresh(packet(0, 0, 0, 1, 0x67, 1, 2)))
        assertTrue(startsAfresh(packet(0, 0, 0, 1, 9, 16, 0, 0, 0, 1, 0x67)))
        assertFalse(startsAfresh(packet(0, 0, 0, 1, 0x61, 1, 2)))
        assertFalse(startsAfresh(packet(0, 0)))
    }

    @Test
    fun fingersAreSentAsPartsOfTheScreen() {
        assertEquals("""{"touch":[[0,0.5,0.25],[3,1.0,0.0]]}""", touching(listOf(Finger(0, 900f, 270f), Finger(3, 1_800f, 0f)), 1_800, 1_080).toString())
        assertEquals("""{"touch":[]}""", touching(emptyList(), 1_800, 1_080).toString())
    }
}
