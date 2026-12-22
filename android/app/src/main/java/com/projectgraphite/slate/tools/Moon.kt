package com.projectgraphite.slate.tools

import java.time.Instant
import java.time.ZoneOffset
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.sin

data class Moon(val phase: Double, val nextFull: Instant, val nextNew: Instant) {
    val lit get() = (1 - cos(2 * PI * phase)) / 2

    val name get() = listOf("New moon", "Waxing crescent", "First quarter", "Waxing gibbous", "Full moon", "Waning gibbous", "Last quarter", "Waning crescent")[floor(phase * 8 + 0.5).toInt() % 8]
}

private fun lunation(k: Double): Instant {
    val t = k / 1236.85
    val sun = Math.toRadians(2.5534 + 29.10535670 * k)
    val moon = Math.toRadians(201.5643 + 385.81693528 * k)
    val node = Math.toRadians(160.7108 + 390.67050284 * k)
    val eccentricity = 1 - 0.002516 * t
    val full = k != floor(k)
    val correction = (if (full) -0.40614 else -0.40720) * sin(moon) +
        (if (full) 0.17302 else 0.17241) * eccentricity * sin(sun) +
        (if (full) 0.01614 else 0.01608) * sin(2 * moon) +
        (if (full) 0.01043 else 0.01039) * sin(2 * node) +
        (if (full) 0.00734 else 0.00739) * eccentricity * sin(moon - sun) -
        (if (full) 0.00515 else 0.00514) * eccentricity * sin(moon + sun)
    val julian = 2451550.09766 + 29.530588861 * k + 0.00015437 * t * t + correction
    return Instant.ofEpochMilli(((julian - 2440587.5) * 86_400_000).toLong() - 69_000)
}

fun moonAt(now: Instant): Moon {
    val date = now.atZone(ZoneOffset.UTC)
    var k = floor((date.year + date.dayOfYear / 365.25 - 2000) * 12.3685) + 1
    while (lunation(k) > now) k--
    while (lunation(k + 1) <= now) k++
    val before = lunation(k)
    val full = lunation(k + 0.5)
    val after = lunation(k + 1)
    val share = { from: Instant, to: Instant -> (now.toEpochMilli() - from.toEpochMilli()).toDouble() / (to.toEpochMilli() - from.toEpochMilli()) }
    return Moon(if (now < full) 0.5 * share(before, full) else 0.5 + 0.5 * share(full, after), if (now < full) full else lunation(k + 1.5), after)
}
