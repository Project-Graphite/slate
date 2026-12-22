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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.DIAL_FACE
import com.projectgraphite.slate.board.DIAL_SECONDS
import com.projectgraphite.slate.board.MOON_VIEW
import com.projectgraphite.slate.board.NEXT_ALL_DAY
import com.projectgraphite.slate.board.PRAYER_SUNRISE
import com.projectgraphite.slate.board.PROGRESS_ROWS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.WORD_DATE
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.calendar.Details
import com.projectgraphite.slate.calendar.Event
import com.projectgraphite.slate.calendar.countdown
import com.projectgraphite.slate.calendar.meetingLink
import com.projectgraphite.slate.calendar.span
import com.projectgraphite.slate.tools.Prayer
import com.projectgraphite.slate.tools.SEEN_PLACE
import com.projectgraphite.slate.tools.inWords
import com.projectgraphite.slate.tools.moonAt
import com.projectgraphite.slate.tools.prayerPlace
import com.projectgraphite.slate.tools.prayers
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.EventSheet
import com.projectgraphite.slate.ui.Figure
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalUnits
import com.projectgraphite.slate.ui.MonthSheet
import com.projectgraphite.slate.ui.MoonSheet
import com.projectgraphite.slate.ui.PrayerSheet
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberTick
import java.time.Duration
import java.time.Instant
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.util.Locale
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.sin

@Composable
fun rememberNowAt(step: Long, zone: ZoneId = ZoneId.systemDefault()): ZonedDateTime = Instant.ofEpochMilli(maxOf(rememberTick(step), System.currentTimeMillis() - step)).atZone(zone)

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

@Composable
fun WordsWidget(tile: Tile) {
    val palette = LocalPalette.current
    val now = rememberNowAt(30_000)
    val phrase = inWords(now.toLocalTime(), Locale.getDefault().language)
    Card {
        Column(Modifier.fillMaxSize()) {
            Line(phrase.lead, style = Type.headline, color = palette.muted)
            phrase.words.forEachIndexed { index, word -> Figure(word, Modifier.weight(1f).fillMaxWidth(), color = if (index == phrase.words.lastIndex) palette.accent else palette.ink) }
            if (tile.shows(WORD_DATE)) Line(DateTimeFormatter.ofPattern("EEEE d MMMM").format(now), style = Type.small, color = palette.muted)
        }
    }
}

fun gone(now: ZonedDateTime, start: ZonedDateTime, end: ZonedDateTime) = ((now.toEpochSecond() - start.toEpochSecond()).toFloat() / (end.toEpochSecond() - start.toEpochSecond())).coerceIn(0f, 1f)

@Composable
fun ProgressWidget(tile: Tile) {
    val palette = LocalPalette.current
    val weeks = LocalUnits.current.weeks()
    val now = rememberNowAt(60_000)
    val day = now.toLocalDate().atStartOfDay(now.zone)
    val week = now.toLocalDate().with(weeks.dayOfWeek(), 1).atStartOfDay(now.zone)
    val month = now.toLocalDate().withDayOfMonth(1).atStartOfDay(now.zone)
    val year = now.toLocalDate().withDayOfYear(1).atStartOfDay(now.zone)
    val spans = listOf(day to day.plusDays(1), week to week.plusWeeks(1), month to month.plusMonths(1), year to year.plusYears(1))
    Card(title = "Time gone") {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
            PROGRESS_ROWS.zip(spans).filter { tile.shows(it.first) }.forEach { (row, span) ->
                val share = gone(now, span.first, span.second)
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                        Line(row.title, style = Type.label)
                        Line("${(share * 100).toInt()}%", style = Type.small, color = palette.muted)
                    }
                    Bar(share, Modifier.fillMaxWidth().height(4.dp))
                }
            }
        }
    }
}

fun nextUp(events: List<Event>, now: ZonedDateTime, allDay: Boolean): Event? {
    val open = events.filter { !it.task && (allDay || !it.allDay) && (it.ends > now || it.ends == it.starts && it.starts >= now.minusMinutes(5)) }
    val soon = open.firstOrNull { it.starts > now && it.starts <= now.plusMinutes(5) }
    return soon ?: open.firstOrNull { it.starts <= now && !it.allDay } ?: open.firstOrNull()
}

