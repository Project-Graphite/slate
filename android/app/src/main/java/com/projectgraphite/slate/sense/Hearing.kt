package com.projectgraphite.slate.sense

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.sin
import kotlin.math.sqrt

const val HEARING_RATE = 16_000
const val HEARING_STEP = 256
private const val SPAN = 512
private const val STEP_MILLIS = HEARING_STEP * 1_000L / HEARING_RATE
private const val HERTZ = HEARING_RATE.toFloat() / SPAN
private const val QUIET = -70f
private const val DULL = 5f
private val ALARM_PITCH = 2_700f..3_700f
private val ALARM_LENGTH = 300L..800L

class Spectrum {
    private val window = FloatArray(SPAN) { (0.5 - 0.5 * cos(2 * PI * it / (SPAN - 1))).toFloat() }
    private val real = FloatArray(SPAN)
    private val other = FloatArray(SPAN)
    val power = FloatArray(SPAN / 2)

    fun of(sound: FloatArray) {
        for (at in 0 until SPAN) {
            real[at] = sound[at] * window[at]
            other[at] = 0f
        }
        var to = 0
        for (at in 1 until SPAN) {
            var bit = SPAN shr 1
            while (to and bit != 0) {
                to = to xor bit
                bit = bit shr 1
            }
            to = to or bit
            if (at < to) real[at] = real[to].also { real[to] = real[at] }
        }
        var size = 2
        while (size <= SPAN) {
            val half = size / 2
            for (at in 0 until half) {
                val turn = -2 * PI * at / size
                val (c, s) = cos(turn).toFloat() to sin(turn).toFloat()
                for (from in at until SPAN step size) {
                    val pair = from + half
                    val r = real[pair] * c - other[pair] * s
                    val i = real[pair] * s + other[pair] * c
                    real[pair] = real[from] - r
                    other[pair] = other[from] - i
                    real[from] += r
                    other[from] += i
                }
            }
            size *= 2
        }
        for (at in power.indices) power[at] = (real[at] * real[at] + other[at] * other[at]) / (SPAN * SPAN / 16f)
    }

    fun between(low: Int, high: Int): Float {
        var sum = 0f
        for (at in (low / HERTZ).toInt().coerceAtLeast(1)..(high / HERTZ).toInt().coerceAtMost(power.size - 1)) sum += power[at]
        return sum
    }

    fun tone(): Pair<Float, Float> {
        val from = (500 / HERTZ).toInt()
        val best = (from until power.size - 2).maxBy { power[it] }
        val (before, at, after) = Triple(power[best - 1], power[best], power[best + 1])
        val near = before + at + after
        if (near <= 0f) return 0f to 0f
        return (best * HERTZ + (after - before) / near * HERTZ) to near / max(between(100, 7_900), near)
    }
}

private fun decibels(power: Float) = 10 * log10(max(power, 1e-10f))

private class Level(private var usual: Float = QUIET) {
    fun over(now: Float): Float {
        val above = now - usual
        usual += above * if (above > 0) 0.004f else 0.08f
        return above
    }
}

private class Hits(private val gaps: LongRange, private val least: Int, private val most: Int, private val found: (Int) -> Unit) {
    private val hits = mutableListOf<Long>()

    fun hit(at: Long) {
        hits += at
    }

    fun step(at: Long) {
        val last = hits.lastOrNull() ?: return
        if (at - last <= gaps.last + 100) return
        if (hits.size in least..most && hits.zipWithNext { one, next -> next - one }.all { it in gaps }) found(hits.size)
        hits.clear()
    }
}

private class Sounding(val from: Long) {
    val pitches = mutableListOf<Float>()
    var until = from
    val length get() = until - from
    val pitch get() = pitches.sorted()[pitches.size / 2]
    val even get() = pitches.max() < pitches.min() * 1.06f

    fun glide(): Float {
        val edge = max(1, pitches.size / 5)
        return pitches.takeLast(edge).average().toFloat() / pitches.take(edge).average().toFloat()
    }
}

class Hearing(sensitivity: Int, private val clip: ((ShortArray) -> Unit)?, private val tell: (String, String) -> Unit) {
    var states = emptySet<String>()
        private set
    var loudness = 0f
        private set
    private val extra = (STANDARD - sensitivity) * 3f
    private val spectrum = Spectrum()
    private val sound = FloatArray(SPAN)
    private var clock = 0L
    private val whole = Level()
    private val high = Level()
    private val low = Level()
    private val claps = Hits(130L..600L, 2, 2) { tell("double clap", "") }
    private val knocks = Hits(120L..700L, 3, 8) { tell("door knock", "") }
    private var burst: Triple<Long, Float, Boolean>? = null
    private var before = QUIET
    private var tone: Sounding? = null
    private val beeps = mutableListOf<Sounding>()
    private val alarms = mutableListOf<Long>()
    private var alarmed = -30_000L
    private var voiced = 0f
    private var loud = 0f
    private val words = Words(clip)

