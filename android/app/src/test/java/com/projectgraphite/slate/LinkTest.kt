package com.projectgraphite.slate

import com.projectgraphite.slate.link.LimitWindow
import com.projectgraphite.slate.link.Stats
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.link.hex
import com.projectgraphite.slate.link.pairingCode
import com.projectgraphite.slate.link.unhex
import com.projectgraphite.slate.link.unreached
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.resetsAt
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.IOException
import java.net.ConnectException
import java.net.SocketTimeoutException
import java.security.cert.CertificateException
import javax.net.ssl.SSLHandshakeException

class LinkTest {
    @Test
    fun thePairingCodeMatchesThePc() =
        assertEquals("823 701", pairingCode(ByteArray(32) { 1 }, ByteArray(16) { 2 }, ByteArray(16) { 3 }))

    @Test
    fun hexRoundTrips() = byteArrayOf(0, 15, -1).let { assertArrayEquals(it, unhex(hex(it))) }

    @Test
    fun aFailedConnectionIsToldInPlainWords() {
        assertEquals("The PC closed the connection", unreached(IOException("The PC closed the connection"), false))
        assertEquals("This device has no network", unreached(ConnectException("ENETUNREACH"), false))
        assertEquals("Slate is not running on the PC", unreached(ConnectException("ECONNREFUSED"), true))
        assertEquals("The PC did not answer. It may be off, asleep or on another network", unreached(SocketTimeoutException(), true))
        assertEquals("Another PC answered at that address", unreached(SSLHandshakeException("").apply { initCause(CertificateException()) }, true))
    }

    @Test
    fun aTopicIsReadAndClearedByTheWire() {
        val topics = Topics()
        topics.accept("stats", wire.parseToJsonElement("""{"cpu":12.5,"gpu":null,"uptime":61,"later":1}"""))
        assertEquals(Stats(cpu = 12.5, uptime = 61), topics.stats.value.value)
        topics.accept("stats", wire.parseToJsonElement("null"))
        assertEquals(null, topics.stats.value.value)
    }

    @Test
    fun resetTimesComeAsTextOrNumbers() {
        assertEquals(1_800_000_000_000, wire.decodeFromString<LimitWindow>("""{"name":"a","used":1,"resets":1800000000000}""").resetsAt())
        assertEquals(1_800_000_000_000, wire.decodeFromString<LimitWindow>("""{"name":"a","used":1,"resets":"2027-01-15T08:00:00+00:00"}""").resetsAt())
        assertEquals(null, wire.decodeFromString<LimitWindow>("""{"name":"a","used":1,"resets":null}""").resetsAt())
    }
}
