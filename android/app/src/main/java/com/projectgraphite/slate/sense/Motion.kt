package com.projectgraphite.slate.sense

import kotlin.math.acos
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sqrt

const val STANDARD = 3
private const val HIT = 140L
private const val PAUSE = 500L
private const val MOST = 4
private const val LEANS = 97.5f
private const val CALMS = 247.5f

fun strictness(sensitivity: Int): Float = 1.5f.pow(STANDARD - sensitivity)

data class Force(var x: Float, var y: Float, var z: Float) {
    val size get() = sqrt(x * x + y * y + z * z)

    fun set(x: Float, y: Float, z: Float) = apply {
        this.x = x
        this.y = y
        this.z = z
    }

    fun set(other: Force) = set(other.x, other.y, other.z)

    fun lean(other: Force, share: Float) = set(x + (other.x - x) * share, y + (other.y - y) * share, z + (other.z - z) * share)

    fun from(other: Force) = sqrt((x - other.x) * (x - other.x) + (y - other.y) * (y - other.y) + (z - other.z) * (z - other.z))

    fun degreesTo(other: Force): Float {
        val both = size * other.size
        if (both == 0f) return 0f
        return Math.toDegrees(acos(((x * other.x + y * other.y + z * other.z) / both).coerceIn(-1f, 1f)).toDouble()).toFloat()
    }
}

class Knocks(sensitivity: Int, private val tell: (String) -> Unit) {
    private val least = 3.5f * strictness(sensitivity)
    private val last = Force(0f, 0f, 0f)
    private var felt = false
    private var quietUntil = 0L
    private val starts = LongArray(MOST)
    private val peaks = FloatArray(MOST)
    private var hits = 0

    fun touched(at: Long) {
        hits = 0
        quietUntil = at + 400
    }

    fun feel(at: Long, force: Force) {
        val jolt = if (felt) force.from(last) else 0f
        last.set(force)
        felt = true
        if (at < quietUntil) return
        val began = if (hits == 0) at - HIT else starts[hits - 1]
        val peak = if (hits == 0) 0f else peaks[hits - 1]
        if (at - began < HIT) {
            peaks[hits - 1] = max(peak, jolt)
            return
        }
        if (jolt > max(least, peak * 0.3f)) {
            if (hits < MOST) hits++
            starts[hits - 1] = at
            peaks[hits - 1] = jolt
            return
        }
        if (hits == 0 || at - began <= PAUSE) return
        if (hits in 2..3 && even()) tell(if (hits == 2) "double knock" else "triple knock")
        hits = 0
    }

    private fun even(): Boolean {
        var (weakest, strongest) = peaks[0] to peaks[0]
        var (shortest, longest) = Long.MAX_VALUE to 0L
        for (hit in 1 until hits) {
            weakest = min(weakest, peaks[hit])
            strongest = max(strongest, peaks[hit])
            shortest = min(shortest, starts[hit] - starts[hit - 1])
            longest = max(longest, starts[hit] - starts[hit - 1])
        }
        return weakest > strongest * 0.4f && longest < shortest * 1.6f
    }
}

class Posture(private val tell: (String) -> Unit) {
    var states = emptySet<String>()
        private set
    private val gravity = Force(0f, 0f, 0f)
    private val rest = Force(0f, 0f, 0f)
    private var rested = false
    private var felt = 0L
    private var tremor = 0f
    private var stillSince = 0L
    private var downSince = 0L
    private var tiltedSince = 0L
    private var down = false
    private var held = false

    fun feel(at: Long, force: Force) {
        if (felt == 0L) gravity.set(force)
        val passed = if (felt == 0L) 0f else (at - felt).toFloat()
        felt = at
        val shaken = force.from(gravity)
        gravity.lean(force, 1 - exp(-passed / LEANS))
        tremor += (shaken - tremor) * (1 - exp(-passed / CALMS))
        if (tremor > 0.045f) stillSince = 0 else if (stillSince == 0L) stillSince = at
        val still = stillSince != 0L && at - stillSince > 1_000
        if (still) {
            rest.set(gravity)
            rested = true
        }
        if (gravity.z > -8.5f) downSince = 0 else if (downSince == 0L) downSince = at
        val isDown = downSince != 0L && at - downSince > 700
        if (!rested || gravity.degreesTo(rest) < 8) tiltedSince = 0 else if (tiltedSince == 0L) tiltedSince = at
        val isHeld = !isDown && !still && (held || tiltedSince != 0L && at - tiltedSince > 300)
        if (isHeld && !held) tell("moved")
        if (isDown == down && isHeld == held) return
        down = isDown
        held = isHeld
        states = setOfNotNull("face down".takeIf { down }, "held".takeIf { held })
    }
}
