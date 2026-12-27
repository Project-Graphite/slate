package com.projectgraphite.slate

import com.projectgraphite.slate.link.Monitors
import com.projectgraphite.slate.link.Personal
import com.projectgraphite.slate.link.shared
import com.projectgraphite.slate.link.wire
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class MonitorsTest {
    @Test
    fun unsupportedValuesStayAbsentAndAllTogetherAveragesTheRest() {
        val read = wire.decodeFromString(
            Monitors.serializer(),
            """{"monitors":[{"id":"a","name":"One","brightness":100},{"id":"b","name":"Two","brightness":51},{"id":"c","name":"Virtual"}]}""",
        ).monitors
        assertEquals(76, read.shared { it.brightness })
        assertNull(read.shared { it.contrast })
    }

    @Test
    fun aKeyOfAModSaysWhichMonitorItTurnsOff() {
        val keys = wire.decodeFromString(
            Personal.serializer(),
            """{"keys":[{"act":"case.lights","title":"Lights","on":true},{"act":"case.left","title":"One","on":true,"monitor":"a"}]}""",
        ).keys
        assertEquals("case.left", keys.single { it.monitor == "a" }.act)
        assertEquals("", keys.first().monitor)
    }
}
