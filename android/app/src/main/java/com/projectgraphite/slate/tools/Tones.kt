package com.projectgraphite.slate.tools

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.os.VibrationEffect
import android.os.Vibrator
import com.projectgraphite.slate.board.Buzz
import com.projectgraphite.slate.board.Tone
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import kotlin.math.PI
import kotlin.math.pow
import kotlin.math.sin

private const val RATE = 22_050

private class Notes(val pitches: List<Int>, val step: Double, val length: Double)

private fun notes(tone: Tone) = when (tone) {
    Tone.OFF -> null
    Tone.RISING -> Notes(listOf(660, 880, 1100), 0.25, 0.24)
    Tone.FALLING -> Notes(listOf(1100, 880, 660), 0.25, 0.24)
    Tone.BEEPS -> Notes(listOf(880, 880), 0.25, 0.24)
    Tone.DINGDONG -> Notes(listOf(988, 784), 0.4, 0.5)
    Tone.BELL -> Notes(listOf(1047), 0.9, 0.9)
}

private fun chirps(mood: Mood) = when (mood) {
    Mood.IDLE -> null
    Mood.HAPPY -> listOf(880, 1175)
    Mood.WAITING -> listOf(660, 880)
    Mood.SAD -> listOf(440, 330)
    Mood.TIRED -> listOf(392, 330)
    Mood.HOT -> listOf(1047, 1047, 1047)
    Mood.BUSY -> listOf(523, 659)
    Mood.MUSIC -> listOf(659, 784, 988)
    Mood.SLEEPY -> listOf(330, 262)
}?.let { Notes(it, 0.12, 0.14) }

fun wave(tone: Tone, volume: Int) = wave(notes(tone), volume)

private fun wave(notes: Notes?, volume: Int): ShortArray {
    if (notes == null) return ShortArray(0)
    val samples = ShortArray((((notes.pitches.size - 1) * notes.step + notes.length) * RATE).toInt())
    notes.pitches.forEachIndexed { note, pitch ->
        val start = (note * notes.step * RATE).toInt()
        val length = (notes.length * RATE).toInt()
        for (at in 0 until minOf(length, samples.size - start)) {
            val rise = minOf(1.0, at / (0.01 * RATE))
            val fade = 0.0005.pow(at / length.toDouble())
            val value = sin(2 * PI * pitch * at / RATE) * rise * fade * 0.6 * volume.coerceIn(0, 100) / 100
            samples[start + at] = (samples[start + at] + value * Short.MAX_VALUE).toInt().coerceIn(Short.MIN_VALUE.toInt(), Short.MAX_VALUE.toInt()).toShort()
        }
    }
    return samples
}

suspend fun play(tone: Tone, volume: Int, usage: Int = AudioAttributes.USAGE_NOTIFICATION) = sound(notes(tone), volume, usage)

suspend fun chirp(mood: Mood, volume: Int) = sound(chirps(mood), volume, AudioAttributes.USAGE_NOTIFICATION)

private suspend fun sound(notes: Notes?, volume: Int, usage: Int) = withContext(Dispatchers.IO) {
    val samples = wave(notes, volume)
    if (samples.isEmpty()) return@withContext
    val track = AudioTrack.Builder()
        .setAudioAttributes(AudioAttributes.Builder().setUsage(usage).build())
        .setAudioFormat(AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(RATE).setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build())
        .setTransferMode(AudioTrack.MODE_STATIC)
        .setBufferSizeInBytes(samples.size * 2)
        .build()
    try {
        track.write(samples, 0, samples.size)
        track.play()
        delay(samples.size * 1_000L / RATE + 100)
    } finally {
        track.release()
    }
}

fun Context.buzz(pattern: Buzz) {
    val timings = when (pattern) {
        Buzz.OFF -> return
        Buzz.SHORT -> longArrayOf(0, 120)
        Buzz.DOUBLE -> longArrayOf(0, 120, 120, 120)
        Buzz.LONG -> longArrayOf(0, 600)
    }
    getSystemService(Vibrator::class.java).vibrate(VibrationEffect.createWaveform(timings, -1))
}
