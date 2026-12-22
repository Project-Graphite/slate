package com.projectgraphite.slate.library

import android.annotation.SuppressLint
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaDataSource
import android.media.MediaPlayer
import android.media.MediaRecorder
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.HaReply
import com.projectgraphite.slate.link.Link
import com.projectgraphite.slate.link.wire
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.put
import java.io.IOException
import java.io.OutputStream
import java.util.Base64

private const val VOICE_RATE = 16_000
private const val CHUNK_BYTES = 3_200

fun framed(sound: ByteArray, length: Int): ByteArray = byteArrayOf(length.toByte(), (length shr 8).toByte()) + sound.copyOf(length)

suspend fun assist(link: Link, assistant: String, conversation: String?, stopped: () -> Boolean, heard: (String) -> Unit): HaReply =
    withContext(Dispatchers.IO) {
        link.stream("assist") {
            put("assistant", assistant)
            conversation?.let { put("conversation", it) }
        }.use { open ->
            coroutineScope {
                val closer = launch { try { awaitCancellation() } finally { open.close() } }
                var understood = false
                val recording = launch { record(open.output) { understood || stopped() } }
                try {
                    val lines = open.input.bufferedReader()
                    var answer: HaReply
                    do {
                        answer = wire.decodeFromString(lines.readLine() ?: throw IOException("The PC closed the connection"))
                        answer.why?.let { throw ActionFailed(it) }
                        answer.heard?.let {
                            understood = true
                            heard(it)
                        }
                    } while (answer.reply == null)
                    answer
                } finally {
                    recording.cancel()
                    closer.cancel()
                }
            }
        }
    }

@SuppressLint("MissingPermission")
private fun CoroutineScope.record(output: OutputStream, done: () -> Boolean) {
    val smallest = AudioRecord.getMinBufferSize(VOICE_RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
    val recorder = AudioRecord(MediaRecorder.AudioSource.MIC, VOICE_RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, maxOf(smallest, CHUNK_BYTES * 4))
    try {
        if (recorder.state != AudioRecord.STATE_INITIALIZED) throw ActionFailed("The device microphone could not be opened")
        recorder.startRecording()
        val sound = ByteArray(CHUNK_BYTES)
        while (!done()) {
            ensureActive()
            val count = recorder.read(sound, 0, sound.size)
            if (count < 0) throw ActionFailed("The device microphone stopped")
            if (count > 0) output.write(framed(sound, count))
        }
        output.write(framed(sound, 0))
        output.flush()
    } catch (_: IOException) {
        ensureActive()
    } finally {
        recorder.release()
    }
}

fun playAnswer(sound: String): MediaPlayer {
    val bytes = Base64.getDecoder().decode(sound)
    return MediaPlayer().apply {
        setDataSource(object : MediaDataSource() {
            override fun readAt(position: Long, buffer: ByteArray, offset: Int, size: Int): Int {
                if (position >= bytes.size) return -1
                val count = minOf(size, bytes.size - position.toInt())
                bytes.copyInto(buffer, offset, position.toInt(), position.toInt() + count)
                return count
            }

            override fun getSize() = bytes.size.toLong()

            override fun close() = Unit
        })
        setOnPreparedListener { it.start() }
        prepareAsync()
    }
}