    fun hear(samples: ShortArray) {
        sound.copyInto(sound, 0, HEARING_STEP, SPAN)
        for (at in 0 until HEARING_STEP) sound[SPAN - HEARING_STEP + at] = samples[at] / 32_768f
        clock += STEP_MILLIS
        val at = clock
        spectrum.of(sound)
        val level = decibels(spectrum.between(60, 7_900))
        loudness += (level + 95 - loudness) * 0.05f
        val above = whole.over(level)
        val highs = high.over(decibels(spectrum.between(1_500, 7_500)))
        val lows = low.over(decibels(spectrum.between(60, 500)))
        val (pitch, purity) = spectrum.tone()
        bursts(at, level, above, highs, lows, purity)
        claps.step(at)
        knocks.step(at)
        tones(at, if (above > 9 + extra && purity > 0.5f) pitch else null)
        val talks = above > 6 + extra && purity < 0.9f && voice()
        voiced += ((if (talks) 1f else 0f) - voiced) * 0.02f
        loud += ((if (level + 95 > 72 + extra) 1f else 0f) - loud) * 0.01f
        states = setOfNotNull(
            "talking".takeIf { voiced > if ("talking" in states) 0.1f else 0.3f },
            "loud".takeIf { loud > if ("loud" in states) 0.3f else 0.6f },
        )
        words.hear(samples, above > 6 + extra, talks)
    }

    private fun bursts(at: Long, level: Float, above: Float, highs: Float, lows: Float, purity: Float) {
        val started = burst
        if (started == null) {
            if (level - before > 9 && above > 15 + extra && purity < 0.5f) burst = Triple(at, level, lows - highs < DULL)
        } else if (level > started.second) {
            burst = Triple(started.first, level, lows - highs < DULL)
        } else if (level < started.second - 10) {
            if (at - started.first <= 160) (if (started.third) claps else knocks).hit(started.first)
            burst = null
        } else if (at - started.first > 250) burst = null
        before = level
    }

    private fun voice(): Boolean {
        var energy = 0f
        for (at in 0 until SPAN) energy += sound[at] * sound[at]
        if (energy == 0f) return false
        for (lag in HEARING_RATE / 350..HEARING_RATE / 80) {
            var same = 0f
            var one = 0f
            var other = 0f
            for (at in 0 until SPAN - lag step 2) {
                same += sound[at] * sound[at + lag]
                one += sound[at] * sound[at]
                other += sound[at + lag] * sound[at + lag]
            }
            if (same > 0.6f * sqrt(one * other)) return true
        }
        return false
    }

    private fun tones(at: Long, pitch: Float?) {
        val now = tone
        if (pitch != null) {
            val known = now?.takeIf { abs(pitch / it.pitches.last() - 1) < 0.12f }
            if (known == null && now != null) ended(now)
            (known ?: Sounding(at).also { tone = it }).apply {
                pitches += pitch
                until = at
            }
        } else if (now != null && at - now.until > 40) {
            tone = null
            ended(now)
        }
        if (tone == null) finish(at)
    }

    private fun ended(one: Sounding) {
        if (one.length < 30) return
        if (!one.even) {
            val glide = one.glide()
            if (one.length in 180..1_300 && one.pitches.max() < 4_000) {
                if (glide > 1.25f) tell("whistle up", "") else if (glide < 0.8f) tell("whistle down", "")
            }
            return
        }
        if (one.length > 2_000) return
        beeps.lastOrNull()?.takeIf { abs(it.pitch / one.pitch - 1) > 0.05f }?.let { beeps.clear() }
        beeps += one
        if (one.pitch in ALARM_PITCH && one.length in ALARM_LENGTH) alarm(one.from)
    }

    private fun alarm(at: Long) {
        alarms += at
        alarms.removeAll { at - it > 30_000 }
        val gaps = alarms.takeLast(6).zipWithNext { one, next -> next - one }
        val pattern = gaps.size == 5 && gaps.filterIndexed { place, _ -> place != 2 }.all { it in 700..1_300 } && gaps[2] in 1_500..2_800
        if ((pattern || alarms.size >= 10) && at - alarmed > 30_000) {
            alarmed = at
            tell("smoke alarm", "")
        }
    }

    private fun finish(at: Long) {
        val last = beeps.lastOrNull() ?: return
        val gaps = beeps.zipWithNext { one, next -> next.from - one.from }
        val gap = gaps.sorted().getOrNull(gaps.size / 2) ?: 1_500L
        val alarming = last.pitch in ALARM_PITCH && last.length in ALARM_LENGTH
        if (at - last.until < if (alarming) max(3_500L, gap * 2) else gap * 2) return
        val count = beeps.size
        val regular = gaps.all { it in 100..4_000 && abs(it - gap) < gap * 0.3f }
        beeps.clear()
        if (count >= 3 && regular && last.from - alarmed > 10_000) tell("beeps", "$count beeps")
    }
}

private class Words(private val clip: ((ShortArray) -> Unit)?) {
    private val before = ArrayDeque<ShortArray>()
    private var said: MutableList<ShortArray>? = null
    private var quiet = 0
    private var voiced = 0

    fun hear(samples: ShortArray, sounding: Boolean, voice: Boolean) {
        if (clip == null) return
        val now = said
        if (now == null) {
            before += samples.copyOf()
            if (before.size > 25) before.removeFirst()
            if (!voice) return
            said = before.toMutableList()
            before.clear()
            quiet = 0
            voiced = 1
            return
        }
        if (now.size < 280) now += samples.copyOf()
        if (voice) voiced++
        quiet = if (sounding) 0 else quiet + 1
        if (quiet < 40) return
        said = null
        if (now.size in 50..<280 && voiced >= 12) {
            val all = ShortArray(now.size * HEARING_STEP)
            now.forEachIndexed { at, part -> part.copyInto(all, at * HEARING_STEP) }
            clip(all)
        }
    }
}
