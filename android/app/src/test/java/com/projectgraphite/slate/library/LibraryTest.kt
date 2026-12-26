package com.projectgraphite.slate.library

import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.InputStream

class LibraryTest {
    @Test
    fun soundArrivingInPiecesIsPlayedInWholeFrames() {
        val pieces = ArrayDeque(listOf(3, 2, 6))
        var next = 0
        val input = object : InputStream() {
            override fun read(): Int = -1

            override fun read(into: ByteArray, offset: Int, length: Int): Int {
                val size = pieces.removeFirstOrNull() ?: return -1
                repeat(size) { into[offset + it] = next++.toByte() }
                return size
            }
        }
        val played = mutableListOf<Byte>()
        pour(input, 4) { sound, length ->
            assertEquals(0, length % 4)
            played += sound.take(length)
        }
        assertEquals((0 until 8).map { it.toByte() }, played)
    }
}
