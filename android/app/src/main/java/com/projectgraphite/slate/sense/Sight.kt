package com.projectgraphite.slate.sense

import kotlin.math.abs

const val GRID_WIDTH = 16
const val GRID_HEIGHT = 12
private const val TOO_DARK = 10f
private const val APART = 1_000L
private const val COMPARED = 3_000L
private const val KEPT = 40
private const val ARRIVING = 4_000L
private const val STILL = 10_000L
private const val LINGER = 120_000L
private const val LOOK_EVERY = 190L
private const val SURE_WITHIN = 1_000L
private const val LOOKED_AWAY = 3_000L
private const val FEW = 3
private const val MANY = 8
private const val SETTLED = 2_000L
private const val WALKED = 10_000L
private const val UNSEEN = 15_000L
private const val SEATED = 10_000L
private const val MISTAKEN = 15_000L
private const val WATCHFUL = 60_000L
private const val NEVER = -1L

class Picture(val width: Int, val height: Int, val light: FloatArray) {
    val mean get() = light.average().toFloat()

    fun turned(degrees: Int, into: Picture = Picture(if (degrees % 180 == 0) width else height, if (degrees % 180 == 0) height else width, FloatArray(light.size))): Picture {
        val turn = degrees.mod(360)
        for (at in light.indices) into.light[at] = light[when (turn) {
            90 -> (height - 1 - at % height) * width + at / height
            180 -> light.lastIndex - at
            270 -> at % height * width + width - 1 - at / height
            else -> at
        }]
        return into
    }
}

class Shift {
    private var parts = FloatArray(0)

    fun between(before: FloatArray, now: FloatArray, cells: Int): Float {
        if (parts.size != now.size) parts = FloatArray(now.size)
        for (at in now.indices) parts[at] = now[at] - before[at]
        parts.sort()
        val everywhere = parts[parts.size / 2]
        for (at in parts.indices) parts[at] = abs(parts[at] - everywhere)
        parts.sort()
        return parts[parts.size - cells]
    }
}

private class Trail {
    private val times = LongArray(KEPT)
    private val lights = arrayOfNulls<FloatArray>(KEPT)
    private var next = 0
    private var kept = 0

    fun clear() {
        kept = 0
    }

    fun add(at: Long, light: FloatArray) {
        val slot = lights[next]?.takeIf { it.size == light.size } ?: FloatArray(light.size).also { lights[next] = it }
        light.copyInto(slot)
        times[next] = at
        next = (next + 1) % KEPT
        if (kept < KEPT) kept++
    }

    fun before(at: Long): FloatArray? {
        for (back in 1..kept) {
            val slot = (next - back).mod(KEPT)
            if (times[slot] <= at) return lights[slot]
        }
        return null
    }
}

class Sight(val sensitivity: Int) {
    var looking = false
        private set
    var present: Boolean? = null
        private set
    var moving = false
        private set
    var left: Long? = null
        private set
    var unseen = false
        private set
    var knows = false
        private set
    private val changed = 10f * strictness(sensitivity)
    private val lively = 3f * strictness(sensitivity)
    private val sightings = 6 - sensitivity
    private val shift = Shift()
    private val trail = Trail()
    private val faces = ArrayDeque<Long>()
    private var wide = 0
    private var stirring = NEVER
    private var stirred = 0L
    private var searched = 0L
    private var seen = -LINGER
    private var opened = NEVER
    private var walked = NEVER
    private var lived = NEVER
    private var seat: FloatArray? = null
    private var newer: FloatArray? = null
    private var renewed = 0L
    private var empty: FloatArray? = null
    private var mistaken: FloatArray? = null
    private var alike = NEVER
    private var emptied = NEVER
    private var revoked = NEVER
    private var last = NEVER

    val every: Long
        get() = when {
            looking || faces.isNotEmpty() -> LOOK_EVERY
            moving || left != null && last - emptied < WATCHFUL -> 250
            left != null -> 1_000
            else -> 500
        }

