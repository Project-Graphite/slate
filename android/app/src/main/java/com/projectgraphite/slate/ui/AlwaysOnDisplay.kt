package com.projectgraphite.slate.ui

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.BiasAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.board.AodPicture
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.widgets.SoundBars
import com.projectgraphite.slate.widgets.allBatteries
import com.projectgraphite.slate.link.Media
import com.projectgraphite.slate.link.Spotify
import com.projectgraphite.slate.link.isLow
import com.projectgraphite.slate.link.title
import com.projectgraphite.slate.widgets.glyph
import com.projectgraphite.slate.widgets.clockFormat
import com.projectgraphite.slate.widgets.coverColour
import com.projectgraphite.slate.widgets.degrees
import com.projectgraphite.slate.widgets.rememberAgenda
import com.projectgraphite.slate.widgets.rememberLargeCover
import com.projectgraphite.slate.widgets.weatherIcon
import java.time.Instant
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter

private const val CELLS = 12

@Composable
private fun rememberBehind(preferences: Preferences, connected: Boolean, width: Int, height: Int): ImageBitmap? = when (preferences.aodPicture) {
    AodPicture.OWN -> rememberPicture(preferences.aodOwn)
    AodPicture.FOLDER -> if (connected) rememberPcPhoto(width, height) else null
    AodPicture.NONE, AodPicture.COVER -> null
}

private class Hanging(var cover: WallCover? = null)

@Composable
private fun rememberWall(song: Media, spotify: Spotify?): WallCover? {
    val sent by LocalSlate.current.cover.collectAsStateWithLifecycle()
    val large = rememberLargeCover(spotify?.takeIf { it.title == song.title }?.cover.orEmpty())
    val hanging = remember { Hanging() }
    val now = remember(sent, large) { sent?.image?.let { image -> WallCover(large ?: image, sent!!.soft!!) } }
    if (sent?.key == song.art) hanging.cover = now
    return hanging.cover
}

private fun dayOf(now: ZonedDateTime) = DateTimeFormatter.ofPattern("EEEE d MMMM").format(now)

fun veilOver(colours: List<Color>, ink: Color): Float =
    (5..18).map { it / 20f }.firstOrNull { veil -> colours.all { contrastOf(ink, Color(it.red * (1 - veil), it.green * (1 - veil), it.blue * (1 - veil))) >= 4.5f } } ?: 0.95f

fun ImageBitmap.colours(): List<Color> = IntArray(CELLS * CELLS).also { Bitmap.createScaledBitmap(asAndroidBitmap(), CELLS, CELLS, true).getPixels(it, 0, CELLS, 0, 0, CELLS, CELLS) }.map { Color(it) }

class Said(val icon: String, val text: String, val warns: Boolean = false, val part: String = "", val on: Boolean = true)

private fun Example?.part(key: String, on: Boolean) = if (this == null || key.isEmpty()) Modifier else parts.placed(key).alpha(if (on) 1f else 0.28f)

@Composable
private fun rememberSaid(preferences: Preferences, connected: Boolean, power: Power, now: ZonedDateTime, example: Example?): List<Said> {
    val clock = clockFormat()
    val batteries by LocalSlate.current.link.topics.batteries.value.collectAsStateWithLifecycle()
    val event = rememberAgenda().firstOrNull { !it.allDay && it.starts > now && it.starts < now.plusHours(12) }?.let { "${clock.format(it.starts)} ${it.title}" } ?: example?.event
    val ring = clocks()?.next
    val low = allBatteries(batteries.takeIf { connected }, power).filter { it.isLow(preferences.lowBattery) }.take(if (example == null) 3 else 1).map { it.glyph to "${it.title} ${it.level}%" }.ifEmpty { listOfNotNull(example?.low) }
    return listOfNotNull(
        event?.takeIf { preferences.aodEvents || example != null }?.let { Said("calendar", it, part = "aodEvents", on = preferences.aodEvents) },
        ring?.let { Said("bell", "Next ring at ${clock.format(Instant.ofEpochMilli(it).atZone(ZoneId.systemDefault()))}") },
    ) + low.filter { preferences.aodBatteries || example != null }.map { (icon, text) -> Said(icon, text, true, "aodBatteries", preferences.aodBatteries) }
}

@Composable
private fun rememberSky(preferences: Preferences, example: Example?): Pair<String, String>? {
    val weather by LocalSlate.current.link.topics.weather.value.collectAsStateWithLifecycle()
    return (weather?.takeIf { it.place != null }?.let { weatherIcon(it.code, it.day) to degrees(it.temp) } ?: example?.sky).takeIf { preferences.aodWeather || example != null }
}

