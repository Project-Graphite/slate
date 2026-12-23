package com.projectgraphite.slate.sense

import kotlin.math.abs
import kotlin.math.sqrt

const val GRID_WIDTH = 16
const val GRID_HEIGHT = 12
private const val TOO_DARK = 12f
private const val LINGER = 120_000L

class Picture(val width: Int, val height: Int, val light: FloatArray) {
    val mean = light.average().toFloat()
    val spread = sqrt(light.sumOf { ((it - mean) * (it - mean)).toDouble() } / light.size).toFloat()

    fun turned(degrees: Int): Picture = when (degrees.mod(360)) {
        90 -> Picture(height, width, FloatArray(light.size) { at -> light[(height - 1 - at % height) * width + at / height] })
        180 -> Picture(width, height, light.reversedArray())
        270 -> Picture(height, width, FloatArray(light.size) { at -> light[at % height * width + width - 1 - at / height] })
        else -> this
    }
}

class Lasting(private val after: Long, private val gap: Long) {
    private var since: Long? = null
    private var seen = 0L

    fun step(at: Long, holds: Boolean): Boolean {
        if (holds) {
            since = since ?: at
            seen = at
        } else if (at - seen > gap) since = null
        return since?.let { at - it >= after } == true
    }
}

class Sight(sensitivity: Int, private val tell: (String) -> Unit) {
    var states = emptySet<String>()
        private set
    var present: Boolean? = null
        private set
    private val changed = 14f * strictness(sensitivity)
    private var last: Picture? = null
    private var bright = 0f
    private var covered = 0L
    private var faceSeen = -LINGER
    private val crowd = Lasting(800, 600)
    private val near = Lasting(2_000, 600)
    private val sizes = mutableListOf<Float>()
    private var usual: Float? = null
    private val path = mutableListOf<Pair<Long, Float>>()
    private var swiped = 0L

    fun see(at: Long, picture: Picture, faces: List<Float>, hidden: Boolean) {
        val before = last?.takeIf { it.width == picture.width }
        last = picture
        if (picture.mean < 20 && picture.spread < 8) {
            if (covered == 0L && bright > 35) covered = at
        } else {
            covered = 0
            bright = if (picture.mean > bright) picture.mean else bright + (picture.mean - bright) * 0.05f
        }
        val moving = before?.let { moves(it, picture) } ?: emptyList()
        if (covered == 0L && faces.isEmpty()) swipe(at, picture.width, moving) else path.clear()
        if (faces.isNotEmpty()) faceSeen = at
        present = when {
            hidden || covered != 0L || picture.mean < TOO_DARK -> null
            faces.isNotEmpty() -> true
            at - faceSeen < LINGER && moving.size > picture.light.size / 25 -> true
            else -> false
        }
        val (watched, leaning) = crowd.step(at, faces.size > 1) to near.step(at, close(faces.singleOrNull()))
        states = setOfNotNull(
            "covered".takeIf { covered != 0L && at - covered > 300 },
            "second person".takeIf { watched },
            "too close".takeIf { leaning },
        )
    }

    private fun close(face: Float?): Boolean {
        if (face == null) return false
        val normal = usual
        if (normal == null) {
            sizes += face
            if (sizes.size >= 300) usual = sizes.sorted()[sizes.size / 2]
            return false
        }
        if (face > normal * 1.5f) return true
        usual = normal + (face - normal) * 0.0005f
        return false
    }

    private fun moves(before: Picture, now: Picture): List<Pair<Int, Float>> {
        val shift = now.mean - before.mean
        return now.light.indices.mapNotNull { at -> abs(now.light[at] - before.light[at] - shift).takeIf { it > changed }?.let { at to it } }
    }

    private fun swipe(at: Long, width: Int, moving: List<Pair<Int, Float>>) {
        if (at - swiped < 1_000) return
        if (moving.size < GRID_WIDTH * GRID_HEIGHT / 9) {
            if (path.isNotEmpty() && at - path.last().first > 250) path.clear()
            return
        }
        val weight = moving.sumOf { it.second.toDouble() }
        val middle = (moving.sumOf { (cell, change) -> (cell % width + 0.5) * change } / weight / width).toFloat()
        path += at to middle
        path.removeAll { at - it.first > 900 }
        if (path.size < 3) return
        val steps = path.zipWithNext { one, next -> next.second - one.second }
        val travelled = path.last().second - path.first().second
        if (abs(travelled) < 0.4f || steps.count { it * travelled >= 0 } < steps.size * 0.75f) return
        swiped = at
        path.clear()
        tell(if (travelled < 0) "swipe right" else "swipe left")
    }
}
