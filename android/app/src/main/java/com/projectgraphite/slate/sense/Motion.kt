package com.projectgraphite.slate.sense

import kotlin.math.acos
import kotlin.math.max
import kotlin.math.pow
import kotlin.math.sqrt

const val STANDARD = 3
private const val HIT = 140L
private const val PAUSE = 500L

fun strictness(sensitivity: Int): Float = 1.5f.pow(STANDARD - sensitivity)

data class Force(val x: Float, val y: Float, val z: Float) {
    val size get() = sqrt(x * x + y * y + z * z)

    operator fun minus(other: Force) = Force(x - other.x, y - other.y, z - other.z)

    fun towards(other: Force, share: Float) = Force(x + (other.x - x) * share, y + (other.y - y) * share, z + (other.z - z) * share)

    fun degreesTo(other: Force): Float {
        val both = size * other.size
        if (both == 0f) return 0f
        return Math.toDegrees(acos(((x * other.x + y * other.y + z * other.z) / both).coerceIn(-1f, 1f)).toDouble()).toFloat()
    }
}

class Knocks(sensitivity: Int, private val tell: (String) -> Unit) {
    private val least = 3.5f * strictness(sensitivity)
    private var last: Force? = null
    private var quietUntil = 0L
    private val hits = mutableListOf<Pair<Long, Float>>()

    fun touched(at: Long) {
        hits.clear()
        quietUntil = at + 400
    }

    fun feel(at: Long, force: Force) {
        val jolt = (force - (last ?: force)).size
        last = force
        if (at < quietUntil) return
        val (began, peak) = hits.lastOrNull() ?: (at - HIT to 0f)
        if (at - began < HIT) {
            hits[hits.lastIndex] = began to max(peak, jolt)
            return
        }
        if (jolt > max(least, peak * 0.3f)) {
            hits += at to jolt
            return
        }
        if (hits.isEmpty() || at - began <= PAUSE) return
        val gaps = hits.zipWithNext { one, next -> next.first - one.first }
        if (hits.size in 2..3 && hits.minOf { it.second } > hits.maxOf { it.second } * 0.4f && gaps.max() < gaps.min() * 1.6f) {
            tell(if (hits.size == 2) "double knock" else "triple knock")
        }
        hits.clear()
    }
}

class Posture(private val tell: (String) -> Unit) {
    var states = emptySet<String>()
        private set
    private var gravity: Force? = null
    private var rest: Force? = null
    private var tremor = 0f
    private var stillSince = 0L
    private var downSince = 0L
    private var tiltedSince = 0L

    fun feel(at: Long, force: Force) {
        val before = gravity ?: force
        val now = before.towards(force, 0.05f)
        gravity = now
        tremor += ((force - before).size - tremor) * 0.02f
        if (tremor > 0.045f) stillSince = 0 else if (stillSince == 0L) stillSince = at
        val still = stillSince != 0L && at - stillSince > 1_000
        if (still) rest = now
        if (now.z > -8.5f) downSince = 0 else if (downSince == 0L) downSince = at
        val down = downSince != 0L && at - downSince > 700
        if (now.degreesTo(rest ?: now) < 8) tiltedSince = 0 else if (tiltedSince == 0L) tiltedSince = at
        val held = !down && !still && ("held" in states || tiltedSince != 0L && at - tiltedSince > 300)
        if (held && "held" !in states) tell("moved")
        states = setOfNotNull("face down".takeIf { down }, "held".takeIf { held })
    }
}
