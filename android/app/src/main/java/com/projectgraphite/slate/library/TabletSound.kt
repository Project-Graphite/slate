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
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.put
import java.io.IOException
import java.io.InputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.abs

private const val RATE = 48_000
private const val VOICE_SAMPLES = 960

fun shape(samples: ShortArray, count: Int, gain: Int, muted: Boolean): Int {
    var peak = 0
    for (index in 0 until count) {
        val value = if (muted) 0 else (samples[index] * gain / 100).coerceIn(Short.MIN_VALUE.toInt(), Short.MAX_VALUE.toInt())
        samples[index] = value.toShort()
        peak = maxOf(peak, abs(value))
    }
    return (peak * 100L / Short.MAX_VALUE).toInt().coerceAtMost(100)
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
        talking = keep("microphone", { put("delay", delayMillis) }, spoken) { record(it, gain) }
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

    private fun keep(
        of: String,
        hello: JsonObjectBuilder.() -> Unit,
        on: MutableStateFlow<Boolean>,
        work: suspend CoroutineScope.(Streamed) -> Unit,
    ) = scope.launch(Dispatchers.IO) {
        try {
            var said = false
            while (true) {
                link.stream(of, hello).use { open ->
                    if (!said) notify(open.say, true)
                    said = true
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
        } catch (error: ActionFailed) {
            notify(error.message.orEmpty(), false)
            on.value = false
        } catch (error: IOException) {
            ensureActive()
            notify(error.message ?: "The PC could not be reached", false)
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
    private fun CoroutineScope.record(open: Streamed, gain: Int) {
        val smallest = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
        val recorder = AudioRecord(MediaRecorder.AudioSource.MIC, RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, maxOf(smallest, VOICE_SAMPLES * 8))
        try {
            if (recorder.state != AudioRecord.STATE_INITIALIZED) throw ActionFailed("The tablet microphone could not be opened")
            recorder.startRecording()
            val samples = ShortArray(VOICE_SAMPLES)
            val bytes = ByteBuffer.allocate(VOICE_SAMPLES * 2).order(ByteOrder.LITTLE_ENDIAN)
            while (true) {
                ensureActive()
                val count = recorder.read(samples, 0, samples.size)
                if (count < 0) throw ActionFailed("The tablet microphone stopped")
                peak.value = shape(samples, count, gain, silenced.value)
                bytes.clear()
                bytes.asShortBuffer().put(samples, 0, count)
                open.output.write(bytes.array(), 0, count * 2)
                open.output.flush()
            }
        } finally {
            peak.value = 0
            recorder.release()
        }
    }
}
