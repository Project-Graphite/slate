package com.projectgraphite.slate.board

import java.util.Locale
import kotlin.math.ln

private const val DARK_BELOW = 4f
private const val BRIGHT_ROOM = 2_000f

fun clockMinutes(text: String): Int? {
    val (hours, minutes) = Regex("""(\d{1,2})[:.](\d{2})""").matchEntire(text.trim())?.destructured?.let { (h, m) -> h.toInt() to m.toInt() } ?: return null
    return (hours * 60 + minutes).takeIf { hours < 24 && minutes < 60 }
}

fun clockText(minutes: Int) = "%02d:%02d".format(Locale.ROOT, minutes / 60, minutes % 60)

fun Preferences.nightNow(minute: Int, lux: Float?, awayMillis: Long): Boolean {
    val from = clockMinutes(nightFrom)
    val to = clockMinutes(nightTo)
    val timed = nightAt && from != null && to != null && if (from <= to) minute >= from && minute < to else minute >= from || minute < to
    return timed || nightDark && lux != null && lux < DARK_BELOW || nightAway > 0 && awayMillis >= nightAway * 60_000L
}

fun roomBrightness(lux: Float): Float = (0.04f + 0.96f * ln(1f + lux) / ln(1f + BRIGHT_ROOM)).coerceIn(0.04f, 1f)

fun Board.homeIndex() = pages.indexOfFirst { it.id == preferences.homePage }.takeIf { it >= 0 } ?: pages.indexOfFirst { it.id != preferences.dropPage }.coerceAtLeast(0)

fun Board.placed(id: String, at: Int): Board {
    val moving = pages.first { it.id == id }
    val rest = pages - moving
    val next = rest.filter { it.id != dropped?.id }.getOrNull(at)
    return copy(pages = rest.toMutableList().apply { add(if (next == null) size else indexOf(next), moving) })
}

fun Board.nearestTo(id: String, before: List<String>) = pages.map(Page::id).let { now -> now.indexOf((before.takeWhile { it != id } + id).lastOrNull(now::contains)).coerceAtLeast(0) }

fun Board.turnTo(current: Int, idleMillis: Long): Int? {
    val home = homeIndex()
    val after = pages.getOrNull(current)?.look?.get("homeAfter")?.toIntOrNull() ?: preferences.homeAfter
    return home.takeIf { after > 0 && home != current && idleMillis >= after * 1_000L }
}
