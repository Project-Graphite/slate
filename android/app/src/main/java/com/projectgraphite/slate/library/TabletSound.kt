package com.projectgraphite.slate.library

import android.annotation.SuppressLint
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Link
import com.projectgraphite.slate.link.Streamed
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.put
import java.io.IOException
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.sqrt

private const val SPEECH_RATE = 16_000
private const val SPEECH_SAMPLES = 320
private const val LOUD = 8f

fun loudness(samples: ShortArray, count: Int): Float {
    var sum = 0.0
    for (index in 0 until count) sum += samples[index].toDouble() * samples[index]
    return (sqrt(sum / count.coerceAtLeast(1)) / Short.MAX_VALUE * LOUD).toFloat().coerceAtMost(1f)
}

class TabletSound(private val link: Link) {
    suspend fun forVoice(refused: (String?) -> Unit, loud: (Float) -> Unit) = withContext(Dispatchers.IO) {
        while (true) {
            try {
                held({ refused(null) }) { open ->
                    open.waitLong()
                    var recording: Job? = null
                    while (true) {
                        val wanted = open.input.read()
                        if (wanted == 1 && recording?.isActive == true) continue
                        recording?.cancel()
                        if (wanted < 0) break
                        recording = if (wanted == 1) launch { hear(open, loud) } else null
                    }
                }
            } catch (_: IOException) {
                ensureActive()
                delay(5_000)
            } catch (error: ActionFailed) {
                refused(error.message)
                delay(30_000)
            }
        }
    }

    private suspend fun CoroutineScope.hear(open: Streamed, loud: (Float) -> Unit) {
        try {
            while (true) {
                try {
                    record(MediaRecorder.AudioSource.VOICE_RECOGNITION, SPEECH_RATE, SPEECH_SAMPLES, open) { samples, count -> loud(loudness(samples, count)) }
                } catch (_: ActionFailed) {
                    delay(2_000)
                }
            }
        } catch (_: IOException) {
            open.close()
        } finally {
            loud(0f)
        }
    }

    private suspend fun held(opened: () -> Unit, work: suspend CoroutineScope.(Streamed) -> Unit) {
        while (true) {
            link.stream("voice").use { open ->
                opened()
                coroutineScope {
                    val closer = launch { try { awaitCancellation() } finally { open.close() } }
                    try {
                        work(open)
                    } catch (_: IOException) {
                        ensureActive()
                    } finally {
                        closer.cancel()
                    }
                }
            }
            delay(1_000)
        }
    }

    @SuppressLint("MissingPermission")
    private fun CoroutineScope.record(source: Int, rate: Int, size: Int, open: Streamed, change: (ShortArray, Int) -> Unit) {
        val smallest = AudioRecord.getMinBufferSize(rate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
        val recorder = AudioRecord(source, rate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, maxOf(smallest, size * 8))
        try {
            if (recorder.state != AudioRecord.STATE_INITIALIZED) throw ActionFailed("The device microphone could not be opened")
            recorder.startRecording()
            val samples = ShortArray(size)
            val bytes = ByteBuffer.allocate(size * 2).order(ByteOrder.LITTLE_ENDIAN)
            while (true) {
                ensureActive()
                val count = recorder.read(samples, 0, samples.size)
                if (count < 0) throw ActionFailed("The device microphone stopped")
                change(samples, count)
                bytes.clear()
                bytes.asShortBuffer().put(samples, 0, count)
                open.output.write(bytes.array(), 0, count * 2)
                open.output.flush()
            }
        } finally {
            recorder.release()
        }
    }
}
