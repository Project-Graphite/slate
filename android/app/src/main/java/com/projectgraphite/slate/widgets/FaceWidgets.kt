package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.board.get
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.DIAL_FACE
import com.projectgraphite.slate.board.DIAL_SECONDS
import com.projectgraphite.slate.board.NEXT_ALL_DAY
import com.projectgraphite.slate.board.PRAYER_SUNRISE
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.calendar.callLink
import com.projectgraphite.slate.ui.rememberDetails
import com.projectgraphite.slate.calendar.Event
import com.projectgraphite.slate.calendar.countdown
import com.projectgraphite.slate.calendar.span
import com.projectgraphite.slate.ui.pcData
import com.projectgraphite.slate.ui.rememberPcNow
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.EventSheet
import com.projectgraphite.slate.ui.Figure
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.MonthSheet
import com.projectgraphite.slate.ui.PrayerSheet
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberTick
import java.time.Instant
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import kotlin.math.cos
import kotlin.math.sin

@Composable
fun rememberNowAt(step: Long, zone: ZoneId = ZoneId.systemDefault()): ZonedDateTime = Instant.ofEpochMilli(maxOf(rememberTick(step), LocalSlate.current.link.pcNow() - step)).atZone(zone)

@Composable
fun DialWidget(tile: Tile) {
    val palette = LocalPalette.current
    val seconds = tile.shows(DIAL_SECONDS)
    val zone = tile.zones.lastOrNull()
    val now = rememberNowAt(if (seconds) 1_000 else 60_000, zone?.let(ZoneId::of) ?: ZoneId.systemDefault())
    val face = tile[DIAL_FACE]
    Card(padding = 10.dp) {
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            Canvas(Modifier.weight(1f).fillMaxWidth()) {
                val radius = size.minDimension / 2
                fun at(turn: Float, length: Float) = Offset(center.x + radius * length * sin(turn * 2 * Math.PI).toFloat(), center.y - radius * length * cos(turn * 2 * Math.PI).toFloat())
                if (face != "plain") (0 until 60).forEach {
                    val big = it % 5 == 0
                    if (big || radius > 70.dp.toPx()) drawLine(if (big) palette.muted else palette.faint, at(it / 60f, if (big) 0.86f else 0.93f), at(it / 60f, 0.98f), (if (big) 2 else 1).dp.toPx(), StrokeCap.Round)
                }
                if (face == "numbers") drawIntoCanvas { canvas ->
                    val paint = android.graphics.Paint().apply {
                        isAntiAlias = true
                        color = palette.ink.toArgb()
                        textAlign = android.graphics.Paint.Align.CENTER
                        textSize = radius * 0.17f
                    }
                    listOf("12", "3", "6", "9").forEachIndexed { index, number ->
                        val point = at(index / 4f, 0.68f)
                        canvas.nativeCanvas.drawText(number, point.x, point.y - (paint.ascent() + paint.descent()) / 2, paint)
                    }
                }
                val hand = { turn: Float, length: Float, width: Float, color: Color -> drawLine(color, at(turn + 0.5f, 0.08f), at(turn, length), width, StrokeCap.Round) }
                hand((now.hour % 12 + now.minute / 60f) / 12, 0.52f, radius * 0.065f, palette.ink)
                hand((now.minute + now.second / 60f) / 60, 0.78f, radius * 0.042f, palette.ink)
                if (seconds) hand(now.second / 60f, 0.84f, radius * 0.014f, palette.accent)
                drawCircle(palette.ink, radius * 0.045f)
            }
            if (zone != null) Line(tile.name.ifEmpty { cityName(zone) }, style = Type.small, color = palette.muted)
        }
    }
}

fun nextUp(events: List<Event>, now: ZonedDateTime, allDay: Boolean): Event? {
    val open = events.filter { !it.task && (allDay || !it.allDay) && (it.ends > now || it.ends == it.starts && it.starts >= now.minusMinutes(5)) }
    val soon = open.firstOrNull { it.starts > now && it.starts <= now.plusMinutes(5) }
    return soon ?: open.firstOrNull { it.starts <= now && !it.allDay } ?: open.firstOrNull()
}