    @Synchronized
    fun open(at: Long, met: Boolean) {
        trail.clear()
        faces.clear()
        looking = false
        moving = false
        stirring = NEVER
        restart(at)
        if (met) {
            seen = at
            present = true
        }
    }

    private fun restart(at: Long) {
        left = null
        opened = at
        walked = NEVER
        lived = NEVER
    }

    @Synchronized
    fun see(at: Long, picture: Picture, hidden: Boolean, face: () -> Boolean) {
        val blind = hidden || picture.mean < TOO_DARK
        if (blind) trail.clear()
        if (hidden || wide != picture.width) forget()
        wide = picture.width
        val before = trail.before(at - APART)
        val long = trail.before(at - COMPARED)
        moving = before != null && shift.between(before, picture.light, FEW) > changed
        val life = if (long == null) 0f else shift.between(long, picture.light, FEW)
        if (moving) {
            if (stirring == NEVER) stirring = at
            stirred = at
        } else if (at - stirred > APART) stirring = NEVER
        var found = false
        if (present == true && at - searched >= LOOK_EVERY) {
            searched = at
            found = face()
            if (found) faces.addLast(at)
        }
        while (faces.isNotEmpty() && at - faces.first() > if (looking) LOOKED_AWAY else SURE_WITHIN) faces.removeFirst()
        looking = !hidden && faces.size >= if (looking) 1 else sightings
        if (looking || stirring != NEVER && at - stirring >= ARRIVING || moving && at - seen < LINGER) seen = at
        else if (present == true && life >= lively) seen = maxOf(seen, at - (COMPARED - APART))
        present = when {
            !blind -> at - seen < STILL
            !hidden && present == false -> false
            else -> {
                seen = at
                null
            }
        }
        if (blind || opened == NEVER) restart(at) else leave(at, picture.light, before, life, found)
        if (!blind) trail.add(at, picture.light)
        last = at
    }

    private fun forget() {
        trail.clear()
        mistaken = null
        seat = null
        newer = null
        knows = false
    }

    private fun leave(at: Long, now: FloatArray, before: FloatArray?, life: Float, found: Boolean) {
        mistaken?.let { if (!differs(it, now)) alike = at else if (at - alike >= SEATED) mistaken = null }
        if (moving || found || life >= if (left == null) lively else 2 * lively) {
            if (left != null) revoked = at
            left = null
            if (moving) walked = at
            lived = at
            sits(at, before ?: now, now)
            return
        }
        if (left != null) return
        if (lived == NEVER) {
            if (at - opened >= UNSEEN && isEmpty(now)) gone(at, opened, now, true)
        } else if (at - lived >= SETTLED && walked != NEVER && lived - walked < WALKED && isEmpty(now)) gone(at, walked, now, false)
    }

    private fun gone(at: Long, since: Long, now: FloatArray, missed: Boolean) {
        left = since
        unseen = missed
        emptied = at
        empty = now.copyOf()
        newer = seat?.copyOf()
    }

    private fun sits(at: Long, before: FloatArray, now: FloatArray) {
        val older = seat
        val later = newer
        if (older == null || later == null) {
            seat = before.copyOf()
            newer = now.copyOf()
            renewed = at
        } else if (at - renewed >= SEATED) {
            seat = later
            newer = now.copyInto(older)
            renewed = at
            knows = true
        }
    }

    private fun isEmpty(now: FloatArray) = seat?.let { differs(it, now) } == true && mistaken?.let { differs(it, now) } != false

    private fun differs(one: FloatArray, other: FloatArray) = shift.between(one, other, MANY) > changed

    @Synchronized
    fun stay(at: Long) {
        val wrong = empty ?: return
        if (left == null && at - revoked > MISTAKEN) return
        mistaken = wrong
        alike = at
        empty = null
        restart(at)
    }
}

class Recognised {
    var names = emptySet<String>()
        private set
    private var last = emptySet<String>()
    var unsure = false
        private set

    fun see(now: Set<String>) {
        names = now.intersect(last) + names.intersect(now + last)
        unsure = now != last
        last = now
    }
}
