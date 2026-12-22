package com.projectgraphite.slate

import com.projectgraphite.slate.link.InputChoice
import com.projectgraphite.slate.link.MonitorInput
import com.projectgraphite.slate.link.Monitors
import com.projectgraphite.slate.link.shared
import com.projectgraphite.slate.link.wire
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class MonitorsTest {
    private val inputs = listOf(InputChoice(15, "DisplayPort 1"), InputChoice(17, "HDMI 1"))

    @Test
    fun unsupportedValuesStayAbsentAndAllTogetherAveragesTheRest() {
        val read = wire.decodeFromString(
            Monitors.serializer(),
            """{"monitors":[{"id":"a","name":"One","brightness":100,"on":true},{"id":"b","name":"Two","brightness":51},{"id":"c","name":"Virtual"}]}""",
        ).monitors
        assertEquals(76, read.shared { it.brightness })
        assertNull(read.shared { it.contrast })
        assertNull(read[2].input)
        assertNull(read[1].on)
    }

    @Test
    fun theNextInputGoesRoundAndNeedsSomewhereElseToGo() {
        assertEquals(17, MonitorInput(15, "DisplayPort 1", inputs).next()?.value)
        assertEquals(15, MonitorInput(17, "HDMI 1", inputs).next()?.value)
        assertNull(MonitorInput(15, "DisplayPort 1", inputs.take(1)).next())
        assertNull(MonitorInput(15, "DisplayPort 1").next())
    }
}
