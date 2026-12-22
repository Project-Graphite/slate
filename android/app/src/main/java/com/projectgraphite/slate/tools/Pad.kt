package com.projectgraphite.slate.tools

import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.roundToInt

private const val TAP_MILLIS = 250L
const val DRAG_HOLD_MILLIS = 350L
private const val WHEEL = 120
private const val ZOOM_STEP = 48f
private const val SWIPE = 90f
private const val SCROLL_UNITS = 3f

data class Finger(val id: Long, val x: Float, val y: Float)

sealed interface Stroke {
    data class Move(val dx: Int, val dy: Int) : Stroke
    data class Scroll(val dx: Int, val dy: Int) : Stroke
    data class Zoom(val by: Int) : Stroke
    data class Click(val button: String) : Stroke
    data class Button(val button: String, val down: Boolean) : Stroke
    data class Press(val keys: String) : Stroke
}

data class PadSetup(val speed: Float = 1f, val natural: Boolean = true, val taps: Boolean = true)

private enum class Gesture { UNDECIDED, SCROLL, PINCH, DONE }

class Pad(private val slop: Float, var setup: PadSetup = PadSetup()) {
    private var fingers = emptyMap<Long, Finger>()
    private var most = 0
    private var began = 0L
    private var last = 0L
    private var travelled = 0f
    private var held = false
    private var dragging = false
    private var gesture = Gesture.UNDECIDED
    private var moveX = 0f
    private var moveY = 0f
    private var sweepX = 0f
    private var sweepY = 0f
    private var apart = 0f
    var speedX = 0f
        private set
    var speedY = 0f
        private set

    val drags get() = dragging
    val scrolled get() = gesture == Gesture.SCROLL

    fun hold(): Boolean {
        held = most == 1 && fingers.size == 1 && travelled <= slop
        return held
    }

    fun update(now: List<Finger>, time: Long): List<Stroke> {
        if (fingers.isEmpty()) {
            if (now.isEmpty()) return emptyList()
            begin(time)
        }
        val before = fingers
        fingers = now.associateBy { it.id }
        val elapsed = (time - last).coerceAtLeast(1)
        last = time
        if (now.isEmpty()) return end(time)
        if (now.size > most) {
            most = now.size
            sweepX = 0f
            sweepY = 0f
        }
        val kept = now.mapNotNull { finger -> before[finger.id]?.let { it to finger } }
        if (kept.isEmpty() || kept.size < most) return emptyList()
        val dx = kept.sumOf { (old, new) -> (new.x - old.x).toDouble() }.toFloat() / kept.size
        val dy = kept.sumOf { (old, new) -> (new.y - old.y).toDouble() }.toFloat() / kept.size
        travelled += hypot(dx, dy)
        return when (most) {
            1 -> point(dx, dy, elapsed, time)
            2 -> {
                val spread = hypot(kept[0].second.x - kept[1].second.x, kept[0].second.y - kept[1].second.y) -
                    hypot(kept[0].first.x - kept[1].first.x, kept[0].first.y - kept[1].first.y)
                pair(dx, dy, spread, elapsed)
            }
            3 -> swipe(dx, dy)
            else -> emptyList()
        }
    }

    private fun begin(time: Long) {
        began = time
        last = time
        most = 0
        travelled = 0f
        held = false
        dragging = false
        gesture = Gesture.UNDECIDED
        moveX = 0f
        moveY = 0f
        apart = 0f
        speedX = 0f
        speedY = 0f
    }

    private fun point(dx: Float, dy: Float, elapsed: Long, time: Long): List<Stroke> {
        if (!dragging && travelled <= slop && time - began < TAP_MILLIS) return emptyList()
        val strokes = mutableListOf<Stroke>()
        if (!dragging && (held || time - began >= DRAG_HOLD_MILLIS && travelled <= slop)) {
            dragging = true
            strokes += Stroke.Button("left", true)
        }
        val gain = setup.speed * (1f + (hypot(dx, dy) / elapsed * 0.9f).coerceAtMost(2f))
        moveX += dx * gain
        moveY += dy * gain
        val x = moveX.toInt()
        val y = moveY.toInt()
        moveX -= x
        moveY -= y
        if (x != 0 || y != 0) strokes += Stroke.Move(x, y)
        return strokes
    }

    private fun pair(dx: Float, dy: Float, spread: Float, elapsed: Long): List<Stroke> {
        if (gesture == Gesture.UNDECIDED) {
            apart += spread
            sweepX += dx
            sweepY += dy
            val slid = hypot(sweepX, sweepY)
            if (slid <= slop && abs(apart) <= slop * 2) return emptyList()
            gesture = if (abs(apart) > slid * 1.5f) Gesture.PINCH else Gesture.SCROLL
        } else if (gesture == Gesture.PINCH) apart += spread
        if (gesture == Gesture.PINCH) {
            val steps = (apart / ZOOM_STEP).toInt()
            apart -= steps * ZOOM_STEP
            return if (steps == 0) emptyList() else listOf(Stroke.Zoom(steps * WHEEL))
        }
        val way = if (setup.natural) 1 else -1
        val wheelX = -dx * SCROLL_UNITS * setup.speed * way
        val wheelY = dy * SCROLL_UNITS * setup.speed * way
        speedX = speedX * 0.4f + wheelX / elapsed * 0.6f
        speedY = speedY * 0.4f + wheelY / elapsed * 0.6f
        moveX += wheelX
        moveY += wheelY
        val x = moveX.roundToInt()
        val y = moveY.roundToInt()
        moveX -= x
        moveY -= y
        return if (x == 0 && y == 0) emptyList() else listOf(Stroke.Scroll(x, y))
    }

    private fun swipe(dx: Float, dy: Float): List<Stroke> {
        if (gesture == Gesture.DONE) return emptyList()
        sweepX += dx
        sweepY += dy
        if (hypot(sweepX, sweepY) < SWIPE) return emptyList()
        gesture = Gesture.DONE
        return listOf(
            Stroke.Press(
                if (abs(sweepX) > abs(sweepY)) if (sweepX < 0) "ctrl+win+right" else "ctrl+win+left"
                else if (sweepY < 0) "win+tab" else "win+d",
            ),
        )
    }

    private fun end(time: Long): List<Stroke> {
        if (dragging) {
            dragging = false
            return listOf(Stroke.Button("left", false))
        }
        if (time - began >= TAP_MILLIS || travelled > slop || gesture != Gesture.UNDECIDED || held) return emptyList()
        return when (most) {
            1 -> if (setup.taps) listOf(Stroke.Click("left")) else emptyList()
            2 -> listOf(Stroke.Click("right"))
            3 -> listOf(Stroke.Click("middle"))
            else -> emptyList()
        }
    }
}

fun merged(strokes: List<Stroke>): List<Stroke> = strokes.fold(mutableListOf()) { all, next ->
    val last = all.lastOrNull()
    when {
        last is Stroke.Move && next is Stroke.Move -> all[all.lastIndex] = Stroke.Move(last.dx + next.dx, last.dy + next.dy)
        last is Stroke.Scroll && next is Stroke.Scroll -> all[all.lastIndex] = Stroke.Scroll(last.dx + next.dx, last.dy + next.dy)
        else -> all += next
    }
    all
}

data class Typed(val erased: Int, val text: String)

fun typed(before: String, after: String): Typed {
    var same = before.commonPrefixWith(after).length
    if (same > 0 && before[same - 1].isHighSurrogate()) same--
    return Typed(before.codePointCount(same, before.length), after.substring(same))
}
