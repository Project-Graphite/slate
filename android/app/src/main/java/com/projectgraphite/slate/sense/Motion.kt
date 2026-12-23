package com.projectgraphite.slate.sense

import kotlin.math.abs
import kotlin.math.acos
import kotlin.math.max
import kotlin.math.pow
import kotlin.math.sqrt

const val STANDARD = 3
private const val MOVED_REST = 10_000L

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
    private val least = 0.06f * strictness(sensitivity)
    private var steady: Force? = null
    private var noise = 0.005f
    private var above = 0L
    private var seen = 0L
    private var peak = 0f
    private var quietUntil = 0L
    private val hits = mutableListOf<Pair<Long, Float>>()

    fun touched(at: Long) {
        hits.clear()
        above = 0
        quietUntil = at + 400
    }

    fun feel(at: Long, force: Force) {
        val still = steady ?: force
        steady = still.towards(force, 0.1f)
        val shake = (force - still).size
        val limit = max(least, noise * 6)
        if (at < quietUntil) return
        if (shake > limit) {
            if (above == 0L) above = at
            seen = at
            peak = max(peak, shake)
            if (at - above > 120) touched(at + 200)
            return
        }
        noise += (shake - noise) * 0.01f
        if (above != 0L && at - seen > 60) {
            hits += above to peak
            above = 0
            peak = 0f
        }
        val last = hits.lastOrNull()?.first ?: return
        if (above != 0L || at - last < 600) return
        val gaps = hits.zipWithNext { one, next -> next.first - one.first }
        val alike = hits.minOf { it.second } > hits.maxOf { it.second } * 0.25f
        if (alike && gaps.all { it in 100..500 }) when (hits.size) {
            2 -> tell("double knock")
            3 -> tell("triple knock")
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
    private var movingSince = 0L
    private var stillSince = 0L
    private var downSince = 0L
    private var told = -MOVED_REST

    fun feel(at: Long, force: Force) {
        val before = gravity ?: force
        val now = before.towards(force, 0.05f)
        gravity = now
        val shake = (force - before).size
        tremor += (shake - tremor) * 0.02f
        if (tremor > 0.045f) {
            stillSince = 0
            if (movingSince == 0L) movingSince = at
        } else if (tremor < 0.03f) {
            movingSince = 0
            if (stillSince == 0L) stillSince = at
        }
        val still = stillSince != 0L && at - stillSince > 2_500
        if (now.z < -8.5f) {
            if (downSince == 0L) downSince = at
        } else downSince = 0
        val down = downSince != 0L && at - downSince > 700
        val placed = rest
        if (placed != null && now.degreesTo(placed) > 15 && at - told > MOVED_REST) {
            told = at
            tell("moved")
        }
        if (still) rest = now
        val held = !down && if ("held" in states) !still else movingSince != 0L && at - movingSince > 1_200
        states = setOfNotNull(
            "face down".takeIf { down },
            "held".takeIf { held },
            "flat".takeIf { still && now.z > 9.3f },
        )
    }
}

class Grip {
    private var usual = 0
    private var last: Int? = null
    private var since = 0L

    fun feel(at: Long, near: Int): Boolean {
        val before = last ?: near
        if (last == null || at - since >= 5_000) usual = before
        usual = usual and near
        last = near
        since = at
        return near != usual
    }
}

class Magnet(sensitivity: Int) {
    var state: String? = null
        private set
    private val least = 100f * strictness(sensitivity)
    private var usual: Force? = null
    private var since = 0L

    fun feel(at: Long, field: Force) {
        val normal = usual ?: if (field.size > 150f) Force(0f, 0f, 0f) else field
        val pull = field - normal
        if (pull.size < least / 2) {
            usual = normal.towards(field, 0.001f)
            since = 0
            state = null
            return
        }
        usual = normal
        if (pull.size < least) return
        if (since == 0L) since = at
        if (at - since < 400) return
        val strongest = listOf(pull.x, pull.y, pull.z).maxBy(::abs)
        state = if (strongest > 0) "magnet a" else "magnet b"
    }
}
