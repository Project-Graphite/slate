package com.projectgraphite.slate.widgets

import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.WEATHER_DETAILS
import com.projectgraphite.slate.board.WEATHER_VIEW
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.ui.LocalUnits
import com.projectgraphite.slate.link.Weather
import com.projectgraphite.slate.link.WeatherHour
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Figure
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.PlacesSheet
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.WeatherSheet
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.format.TextStyle
import java.util.Locale
import kotlin.math.roundToInt

fun weatherIcon(code: Int, day: Boolean = true) = when (code) {
    0 -> if (day) "sun" else "moon"
    1, 2 -> if (day) "partCloud" else "cloud"
    3 -> "cloud"
    45, 48 -> "fog"
    in 71..77, 85, 86 -> "snow"
    in 95..99 -> "storm"
    else -> "rain"
}

private fun weatherName(code: Int) = when (code) {
    0 -> "Clear"
    1 -> "Mostly clear"
    2 -> "Partly cloudy"
    3 -> "Cloudy"
    45, 48 -> "Fog"
    in 51..57 -> "Drizzle"
    in 71..77, 85, 86 -> "Snow"
    in 95..99 -> "Thunderstorm"
    else -> "Rain"
}

@Composable
fun degrees(value: Double?) = value?.let { "${LocalUnits.current.temperature(it)}°" } ?: "–"

@Composable
fun WeatherWidget(tile: Tile) {
    val weather by LocalSlate.current.link.topics.weather.value.collectAsStateWithLifecycle()
    val sheets = LocalSheets.current
    val known = weather
    Card(title = known?.place, detail = WeatherSheet().takeIf { known?.place != null }) {
        when {
            known == null -> Hint("Waiting for the forecast")
            known.place == null -> Column(Modifier.align(Alignment.Center)) { TextButton("Choose a place", icon = "search") { sheets.open(PlacesSheet()) } }
            else -> Forecast(known, tile[WEATHER_VIEW], tile.shows(WEATHER_DETAILS))
        }
    }
}

@Composable
private fun Forecast(weather: Weather, view: String, details: Boolean) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val palette = LocalPalette.current
    val clock = clockFormat()
    val hours = (maxWidth / 58.dp).toInt()
    val units = LocalUnits.current
    val roomForHours = view != "days" && maxHeight > 190.dp
    val roomForSun = maxHeight > 230.dp
    val used = (if (roomForHours) 224.dp else 146.dp) + if (details) 30.dp else 0.dp
    val days = if (view != "hours" && maxHeight > used) ((maxHeight - used) / 30.dp).toInt() else 0
    Column(Modifier.fillMaxSize(), Arrangement.spacedBy(12.dp)) {
        Row(Modifier.fillMaxWidth().weight(1f), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Figure(degrees(weather.temp), Modifier.weight(1f).height(96.dp), limit = 84.dp)
            Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp), Alignment.End) {
                Glyph(weatherIcon(weather.code, weather.day), size = 30.dp)
                Line(weatherName(weather.code), style = Type.label)
                Line("Feels ${degrees(weather.feels)}", style = Type.small, color = palette.muted)
            }
        }
        if (roomForHours) Hourly(weather.hours.drop(1).take(hours))
        val today = weather.days.firstOrNull()
        if (roomForSun && today?.sunrise != null && today.sunset != null) Line(
            "Sun ${clock.format(LocalDateTime.parse(today.sunrise))} to ${clock.format(LocalDateTime.parse(today.sunset))}, rain ${today.chance ?: 0}%",
            style = Type.small,
            color = palette.muted,
        )
        if (details && roomForSun) Line(
            listOfNotNull(
                weather.wind?.let { "Wind ${units.speed(it)}" },
                weather.pressure?.let { units.air(it) },
                weather.uv?.let { "UV ${it.roundToInt()}" },
                weather.air?.index?.let { "Air ${airName(it)}" },
            ).joinToString(", "),
            style = Type.small,
            color = palette.muted,
        )
        weather.days.drop(1).take(days).forEach {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Line(LocalDate.parse(it.date).dayOfWeek.getDisplayName(TextStyle.SHORT, Locale.getDefault()), Modifier.weight(1f), Type.small, palette.muted)
                Glyph(weatherIcon(it.code), size = 18.dp)
                Line(degrees(it.low), Modifier.widthIn(min = 36.dp), Type.small, palette.muted)
                Line(degrees(it.high), Modifier.widthIn(min = 36.dp), Type.label)
            }
        }
    }
}

@Composable
fun Hourly(hours: List<WeatherHour>) = Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
    val clock = clockFormat()
    hours.forEach {
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Line(clock.format(LocalDateTime.parse(it.time)), style = Type.small, color = LocalPalette.current.muted)
            Glyph(weatherIcon(it.code, it.day == 1), size = 20.dp)
            Line(degrees(it.temp), style = Type.label)
        }
    }
}
