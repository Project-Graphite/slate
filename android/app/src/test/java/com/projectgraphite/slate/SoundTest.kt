package com.projectgraphite.slate

import com.projectgraphite.slate.ui.Band
import org.junit.Assert.assertEquals
import org.junit.Test

class SoundTest {
    private fun band(type: String, gain: Float) = Band("filter1", true, type, 1_000f, gain, 0.707f)

    @Test
    fun theCurveShowsWhatEachBandDoes() {
        assertEquals(6f, band("peakingEQ", 6f).response(1_000f), 0.01f)
        assertEquals(0f, band("peakingEQ", 6f).response(20f), 0.1f)
        assertEquals(-4f, band("lowShelving", -4f).response(20f), 0.1f)
        assertEquals(4f, band("highShelving", 4f).response(20_000f), 0.1f)
        assertEquals(-3f, band("lowPass", 0f).response(1_000f), 0.1f)
    }
}
