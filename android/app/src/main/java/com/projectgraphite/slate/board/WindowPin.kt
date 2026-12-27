package com.projectgraphite.slate.board

import com.projectgraphite.slate.link.wire
import kotlinx.serialization.Serializable
import kotlin.math.abs
import kotlin.math.ln

private const val PINNED = "pinned"
private val WIDTHS = 2..10
private val HEIGHTS = 1..7
private val ROOMY = 12..24

@Serializable
data class WindowPin(val app: String, val title: String, val window: Long, val alone: Boolean, val part: List<Float>)

val Tile.pin: WindowPin? get() = options[PINNED]?.let(wire::decodeFromString)

fun Tile.pinning(pin: WindowPin) = copy(options = options + (PINNED to wire.encodeToString(pin)))

fun cellsFor(shape: Float, cell: Float): Pair<Int, Int> = WIDTHS.flatMap { w -> HEIGHTS.map { h -> w to h } }
    .filter { (w, h) -> w * h in ROOMY || (h == 1 && w >= 4) || (w == 2 && h >= 5) }
    .minWith(compareBy({ (w, h) -> (abs(ln(w * cell / h / shape)) * 5).toInt() }, { (w, h) -> -w * h }))

enum class Pull { START, END, BOTH, NONE }

class Grip(val across: Pull, val down: Pull)

data class Cut(val left: Float = 0f, val top: Float = 0f, val right: Float = 1f, val bottom: Float = 1f) {
    val whole get() = this == Cut()

    fun part(width: Float, height: Float) = listOf(left * width, top * height, right * width, bottom * height, width, height)

    fun grip(x: Float, y: Float, reachX: Float, reachY: Float): Grip? {
        if (x !in left - reachX..right + reachX || y !in top - reachY..bottom + reachY) return null
        val across = edge(x, left, right, reachX)
        val down = edge(y, top, bottom, reachY)
        return when {
            across != Pull.NONE || down != Pull.NONE -> Grip(across, down)
            whole -> null
            else -> Grip(Pull.BOTH, Pull.BOTH)
        }
    }

    fun pulled(grip: Grip, x: Float, y: Float, leastX: Float, leastY: Float): Cut {
        val (left, right) = along(left, right, grip.across, x, leastX)
        val (top, bottom) = along(top, bottom, grip.down, y, leastY)
        return Cut(left, top, right, bottom)
    }

    private fun edge(at: Float, start: Float, end: Float, reach: Float): Pull {
        val inside = minOf(reach, (end - start) / 3)
        return if (at < start + inside) Pull.START else if (at > end - inside) Pull.END else Pull.NONE
    }

    private fun along(start: Float, end: Float, pull: Pull, by: Float, least: Float) = when (pull) {
        Pull.START -> (start + by).coerceAtMost(end - least).coerceAtLeast(0f) to end
        Pull.END -> start to (end + by).coerceAtLeast(start + least).coerceAtMost(1f)
        Pull.BOTH -> by.coerceIn(-start, 1 - end).let { start + it to end + it }
        Pull.NONE -> start to end
    }
}

fun drawnCut(fromX: Float, fromY: Float, toX: Float, toY: Float, leastX: Float, leastY: Float): Cut {
    val (left, right) = stretched(fromX, toX, leastX)
    val (top, bottom) = stretched(fromY, toY, leastY)
    return Cut(left, top, right, bottom)
}

private fun stretched(from: Float, to: Float, least: Float): Pair<Float, Float> {
    val start = minOf(from, to).coerceIn(0f, 1 - least)
    return start to maxOf(from, to).coerceIn(start + least, 1f)
}