@Composable
fun NextUpWidget(tile: Tile) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val now = rememberNowAt(30_000)
    val event = nextUp(rememberAgenda(), now, tile.shows(NEXT_ALL_DAY))
    val details by produceState<Details?>(null, event?.device) { value = event?.device?.let { slate.calendar.details(it) } }
    Card(title = "Next up", detail = event?.let(::EventSheet) ?: MonthSheet()) {
        if (event == null) return@Card Hint("Nothing is planned")
        val call = details?.link ?: meetingLink(details?.location ?: event.location.orEmpty(), details?.description.orEmpty())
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
    val weather by slate.link.topics.weather.value.collectAsStateWithLifecycle()
    val here = weather?.places?.firstOrNull { it.name == weather?.place }?.let { "${it.latitude}, ${it.longitude}, ${it.name}" }
    LaunchedEffect(here) {
        if (here != null && tile.options[SEEN_PLACE] != here && slate.link.synced) slate.store.changeTile(tile.id) { it.copy(options = it.options + (SEEN_PLACE to here)) }
    }
    val place = tile.prayerPlace()
    val now = rememberNowAt(30_000)
    val today = now.toLocalDate()
    val day = remember(place, today, tile.options) { place?.let { tile.prayers(today, it, now.zone) } }
    Card(title = place?.name?.ifEmpty { null } ?: "Prayer times", detail = PrayerSheet(tile.id)) {
        if (place == null || day == null) return@Card Hint("Choose a place for the weather in Slate, or type one in this widget's settings")
        val later = day.times.entries.firstOrNull { it.key != Prayer.SUNRISE && it.value > now }
        val next = later?.toPair() ?: tile.prayers(today.plusDays(1), place, now.zone).times.getValue(Prayer.FAJR).let { Prayer.FAJR to it }
        val left = "${next.first.title} in ${span((Duration.between(now, next.second).seconds + 59) / 60)}"
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val shown = day.times.entries.filter { it.key != Prayer.SUNRISE || tile.shows(PRAYER_SUNRISE) }
            if (maxHeight < 40.dp * shown.size) Column(Modifier.fillMaxSize()) {
                Figure(clockFormat().format(next.second), Modifier.weight(1f).fillMaxWidth())
                Line(left, style = Type.label)
            } else Column(Modifier.fillMaxSize()) {
                shown.forEach { (prayer, at) ->
                    val lit = later != null && prayer == next.first
                    Row(
                        Modifier.fillMaxWidth().weight(1f).clip(ControlShape).background(if (lit) palette.raised else Color.Transparent).padding(horizontal = 8.dp),
                        Arrangement.SpaceBetween,
                        Alignment.CenterVertically,
                    ) {
                        Line(prayer.title, style = Type.strong, color = if (lit) palette.accent else if (at < now) palette.muted else palette.ink)
                        Line(clockFormat().format(at), style = Type.strong, color = if (lit) palette.accent else if (at < now) palette.muted else palette.ink)
                    }
                }
                Line(if (day.estimated) "$left, estimated this far north or south" else left, Modifier.padding(top = 6.dp), Type.small, palette.muted)
            }
        }
    }
}

@Composable
fun MoonDisc(phase: Double, south: Boolean, modifier: Modifier) {
    val palette = LocalPalette.current
    Canvas(modifier) {
        val radius = size.minDimension / 2 * 0.96f
        val waxing = phase < 0.5
        val turned = if (waxing) phase else 1 - phase
        drawCircle(palette.outline, radius)
        scale(if (waxing != south) 1f else -1f, 1f) {
            val outer = Rect(center, radius)
            val curve = radius * abs(cos(turned * 2 * Math.PI)).toFloat()
            val path = Path().apply {
                arcTo(outer, -90f, 180f, true)
                arcTo(Rect(center.x - curve, outer.top, center.x + curve, outer.bottom), 90f, if (turned < 0.25) -180f else 180f, false)
                close()
            }
            drawPath(path, palette.ink)
        }
    }
}

fun daysUntil(at: Instant, now: ZonedDateTime) = when (val days = ChronoUnit.DAYS.between(now.toLocalDate(), at.atZone(now.zone).toLocalDate())) {
    0L -> "today"
    1L -> "tomorrow"
    else -> "in $days days"
}

@Composable
fun MoonWidget(tile: Tile) {
    val palette = LocalPalette.current
    val now = rememberNowAt(600_000)
    val moon = moonAt(now.toInstant())
    Card(detail = MoonSheet(tile.id)) {
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val wide = maxWidth > maxHeight * 1.7f
            val words: @Composable () -> Unit = {
                Line(moon.name, style = Type.strong)
                Line("${(moon.lit * 100).toInt()}% lit", style = Type.small, color = palette.muted)
                if (min(maxWidth.value, maxHeight.value) > 120 || wide) {
                    Line("Full ${daysUntil(moon.nextFull, now)}", style = Type.small, color = palette.muted)
                    Line("New ${daysUntil(moon.nextNew, now)}", style = Type.small, color = palette.muted)
                }
            }
            if (wide) Row(Modifier.fillMaxSize(), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
                MoonDisc(moon.phase, tile[MOON_VIEW] == "south", Modifier.weight(1f).fillMaxSize())
                Column(Modifier.weight(1f)) { words() }
            } else Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
                MoonDisc(moon.phase, tile[MOON_VIEW] == "south", Modifier.weight(1f).fillMaxWidth().padding(bottom = 6.dp))
                words()
            }
        }
    }
}