fun gone(now: ZonedDateTime, start: ZonedDateTime, end: ZonedDateTime) = ((now.toEpochSecond() - start.toEpochSecond()).toFloat() / (end.toEpochSecond() - start.toEpochSecond())).coerceIn(0f, 1f)

@Composable
fun NextUpWidget(tile: Tile) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val now = rememberNowAt(30_000)
    val event = nextUp(rememberAgenda(), now, tile.shows(NEXT_ALL_DAY))
    val details = rememberDetails(event)
    val source by slate.link.topics.calendar.value.collectAsStateWithLifecycle()
    Card(title = "Next up", detail = event?.let(::EventSheet) ?: MonthSheet()) {
        if (event == null) return@Card Hint(if (source.unconnected) CONNECT else if (source == null) "Waiting for the PC" else "Nothing is planned")
        val call = event.callLink(details)
        val running = !event.allDay && event.starts <= now && event.ends > event.starts
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val roomy = maxHeight > 110.dp
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(4.dp)) {
                Line(event.title, Modifier.fillMaxWidth(), if (roomy) Type.title else Type.strong)
                Line(
                    "${countdown(event, now)}, ${if (event.allDay) "all day" else clockFormat().format(event.starts)}${if (event.starts.toLocalDate() > now.toLocalDate()) " " + DateTimeFormatter.ofPattern("EEE d MMM").format(event.starts) else ""}",
                    style = if (roomy) Type.headline else Type.small,
                    color = palette.muted,
                )
                if (running) Bar(gone(now, event.starts, event.ends), Modifier.fillMaxWidth().height(4.dp))
                if (roomy && call != null) TextButton("Join on the PC", Modifier.fillMaxWidth(), "camera", strong = true) { slate.act("link") { put("url", kotlinx.serialization.json.JsonPrimitive(call)) } }
            }
        }
    }
}

@Composable
fun PrayerWidget(tile: Tile) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val prayers = pcData(slate.link.topics.pad.prayers)
    val now = rememberPcNow(30_000)
    val clock = clockFormat()
    val time = { at: Long -> clock.format(Instant.ofEpochMilli(at).atZone(ZoneId.systemDefault())) }
    Card(title = prayers?.place?.ifEmpty { null } ?: "Prayer times", detail = PrayerSheet(tile.id)) {
        if (prayers == null) return@Card Hint("Waiting for the PC")
        val later = prayers.today.firstOrNull { it.name != "Sunrise" && it.at > now }
        val next = later ?: prayers.tomorrow.firstOrNull { it.name != "Sunrise" && it.at > now }
        if (next == null) return@Card Hint("Choose a place for the weather in Slate on the PC, or type one in the prayer times")
        val left = "${next.name} in ${span((next.at - now + 59_999) / 60_000)}"
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val shown = prayers.today.filter { it.name != "Sunrise" || tile.shows(PRAYER_SUNRISE) }
            if (maxHeight < 40.dp * shown.size) Column(Modifier.fillMaxSize()) {
                Figure(time(next.at), Modifier.weight(1f).fillMaxWidth())
                Line(left, style = Type.label)
            } else Column(Modifier.fillMaxSize()) {
                shown.forEach { prayer ->
                    val lit = prayer == later
                    val color = if (lit) palette.accent else if (prayer.at < now) palette.muted else palette.ink
                    Row(
                        Modifier.fillMaxWidth().weight(1f).clip(ControlShape).background(if (lit) palette.raised else Color.Transparent).padding(horizontal = 8.dp),
                        Arrangement.SpaceBetween,
                        Alignment.CenterVertically,
                    ) {
                        Line(prayer.name, style = Type.strong, color = color)
                        Line(time(prayer.at), style = Type.strong, color = color)
                    }
                }
                Line(if (prayers.estimated) "$left, estimated this far north or south" else left, Modifier.padding(top = 6.dp), Type.small, palette.muted)
            }
        }
    }
}
