package com.projectgraphite.slate.library

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.EOFException

class AppUpdateTest {
    @Test
    fun `the app is taken whole and nothing after it`() {
        val app = ByteArray(200_000) { it.toByte() }
        val from = (app + byteArrayOf(1, 2, 3)).inputStream()
        val taken = ByteArrayOutputStream().also { from.copyExactly(it, app.size.toLong()) }
        assertArrayEquals(app, taken.toByteArray())
        assertEquals(3, from.available())
        assertThrows(EOFException::class.java) { from.copyExactly(ByteArrayOutputStream(), 4) }
    }
}