package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.BiasAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.widgets.allBatteries
import com.projectgraphite.slate.link.isLow
import com.projectgraphite.slate.link.title
import com.projectgraphite.slate.widgets.glyph
import com.projectgraphite.slate.widgets.clockFormat
import com.projectgraphite.slate.widgets.degrees
import com.projectgraphite.slate.widgets.rememberAgenda
import com.projectgraphite.slate.widgets.weatherIcon
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

@Composable
fun AlwaysOnDisplay(preferences: Preferences, connected: Boolean, power: Power, shift: Pair<Int, Int>) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val media by slate.link.topics.media.value.collectAsStateWithLifecycle()
    val agents by slate.link.topics.agents.value.collectAsStateWithLifecycle()
    val approvals by slate.link.topics.approvals.value.collectAsStateWithLifecycle()
    val batteries by slate.link.topics.batteries.value.collectAsStateWithLifecycle()
    val weather by slate.link.topics.weather.value.collectAsStateWithLifecycle()
    val now = Instant.ofEpochMilli(rememberTick(60_000)).atZone(ZoneId.systemDefault())
    val clock = clockFormat()
    BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black)) {
        if (preferences.aodPhotos && connected) PcPhoto(0.65f, Color.Black)
        val size = with(LocalDensity.current) { (minOf(maxWidth * 0.26f, maxHeight * 0.4f) * (preferences.aodSize / 100f)).toSp() }
        Column(
            Modifier.fillMaxWidth(0.8f).align(BiasAlignment(shift.first / 8f, shift.second / 8f)),
            Arrangement.spacedBy(14.dp),
            Alignment.CenterHorizontally,
        ) {
            Text(clock.format(now), color = palette.ink, style = Type.figure.copy(fontSize = size, lineHeight = size), maxLines = 1, softWrap = false)
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                Line(DateTimeFormatter.ofPattern("EEEE d MMMM").format(now), style = Type.title, color = palette.muted)
                weather?.takeIf { preferences.aodWeather && it.place != null }?.let {
                    Glyph(weatherIcon(it.code, it.day), tint = palette.muted)
                    Line(degrees(it.temp), style = Type.title, color = palette.muted)
                }
            }
            media?.takeIf { preferences.aodMusic && connected && it.playing }?.let { Fact("music", listOf(it.title, it.artist).filter(String::isNotEmpty).joinToString(", ")) }
            rememberAgenda().takeIf { preferences.aodEvents }?.firstOrNull { !it.allDay && it.starts > now && it.starts < now.plusHours(12) }?.let { Fact("calendar", "${clock.format(it.starts)} ${it.title}") }
            slate.store.board.value.tools.next()?.let { Fact("bell", "Next ring at ${clock.format(Instant.ofEpochMilli(it).atZone(ZoneId.systemDefault()))}") }
            (agents?.requests.orEmpty().size + approvals?.requests.orEmpty().size).takeIf { preferences.aodAgents && connected && it > 0 }?.let { Fact("sparkle", if (it == 1) "An agent is waiting for you" else "$it agents are waiting for you", palette.ink) }
            if (preferences.aodBatteries) allBatteries(batteries.takeIf { connected }, power).filter { it.isLow(preferences.lowBattery) }.take(3).forEach { Fact(it.glyph, "${it.title} ${it.level}%", palette.danger) }
        }
    }
}

@Composable
private fun Fact(icon: String, text: String, color: Color = LocalPalette.current.muted) =
    Row(Modifier.widthIn(max = 560.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Glyph(icon, tint = color)
        Line(text, style = Type.headline, color = color)
    }
