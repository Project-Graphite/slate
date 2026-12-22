package com.projectgraphite.slate.tools

import java.time.LocalDate
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.ZonedDateTime
import java.time.chrono.HijrahDate
import java.time.temporal.ChronoField
import kotlin.math.abs
import kotlin.math.acos
import kotlin.math.asin
import kotlin.math.atan
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.roundToLong
import kotlin.math.sin
import kotlin.math.tan

enum class Prayer(val title: String) { FAJR("Fajr"), SUNRISE("Sunrise"), DHUHR("Dhuhr"), ASR("Asr"), MAGHRIB("Maghrib"), ISHA("Isha") }

private class Method(val fajr: Double, val isha: Double = 0.0, val after: Int = 0, val ramadan: Int = after, val offsets: Map<Prayer, Int> = emptyMap())

private val methods = mapOf(
    "mwl" to Method(18.0, 17.0),
    "isna" to Method(15.0, 15.0),
    "egypt" to Method(19.5, 17.5),
    "makkah" to Method(18.5, after = 90, ramadan = 120),
    "diyanet" to Method(18.0, 17.0, offsets = mapOf(Prayer.SUNRISE to -7, Prayer.DHUHR to 5, Prayer.ASR to 4, Prayer.MAGHRIB to 7)),
    "karachi" to Method(18.0, 18.0),
)

data class Place(val latitude: Double, val longitude: Double, val name: String = "")

fun placeOf(text: String): Place? {
    val parts = text.split(',', limit = 3).map(String::trim)
    val latitude = parts.getOrNull(0)?.toDoubleOrNull()?.takeIf { abs(it) <= 90 } ?: return null
    val longitude = parts.getOrNull(1)?.toDoubleOrNull()?.takeIf { abs(it) <= 180 } ?: return null
    return Place(latitude, longitude, parts.getOrNull(2).orEmpty())
}

data class PrayerDay(val times: Map<Prayer, ZonedDateTime>, val estimated: Boolean)

private fun sind(a: Double) = sin(Math.toRadians(a))
private fun cosd(a: Double) = cos(Math.toRadians(a))
private fun tand(a: Double) = tan(Math.toRadians(a))
private fun hours(value: Double) = value - 24 * floor(value / 24)
private fun turn(value: Double) = value - 360 * floor(value / 360)

private fun sun(julian: Double): Pair<Double, Double> {
    val days = julian - 2451545.0
    val anomaly = turn(357.529 + 0.98560028 * days)
    val mean = turn(280.459 + 0.98564736 * days)
    val longitude = turn(mean + 1.915 * sind(anomaly) + 0.020 * sind(2 * anomaly))
    val tilt = 23.439 - 0.00000036 * days
    val ascension = Math.toDegrees(atan2(cosd(tilt) * sind(longitude), cosd(longitude))) / 15
    return Math.toDegrees(asin(sind(tilt) * sind(longitude))) to mean / 15 - hours(ascension)
}

fun prayerDay(date: LocalDate, place: Place, zone: ZoneId, method: String, hanafi: Boolean, midnight: Boolean): PrayerDay {
    val chosen = methods[method] ?: methods.getValue("mwl")
    val latitude = place.latitude
    val julian = date.toEpochDay() + 2440587.5 - place.longitude / 360
    fun noon(part: Double) = hours(12 - sun(julian + part).second)
    fun at(angle: Double, part: Double, before: Boolean): Double {
        val declination = sun(julian + part).first
        val turned = (-sind(angle) - sind(declination) * sind(latitude)) / (cosd(declination) * cosd(latitude))
        if (turned < -1 || turned > 1) return Double.NaN
        val half = Math.toDegrees(acos(turned)) / 15
        return noon(part) + if (before) -half else half
    }
    val fixed = if (chosen.after == 0) null else if (HijrahDate.from(date).get(ChronoField.MONTH_OF_YEAR) == 9) chosen.ramadan else chosen.after
    var times = listOf(5.0, 6.0, 12.0, 13.0, 18.0, 18.0)
    repeat(2) {
        val part = times.map { it / 24 }
        val asrAngle = -Math.toDegrees(atan(1 / ((if (hanafi) 2 else 1) + tand(abs(latitude - sun(julian + part[3]).first)))))
        val sunset = at(0.833, part[4], false)
        val found = listOf(
            at(chosen.fajr, part[0], true),
            at(0.833, part[1], true),
            noon(part[2]),
            at(asrAngle, part[3], false),
            sunset,
            if (fixed != null) sunset + fixed / 60.0 else at(chosen.isha, part[5], false),
        )
        times = if (it == 0) found.mapIndexed { index, value -> if (value.isNaN()) times[index] else value } else found
    }
    val (fajr, rise, dhuhr, asr, set) = times
    var isha = times[5]
    val sunrise = if (rise.isNaN()) dhuhr - 6 else rise
    val sunset = if (set.isNaN()) dhuhr + 6 else set
    val night = hours(sunrise - sunset)
    val limit = { angle: Double -> (if (midnight) 0.5 else angle / 60) * night }
    val early = if (fajr.isNaN() || hours(sunrise - fajr) > limit(chosen.fajr)) sunrise - limit(chosen.fajr) else fajr
    if (fixed != null) isha = sunset + fixed / 60.0
    else if (isha.isNaN() || hours(isha - sunset) > limit(chosen.isha)) isha = sunset + limit(chosen.isha)
    val start = date.atStartOfDay(ZoneOffset.UTC)
    val all = listOf(early, sunrise, dhuhr, if (asr.isNaN()) (dhuhr + sunset) / 2 else asr, sunset, isha)
    return PrayerDay(
        Prayer.entries.associateWith { prayer ->
            start.plusMinutes(((all[prayer.ordinal] - place.longitude / 15) * 60).roundToLong() + (chosen.offsets[prayer] ?: 0)).withZoneSameInstant(zone)
        },
        rise.isNaN() || set.isNaN(),
    )
}
