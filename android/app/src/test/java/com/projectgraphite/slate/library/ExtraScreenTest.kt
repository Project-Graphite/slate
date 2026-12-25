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

    private fun Backlog.shownAfter(milliseconds: Long, picture: Long) {
        shown(picture, picture * 1_000 + milliseconds * 1_000_000)
    }

    private fun Backlog.shows(picture: Long) = shows(picture, picture * 1_000)

    @Test
    fun everyPictureIsShownWhileTheDisplayKeepsUp() {
        val backlog = Backlog()
        assertTrue((1L..200L).all { backlog.shows(it * 16_667).also { _ -> backlog.shownAfter(45, it * 16_667) } })
    }

    @Test
    fun picturesAreSkippedUntilTheDisplayHasCaughtUp() {
        val backlog = Backlog()
        assertTrue(backlog.shows(1_000))
        assertTrue(backlog.shows(17_000))
        backlog.shownAfter(90, 1_000)
        assertEquals(listOf(false, false, false, true), listOf(34_000L, 51_000L, 68_000L, 85_000L).map { backlog.shows(it) })
        backlog.shownAfter(90, 17_000)
        assertTrue(backlog.shows(102_000))
        backlog.shownAfter(90, 102_000)
        assertTrue(backlog.shows(119_000))
        assertTrue(backlog.shows(600_000))
        backlog.shownAfter(900, 600_000)
        assertEquals(listOf(false, false, false, false, true), (1L..5L).map { backlog.shows(600_000 + it * 17_000) })
    }

    @Test
    fun aDisplayThatNeverReportsStillGetsEveryPicture() {
        val backlog = Backlog()
        assertTrue((1L..200L).all { backlog.shows(it) })
        backlog.shownAfter(900, 1)
        assertTrue(backlog.shows(201))
    }

    @Test
    fun fingersAreSentAsPartsOfTheScreen() {
        assertEquals("""{"touch":[[0,0.5,0.25],[3,1.0,0.0]]}""", touching(listOf(Finger(0, 900f, 270f), Finger(3, 1_800f, 0f)), 1_800, 1_080).toString())
        assertEquals("""{"touch":[]}""", touching(emptyList(), 1_800, 1_080).toString())
    }
}
