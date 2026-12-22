package com.projectgraphite.slate

import com.projectgraphite.slate.link.Network
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.ui.isMac
import com.projectgraphite.slate.widgets.linkSpeed
import com.projectgraphite.slate.widgets.reading
import com.projectgraphite.slate.widgets.status
import com.projectgraphite.slate.widgets.summary
import com.projectgraphite.slate.widgets.title
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class NetworkTest {
    @Test
    fun theStateOfThePcIsReadAndSaidPlainly() {
        val network = wire.decodeFromString<Network>(
            """{"online":true,"link":{"kind":"wifi","name":"Home","signal":80,"speed":1200,"ip":"192.168.1.5","router":"192.168.1.1","ms":2},
            "targets":[{"name":"https://example.com/","web":true,"ms":null,"avg":null,"loss":100,"code":500,"history":[null]},
            {"name":"1.1.1.1","web":false,"ms":14,"avg":15,"loss":0,"code":null,"history":[16,14]}],"wake":[{"name":"Nas","mac":"AA:BB:CC:DD:EE:FF"}]}""",
        )
        assertEquals("Online", network.status())
        assertEquals("Home · 80% · 1.2 Gbps", network.link!!.summary())
        assertEquals(listOf("example.com", "1.1.1.1"), network.targets.map { it.title() })
        assertEquals(listOf("Error 500", "14 ms"), network.targets.map { it.reading() })
        assertEquals("Not connected", Network().status())
        assertEquals("1 Gbps", linkSpeed(1_000))
        assertEquals("433 Mbps", linkSpeed(433))
    }

    @Test
    fun onlyAWholeMacAddressCanBeSaved() {
        assertTrue(isMac("aa:bb:cc:dd:ee:ff"))
        assertTrue(isMac("AABB.CCDD.EEFF"))
        assertFalse(isMac("aa:bb:cc:dd:ee"))
        assertFalse(isMac("zz:bb:cc:dd:ee:ff"))
    }
}
