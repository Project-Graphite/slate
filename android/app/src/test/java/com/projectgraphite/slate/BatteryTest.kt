package com.projectgraphite.slate

import com.projectgraphite.slate.link.Battery
import com.projectgraphite.slate.link.batteryNews
import org.junit.Assert.assertEquals
import org.junit.Test

class BatteryTest {
    @Test
    fun `a notice comes once when a device drops under its own level or gets full`() {
        val before = listOf(Battery("Mouse", 31, warn = 30), Battery("Pad", 99, charging = true), Battery("Buds", 15))
        val after = listOf(Battery("Mouse", 30, label = "Desk mouse", warn = 30), Battery("Pad", 100, charging = true), Battery("Buds", 14))
        assertEquals(listOf("Desk mouse is down to 30%", "Pad is full"), batteryNews(before, after, 20))
        assertEquals(emptyList<String>(), batteryNews(after, after, 20))
        assertEquals(emptyList<String>(), batteryNews(emptyList(), after, 20))
    }
}
