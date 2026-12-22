package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.SavedPlace
import com.projectgraphite.slate.link.Weather
import com.projectgraphite.slate.link.WeatherDay
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.airName
import com.projectgraphite.slate.widgets.cityName
import com.projectgraphite.slate.widgets.clockFormat
import com.projectgraphite.slate.widgets.compass
import com.projectgraphite.slate.widgets.degrees
import com.projectgraphite.slate.widgets.offsetText
import com.projectgraphite.slate.widgets.weatherIcon
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.format.TextStyle
import java.time.temporal.ChronoUnit
import java.util.Locale
import kotlin.math.roundToInt

class WeatherSheet : Sheet("Weather", wide = true) {
    override val topics = listOf("weather")
    private var day by mutableStateOf<String?>(null)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val known by slate.link.topics.weather.value.collectAsStateWithLifecycle()
        val weather = known?.takeIf { it.place != null }
        val units = LocalUnits.current
        val clock = clockFormat()
        val place = { act: String, saved: SavedPlace -> slate.act(act) { put("place", wire.encodeToJsonElement(SavedPlace.serializer(), saved.copy(temp = null, code = null, day = null))) } }
        if (weather != null) {
            if (weather.places.size > 1) Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
                weather.places.forEach { saved ->
                    Choice("${saved.name} ${degrees(saved.temp)}", saved.name == weather.place) { place("place", saved) }
                }
            }
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
                Figure(degrees(weather.temp), Modifier.weight(1f).height(96.dp))
                Glyph(weatherIcon(weather.code, weather.day), size = 56.dp)
                Column(Modifier.weight(1f)) {
                    Line("${weather.place}, feels ${degrees(weather.feels)}")
                    Line("Wind ${weather.wind?.let(units::speed) ?: "–"} ${weather.direction?.let(::compass).orEmpty()}", color = palette.muted)
                    Line("Humidity ${weather.humidity?.roundToInt() ?: "–"}%, UV ${weather.uv?.roundToInt() ?: "–"}", color = palette.muted)
                    Line("Rain now ${units.depth(weather.rain ?: 0.0)}", color = palette.muted)
                    weather.pressure?.let { Line("Pressure ${units.air(it)}", color = palette.muted) }
                    daylightLeft(weather)?.let { Line(it, color = palette.muted) }
                    weather.air?.index?.let { Line("Air ${airName(it)} ($it), PM2.5 ${weather.air.fine?.roundToInt() ?: "–"}, PM10 ${weather.air.coarse?.roundToInt() ?: "–"}", color = palette.muted) }
                    weather.air?.let { air ->
                        val gases = listOf("NO2" to air.no2, "Ozone" to air.o3, "SO2" to air.so2, "CO" to air.co).mapNotNull { (name, value) -> value?.let { "$name ${it.roundToInt()}" } }
                        if (gases.isNotEmpty()) Line(gases.joinToString(", "), style = Type.small, color = palette.muted)
                    }
                }
            }
            val chosen = weather.days.firstOrNull { it.date == day }
            Heading(chosen?.let { "Hours of ${dayName(it)}" } ?: "Next hours")
            val hours = if (chosen == null) weather.hours.take(24) else weather.hours.filter { it.time.startsWith(chosen.date) }
            if (hours.isEmpty()) Text("Hours are only known for the next two days.", color = palette.muted)
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), Arrangement.spacedBy(14.dp)) {
                hours.forEach {
                    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Line(clock.format(LocalDateTime.parse(it.time)), style = Type.small, color = palette.muted)
                        Glyph(weatherIcon(it.code, it.day == 1), size = 22.dp)
                        Line(degrees(it.temp), style = Type.label)
                        Line("${it.chance ?: 0}%", style = Type.small, color = palette.muted)
                        Line(units.speed(it.wind ?: 0.0), style = Type.small, color = palette.muted)
                        Line("UV ${it.uv?.roundToInt() ?: 0}", style = Type.small, color = palette.muted)
                    }
                }
            }
            Heading("Days")
            weather.days.forEach { each ->
                Choice(
                    "${dayName(each)}  ${degrees(each.low)} to ${degrees(each.high)}",
                    each.date == day,
                    Modifier.fillMaxWidth(),
                    listOfNotNull(
                        "Rain ${each.chance ?: 0}%, ${units.depth(each.rain ?: 0.0)}",
                        each.wind?.let { "wind ${units.speed(it)}" },
                        each.uv?.let { "UV ${it.roundToInt()}" },
                        each.sunrise?.let { "sun ${clock.format(LocalDateTime.parse(it))} to ${each.sunset?.let { set -> clock.format(LocalDateTime.parse(set)) }}" },
                    ).joinToString(", "),
                ) { day = if (day == each.date) null else each.date }
            }
        }
        TextButton("Add a place", Modifier.fillMaxWidth(), "search") { sheets.open(PlacesSheet()) }
        weather?.places?.firstOrNull { it.name == weather.place }?.let { current ->
            HoldButton("Hold to remove ${current.name}", Modifier.fillMaxWidth(), "trash") { place("place.forget", current) }
        }
    }
}

private fun daylightLeft(weather: Weather): String? {
    val sunset = weather.days.firstOrNull()?.sunset?.let(LocalDateTime::parse) ?: return null
    val left = Duration.between(LocalDateTime.now(), sunset).toMinutes()
    return if (left <= 0 || !weather.day) null else "${left / 60} h ${left % 60} min of daylight left"
}

private fun dayName(day: WeatherDay): String {
    val date = LocalDate.parse(day.date)
    return if (date == LocalDate.now()) "Today" else date.dayOfWeek.getDisplayName(TextStyle.SHORT, Locale.getDefault()) + " ${date.dayOfMonth}"
}

class WorldSheet(private val tile: String) : Sheet("Compare hours", wide = true) {
    private var ahead by mutableIntStateOf(0)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val zones = board.tileOf(tile)?.zones.orEmpty()
        val clock = clockFormat()
        val here = Instant.ofEpochMilli(rememberTick(60_000)).atZone(ZoneId.systemDefault()).truncatedTo(ChronoUnit.MINUTES)
        val then = if (ahead == 0) here else here.truncatedTo(ChronoUnit.HOURS).plusHours(ahead.toLong())
        if (zones.isEmpty()) Text("Add cities in the widget's settings.", color = palette.muted)
        Heading(if (ahead == 0) "Now" else "${clock.format(then)} here, in $ahead hours")
        Slide(ahead * 100 / 47, false, "Hours from now", Modifier.fillMaxWidth().height(48.dp)) { ahead = (it * 47 + 50) / 100 }
        (listOf(here.zone.id) + zones).distinct().forEach { zone ->
            val there = then.withZoneSameInstant(ZoneId.of(zone))
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Line(cityName(zone))
                    Line(offsetText(then, there), style = Type.small, color = palette.muted)
                }
                Line(clock.format(there), style = Type.headline)
            }
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(2.dp)) {
                (-4..7).forEach { step ->
                    val hour = there.plusHours(step.toLong()).hour
                    val working = hour in 9..17
                    Box(
                        Modifier.weight(1f).clip(ControlShape).background(if (step == 0) palette.accent else if (working) palette.raised else palette.surface).height(30.dp),
                        Alignment.Center,
                    ) {
                        Line("$hour", style = Type.small, color = if (step == 0) palette.onInk else if (hour in 7..22) palette.ink else palette.faint)
                    }
                }
            }
        }
    }
}