@Composable
fun AlwaysOnDisplay(preferences: Preferences, connected: Boolean, power: Power, shift: Pair<Int, Int>, moves: Boolean, example: Example? = null) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val media by slate.link.topics.media.value.collectAsStateWithLifecycle()
    val spotify by slate.link.topics.spotify.value.collectAsStateWithLifecycle()
    val now = Instant.ofEpochMilli(rememberTick(60_000)).atZone(ZoneId.systemDefault())
    val song = media?.takeIf { connected && it.playing } ?: example?.song
    val mine = spotify?.takeIf { it.reached && song?.app == "Spotify" }
    val said = rememberSaid(preferences, connected, power, now, example)
    val sky = rememberSky(preferences, example)
    val bars = @Composable { modifier: Modifier, strength: Float ->
        if (preferences.restBars && moves) SoundBars(coverColour(song?.art.orEmpty(), preferences.colour), strength, modifier, example?.bands)
    }
    BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black)) {
        val low = Modifier.align(Alignment.BottomCenter).fillMaxWidth()
        val wall = if (preferences.aodPicture == AodPicture.COVER && song != null) rememberWall(song, mine) ?: example?.cover else null
        if (wall != null && song != null) return@BoxWithConstraints AlbumWall(song, wall, mine?.queue ?: example?.next.orEmpty(), preferences.colour, moves, shift, { bars(low.fillMaxHeight(0.12f), 0.32f) }) {
            if (preferences.aodClock || example != null) Beside(now, sky, said, preferences, example)
        }
        val behind = rememberBehind(preferences, connected, constraints.maxWidth, constraints.maxHeight)
        val alone = behind != null && !preferences.aodClock
        val (quiet, dangers) = if (behind == null) palette.muted to palette.danger else palette.ink to palette.ink
        behind?.let {
            Image(
                it, null, Modifier.fillMaxSize().scale(1.04f).offset(shift.first.dp, shift.second.dp), contentScale = ContentScale.Crop,
                colorFilter = shaded(Color.Black, if (alone) 0f else remember(it) { veilOver(it.colours(), palette.ink) }),
            )
        }
        bars(low.fillMaxHeight(0.24f), 0.5f)
        if (alone && example == null) return@BoxWithConstraints
        val size = with(LocalDensity.current) { minOf(maxWidth * 0.26f, maxHeight * 0.4f).toSp() }
        Column(
            Modifier.fillMaxWidth(0.8f).align(BiasAlignment(shift.first / 8f, shift.second / 8f)).alpha(if (alone) 0.28f else 1f),
            Arrangement.spacedBy(14.dp),
            Alignment.CenterHorizontally,
        ) {
            Text(clockFormat().format(now), example.part("aodClock", true), palette.ink, style = Type.figure.copy(fontSize = size, lineHeight = size), maxLines = 1, softWrap = false)
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                Line(dayOf(now), style = Type.title, color = quiet)
                sky?.let { (icon, warmth) ->
                    Row(example.part("aodWeather", preferences.aodWeather), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                        Glyph(icon, tint = quiet)
                        Line(warmth, style = Type.title, color = quiet)
                    }
                }
            }
            song?.takeIf { preferences.aodMusic || example != null }?.let { AodFact("music", listOf(it.title, it.artist).filter(String::isNotEmpty).joinToString(", "), quiet, example.part("aodMusic", preferences.aodMusic)) }
            said.forEach { AodFact(it.icon, it.text, if (it.warns) dangers else quiet, example.part(it.part, it.on)) }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Beside(now: ZonedDateTime, sky: Pair<String, String>?, said: List<Said>, preferences: Preferences, example: Example?) = Column(Modifier.fillMaxWidth().alpha(if (preferences.aodClock) 1f else 0.28f), Arrangement.spacedBy(8.dp)) {
    val quiet = LocalPalette.current.ink.copy(alpha = 0.72f)
    Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        Text(clockFormat().format(now), Modifier.alignByBaseline().then(example.part("aodClock", true)), style = Type.figure.copy(fontSize = 34.sp, lineHeight = 40.sp), maxLines = 1, softWrap = false)
        Line(dayOf(now), Modifier.alignByBaseline(), Type.body, quiet)
        sky?.let { (_, warmth) -> Line(warmth, Modifier.alignByBaseline().then(example.part("aodWeather", preferences.aodWeather)), Type.body, quiet) }
    }
    if (said.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(18.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        said.forEach {
            Row(example.part(it.part, it.on), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Glyph(it.icon, tint = quiet, size = 18.dp)
                Line(it.text, style = Type.small, color = quiet)
            }
        }
    }
}

@Composable
fun AodFact(icon: String, text: String, color: Color, modifier: Modifier = Modifier) =
    Row(modifier.widthIn(max = 560.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Glyph(icon, tint = color)
        Line(text, style = Type.headline, color = color)
    }
