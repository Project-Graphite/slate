package com.projectgraphite.slate.sense

import kotlin.math.abs

const val GRID_WIDTH = 16
const val GRID_HEIGHT = 12
private const val TOO_DARK = 10f
private const val APART = 1_000L
private const val ARRIVING = 4_000L
private const val STILL = 10_000L
private const val LINGER = 120_000L
private const val LOOK_EVERY = 190L
private const val SURE_WITHIN = 700L
private const val LOOKED_AWAY = 3_000L

class Picture(val width: Int, val height: Int, val light: FloatArray) {
    val mean = light.average().toFloat()

    fun turned(degrees: Int): Picture = when (degrees.mod(360)) {
        90 -> Picture(height, width, FloatArray(light.size) { at -> light[(height - 1 - at % height) * width + at / height] })
        180 -> Picture(width, height, light.reversedArray())
        270 -> Picture(height, width, FloatArray(light.size) { at -> light[at % height * width + width - 1 - at / height] })
        else -> this
    }
}

class Sight(sensitivity: Int) {
    var looking = false
        private set
    var present: Boolean? = null
        private set
    var moving = false
        private set
    private val changed = 10f * strictness(sensitivity)
    private val recent = ArrayDeque<Pair<Long, Picture>>()
    private val sightings = if (sensitivity < STANDARD) 2 else 1
    private val faces = ArrayDeque<Long>()
    private var stirring: Long? = null
    private var stirred = 0L
    private var searched = 0L
    private var seen = -LINGER

    fun see(at: Long, picture: Picture, hidden: Boolean, face: () -> Boolean) {
        if (hidden || recent.lastOrNull()?.second?.width != picture.width) recent.clear()
        while (recent.size > 1 && at - recent[1].first >= APART) recent.removeFirst()
        moving = recent.firstOrNull()?.let { (then, before) -> at - then >= APART && moves(before, picture) } == true
        recent.addLast(at to picture)
        if (moving) {
            stirring = stirring ?: at
            stirred = at
        } else if (at - stirred > APART) stirring = null
        if (present == true && (at - searched >= LOOK_EVERY || !looking && faces.isNotEmpty())) {
            searched = at
            if (face()) faces.addLast(at)
        }
        while (faces.isNotEmpty() && at - faces.first() > if (looking) LOOKED_AWAY else SURE_WITHIN) faces.removeFirst()
        looking = !hidden && faces.size >= if (looking) 1 else sightings
        if (looking || stirring?.let { at - it >= ARRIVING } == true || moving && at - seen < LINGER) seen = at
        present = when {
            !hidden && picture.mean >= TOO_DARK -> at - seen < STILL
            !hidden && present == false -> false
            else -> {
                seen = at
                null
            }
        }
    }

    private fun moves(before: Picture, now: Picture): Boolean {
        val shifts = FloatArray(now.light.size) { now.light[it] - before.light[it] }
        val shift = shifts.sorted()[shifts.size / 2]
        return shifts.count { abs(it - shift) > changed } >= 3
    }
}
