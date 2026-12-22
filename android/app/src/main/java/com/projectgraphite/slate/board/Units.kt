package com.projectgraphite.slate.board

import com.projectgraphite.slate.link.weekStart
import kotlinx.serialization.Serializable
import java.time.DayOfWeek
import java.time.temporal.WeekFields
import java.util.Locale
import kotlin.math.roundToInt

enum class Hours(val title: String) { AUTO("PC's setting"), H24("24 hour"), H12("12 hour") }

enum class WeekStart(val title: String, val day: DayOfWeek?) { AUTO("PC's region", null), MONDAY("Monday", DayOfWeek.MONDAY), SATURDAY("Saturday", DayOfWeek.SATURDAY), SUNDAY("Sunday", DayOfWeek.SUNDAY) }

enum class Degrees(val title: String) { AUTO("Region"), CELSIUS("°C"), FAHRENHEIT("°F") }

enum class Wind(val title: String) { AUTO("Region"), KMH("km/h"), MPH("mph"), MS("m/s"), KNOTS("Knots") }

enum class Rain(val title: String) { AUTO("Region"), MM("mm"), INCH("Inches") }

enum class Pressure(val title: String) { AUTO("Region"), HPA("hPa"), INHG("inHg"), MMHG("mmHg") }

enum class Traffic(val title: String) { BYTES("Bytes per second"), BITS("Bits per second") }

private val imperial = setOf("US", "LR", "MM")
private val fahrenheit = imperial + setOf("BS", "KY", "PW", "FM", "MH")

private fun american(countries: Set<String>, country: String) =
    Locale.getDefault().getUnicodeLocaleType("ms")?.let { it == "ussystem" || country in countries - imperial } ?: (country in countries)

@Serializable
data class Units(
    val hours: Hours = Hours.AUTO,
    val week: WeekStart = WeekStart.AUTO,
    val degrees: Degrees = Degrees.AUTO,
    val wind: Wind = Wind.AUTO,
    val rain: Rain = Rain.AUTO,
    val pressure: Pressure = Pressure.AUTO,
    val network: Traffic = Traffic.BYTES,
) {
    fun inFahrenheit(country: String = Locale.getDefault().country) = degrees == Degrees.FAHRENHEIT || degrees == Degrees.AUTO && american(fahrenheit, country)

    fun inInches(country: String = Locale.getDefault().country) = rain == Rain.INCH || rain == Rain.AUTO && american(imperial, country)

    fun temperature(celsius: Double, country: String = Locale.getDefault().country) = (if (inFahrenheit(country)) celsius * 9 / 5 + 32 else celsius).roundToInt()

    fun speed(kmh: Double, country: String = Locale.getDefault().country): String {
        val chosen = if (wind != Wind.AUTO) wind else if (american(imperial, country) || country == "GB") Wind.MPH else Wind.KMH
        val factor = when (chosen) {
            Wind.MPH -> 0.621371
            Wind.MS -> 1 / 3.6
            Wind.KNOTS -> 0.539957
            else -> 1.0
        }
        return "${(kmh * factor).roundToInt()} ${if (chosen == Wind.KNOTS) "kn" else chosen.title}"
    }

    fun depth(millimetres: Double, country: String = Locale.getDefault().country) =
        if (inInches(country)) "%.2f in".format(Locale.ROOT, millimetres / 25.4) else "%.1f mm".format(Locale.ROOT, millimetres)

    fun air(hectopascals: Double, country: String = Locale.getDefault().country) = when (if (pressure != Pressure.AUTO) pressure else if (american(imperial, country)) Pressure.INHG else Pressure.HPA) {
        Pressure.INHG -> "%.2f inHg".format(Locale.ROOT, hectopascals * 0.02953)
        Pressure.MMHG -> "${(hectopascals * 0.750062).roundToInt()} mmHg"
        else -> "${hectopascals.roundToInt()} hPa"
    }

    fun volume(millilitres: Int, country: String = Locale.getDefault().country) =
        if (inInches(country)) "${(millilitres / 29.5735).roundToInt()} fl oz" else "$millilitres ml"

    fun weeks(locale: Locale = Locale.getDefault()): WeekFields = WeekFields.of(locale).let { region -> (week.day ?: locale.weekStart())?.let { WeekFields.of(it, region.minimalDaysInFirstWeek) } ?: region }
}
