package com.projectgraphite.slate.library

import android.annotation.SuppressLint
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.AudioTrack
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
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.put
import java.io.IOException
import java.io.InputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.abs
import kotlin.math.sqrt

private const val RATE = 48_000
private const val VOICE_SAMPLES = 960
private const val SPEECH_RATE = 16_000
private const val SPEECH_SAMPLES = 320
private const val LOUD = 8f

fun shape(samples: ShortArray, count: Int, gain: Int, muted: Boolean): Int {
    var peak = 0
    for (index in 0 until count) {
        val value = if (muted) 0 else (samples[index] * gain / 100).coerceIn(Short.MIN_VALUE.toInt(), Short.MAX_VALUE.toInt())
        samples[index] = value.toShort()
        peak = maxOf(peak, abs(value))
    }
    return (peak * 100L / Short.MAX_VALUE).toInt().coerceAtMost(100)
}

fun loudness(samples: ShortArray, count: Int): Float {
    var sum = 0.0
    for (index in 0 until count) sum += samples[index].toDouble() * samples[index]
    return (sqrt(sum / count.coerceAtLeast(1)) / Short.MAX_VALUE * LOUD).toFloat().coerceAtMost(1f)
}

fun pour(input: InputStream, frame: Int, play: (ByteArray, Int) -> Unit) {
    val buffer = ByteArray(1_920 * frame)
    var kept = 0
    while (true) {
        val read = input.read(buffer, kept, buffer.size - kept)
        if (read < 0) return
        val whole = (kept + read) / frame * frame
        if (whole > 0) play(buffer, whole)
        buffer.copyInto(buffer, 0, whole, kept + read)
        kept += read - whole
    }
}

class TabletSound(private val scope: CoroutineScope, private val link: Link, private val notify: (String, Boolean?) -> Unit) {
    private val heard = MutableStateFlow(false)
    val listening: StateFlow<Boolean> = heard
    private val spoken = MutableStateFlow(false)
    val speaking: StateFlow<Boolean> = spoken
    private val loudness = MutableStateFlow(100)
    val volume: StateFlow<Int> = loudness
    private val silenced = MutableStateFlow(false)
    val muted: StateFlow<Boolean> = silenced
    private val peak = MutableStateFlow(0)
    val level: StateFlow<Int> = peak

    private var hearing: Job? = null
    private var talking: Job? = null
    @Volatile private var track: AudioTrack? = null

    fun volume(value: Int) {
        loudness.value = value
        track?.setVolume(value / 100f)
    }

    fun mute(on: Boolean) {
        silenced.value = on
    }

    fun listen(mutePc: Boolean) {
        hearing?.cancel()
        heard.value = true
        hearing = keep("listen", { put("mute", mutePc) }, heard) { play(it.input) }
    }

    fun stopListening() {
        hearing?.cancel()
        hearing = null
        heard.value = false
    }

    fun speak(gain: Int, delayMillis: Int, muted: Boolean) {
        talking?.cancel()
        silenced.value = muted
        spoken.value = true
        talking = keep("microphone", { put("delay", delayMillis) }, spoken) { open ->
            try {
                record(MediaRecorder.AudioSource.MIC, RATE, VOICE_SAMPLES, open) { samples, count -> peak.value = shape(samples, count, gain, silenced.value) }
            } finally {
                peak.value = 0
            }
        }
    }

    fun stopSpeaking() {
        talking?.cancel()
        talking = null
        spoken.value = false
        silenced.value = false
        peak.value = 0
    }

    fun stop() {
        stopListening()
        stopSpeaking()
    }

    suspend fun forVoice(refused: (String?) -> Unit, loud: (Float) -> Unit) = withContext(Dispatchers.IO) {
        while (true) {
            try {
                held("voice", opened = { refused(null) }) { open ->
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

    private suspend fun held(of: String, hello: JsonObjectBuilder.() -> Unit = {}, opened: (Streamed) -> Unit = {}, work: suspend CoroutineScope.(Streamed) -> Unit) {
        while (true) {
            link.stream(of, hello).use { open ->
                opened(open)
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

    private fun keep(
        of: String,
        hello: JsonObjectBuilder.() -> Unit,
        on: MutableStateFlow<Boolean>,
        work: suspend CoroutineScope.(Streamed) -> Unit,
    ) = scope.launch(Dispatchers.IO) {
        try {
            var said = false
            held(of, hello, {
                if (!said) notify(it.say, true)
                said = true
            }, work)
        } catch (error: ActionFailed) {
            notify(error.message.orEmpty(), false)
            on.value = false
        } catch (error: IOException) {
            ensureActive()
            notify(link.why(error), false)
            on.value = false
        }
    }

    private fun play(input: InputStream) {
        val format = AudioFormat.Builder().setSampleRate(RATE).setEncoding(AudioFormat.ENCODING_PCM_16BIT).setChannelMask(AudioFormat.CHANNEL_OUT_STEREO).build()
        val smallest = AudioTrack.getMinBufferSize(RATE, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_16BIT)
        val playing = AudioTrack.Builder()
            .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
            .setAudioFormat(format)
            .setBufferSizeInBytes(maxOf(smallest * 2, RATE / 5 * 4))
            .setTransferMode(AudioTrack.MODE_STREAM)
            .build()
        try {
            playing.setVolume(loudness.value / 100f)
            track = playing
            playing.play()
            pour(input, 4) { sound, length -> playing.write(sound, 0, length, AudioTrack.WRITE_NON_BLOCKING) }
        } finally {
            track = null
            playing.release()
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
