package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.AodPicture
import com.projectgraphite.slate.board.Moment
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Side
import com.projectgraphite.slate.board.Theme
import com.projectgraphite.slate.board.clockMinutes
import com.projectgraphite.slate.board.clockText
import com.projectgraphite.slate.board.moments
import com.projectgraphite.slate.board.settings
import com.projectgraphite.slate.link.read
import com.projectgraphite.slate.tools.typed
import com.projectgraphite.slate.widgets.headline
import com.projectgraphite.slate.widgets.icon
import com.projectgraphite.slate.widgets.share
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.sign
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.first

private const val QUARTERS = 96
private const val QUARTER = 15
private const val NOON = 12 * 60
private const val DAY = 24 * 60
private const val TOWARDS = 0.12f
private const val EDGE_REACH = 0.22f

fun sideAt(x: Float, y: Float): Side {
    if (x < -TOWARDS || x > 1 + TOWARDS || y < -TOWARDS || y > 1 + TOWARDS) return Side.HIDDEN
    return listOf(Side.LEFT to x, Side.RIGHT to 1 - x, Side.TOP to y, Side.BOTTOM to 1 - y).minBy { it.second }.takeIf { it.second < EDGE_REACH }?.first ?: Side.FLOATING
}

private fun Side.holds(x: Float, y: Float) = when (this) {
    Side.HIDDEN -> x > 1 - EDGE_REACH && y > 1 - EDGE_REACH
    Side.FLOATING -> y > 1 - EDGE_REACH * 1.3f
    else -> sideAt(x.coerceIn(0f, 1f), y.coerceIn(0f, 1f)) == this
}

@Composable
fun DockArea(preferences: Preferences) {
    val change = rememberChoosing()
    val side = settings.first { it.key == "side" }
    var page by remember { mutableIntStateOf(0) }
    var aimed by remember { mutableStateOf<Side?>(null) }
    val turning = preferences.swipes to preferences.motion
    var before by remember { mutableStateOf(turning) }
    LaunchedEffect(turning) {
        if (before != turning) page++
        before = turning
    }
    val now by rememberUpdatedState(preferences)
    Laid(
        { modifier ->
            val shown = aimed?.let { preferences.copy(side = it, dockAway = 0) } ?: preferences
            Box(modifier.aspectRatio(1.6f)) {
                Miniature(shown, Modifier.fillMaxSize(), live = true) { SamplePage(shown, page) }
                Box(
                    Modifier.fillMaxSize().then(if (aimed == null) Modifier else Modifier.border(2.dp, LocalPalette.current.accent, PictureShape)).pointerInput(Unit) {
                        var carries = false
                        var travel = 0f
                        val share = { at: Offset -> at.x / size.width to at.y / size.height }
                        detectDragGestures(
                            { at ->
                                val (x, y) = share(at)
                                carries = now.side.holds(x, y)
                                travel = 0f
                                if (carries) aimed = now.side
                            },
                            {
                                aimed?.takeIf { it != now.side }?.let { change(side, it.name) }
                                aimed = null
                                if (!carries && now.swipes && abs(travel) > 32.dp.toPx()) page -= travel.sign.toInt()
                            },
                            { aimed = null },
                        ) { moved, by ->
                            moved.consume()
                            travel += by.x
                            if (carries) aimed = share(moved.position).let { (x, y) -> sideAt(x, y) }
                        }
                    },
                )
            }
        },
        { One("side") },
        leads = true,
    ) {
        One("dock")
        One("dockAway")
        One("turning")
        ByItself("moments", { SampleMoments() }) {
            if (preferences.moments) BringBack("Tap a button to bring it back.", Moment.entries.filter { it.name in preferences.quietMoments }, Moment::title, Moment::icon) { copy(quietMoments = quietMoments - it.name) }
        }
    }
}

@Composable
fun IdleArea(preferences: Preferences) {
    val store = LocalSlate.current.store
    val change = rememberChoosing()
    val dark = preferences.copy(theme = Theme.DARK, black = true)
    Laid(
        { modifier ->
            Miniature(if (preferences.aod) dark else preferences, modifier.aspectRatio(1.6f), if (preferences.aod) 1_100.dp else PAGE_WIDE, live = true) {
                SampleRest(preferences) { key -> settings.first { it.key == key }.takeIf { it.matters(preferences) }?.let { change(it, it.turned(!it.isOn(it.read(preferences)))) } }
            }
        },
        {
            One("aod")
            Chips("aodMusic", "aodWeather", "aodEvents", "aodBatteries")
            One("aodPicture")
            if (preferences.aod) when (preferences.aodPicture) {
                AodPicture.OWN -> WallpaperChooser(preferences.aodOwn, "Clock background") { chosen -> store.change { it.copy(preferences = it.preferences.copy(aodOwn = chosen)) } }
                AodPicture.FOLDER -> Text("Choose the photo frame folder under Mods in Slate on the PC.", color = LocalPalette.current.muted, style = Type.small)
                else -> Unit
            }
            One("aodClock")
            One("restBars")
            One("dimTo")
        },
    ) {
        One("awake")
        One("orientation")
        One("autoBrightness")
        IdleStrip(preferences)
        One("homeAfter", large = true)
        One("dimAfter", large = true)
        One("offAfter", large = true)
        One("screenOff")
        NightTimes(preferences)
    }
}

@Composable
private fun IdleStrip(preferences: Preferences) = Row(Modifier.fillMaxWidth().clip(ControlShape).background(LocalPalette.current.raised).padding(horizontal = 14.dp, vertical = 10.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
    val palette = LocalPalette.current
    listOf(Triple("homeAfter", "home", "Home"), Triple("dimAfter", "moon", "Idle"), Triple("offAfter", "screenOff", "Off")).forEachIndexed { index, (key, icon, name) ->
        val setting = settings.first { it.key == key }
        val ink = if (setting.read(preferences) == "0") palette.faint else palette.ink
        if (index > 0) Glyph("forward", tint = palette.faint, size = 14.dp)
        Row(Modifier.weight(1f), Arrangement.spacedBy(9.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
            Glyph(icon, tint = ink, size = 20.dp)
            Column {
                Text(name, color = ink, style = Type.label, maxLines = 1)
                Text(setting.said(preferences), color = palette.muted, style = Type.small, maxLines = 1)
            }
        }
    }
}

fun nightStep(minutes: Int) = Math.floorMod(minutes - NOON, DAY) / QUARTER

fun nightMinutes(step: Int) = (step * QUARTER + NOON) % DAY

fun keptApart(step: Int, was: Int, other: Int) = step.coerceIn(0, QUARTERS - 1).let { if (was < other) minOf(it, other - 1) else if (was > other) maxOf(it, other + 1) else it }

@Composable
private fun NightTimes(preferences: Preferences) = Titled("Night clock") {
    val change = rememberChoosing()
    val times = listOf("nightFrom", "nightTo").map { key -> settings.first { it.key == key } }
    val steps = times.map { nightStep(clockMinutes(it.read(preferences)) ?: clockMinutes(it.typed.orEmpty())!!) }
    var fine by remember { mutableStateOf<Int?>(null) }
    var held by remember(steps) { mutableStateOf<Pair<Int, Int>?>(null) }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Box(Modifier.size(132.dp, 82.dp).clip(ControlShape)) { SampleNight() }
        Column(Modifier.weight(1f), Arrangement.spacedBy(8.dp)) { Chips("nightAt", "nightDark", "nightAway") }
    }
    if (!preferences.nightAt) return@Titled
    val shown = steps.mapIndexed { index, step -> held?.takeIf { it.first == index }?.second ?: step }
    Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
        times.forEachIndexed { index, setting ->
            Column(
                Modifier.clip(ControlShape).background(if (fine == index) LocalPalette.current.raised else LocalPalette.current.surface).clickable(role = Role.Button, onClick = rememberPress { fine = if (fine == index) null else index }).padding(horizontal = 14.dp, vertical = 6.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Text(setting.title, color = LocalPalette.current.muted, style = Type.small)
                Text(if (held?.first == index) clockText(nightMinutes(shown[index])) else setting.read(preferences), style = Type.headline)
            }
        }
    }
    NightBar(shown, { index, step -> held = index to keptApart(step, steps[index], steps[1 - index]) }) {
        held?.takeIf { (index, step) -> step != steps[index] }?.let { (index, step) -> change(times[index], clockText(nightMinutes(step))) }
        held = null
    }
    fine?.let { index -> SettingView(times[index], preferences) { change(times[index], it) } }
}

@Composable
private fun NightBar(steps: List<Int>, hold: (Int, Int) -> Unit, leave: () -> Unit) {
    val palette = LocalPalette.current
    val now by rememberUpdatedState(steps)
    val holds by rememberUpdatedState(hold)
    val done by rememberUpdatedState(leave)
    Column(Modifier.fillMaxWidth().clearAndSetSemantics {}, Arrangement.spacedBy(2.dp)) {
        Box(
            Modifier.fillMaxWidth().height(52.dp).pointerInput(Unit) {
                val edge = 17.dp.toPx()
                val step = { x: Float -> ((x - edge) / (size.width - 2 * edge) * QUARTERS).roundToInt() }
                awaitEachGesture {
                    val first = awaitFirstDown(requireUnconsumed = false)
                    val at = step(first.position.x)
                    val index = if (abs(now[0] - at) <= abs(now[1] - at)) 0 else 1
                    val taken = claim(first, upright = false, onHandle = false, scrolls = false) ?: return@awaitEachGesture
                    holds(index, step(taken.position.x))
                    drag(taken.id) {
                        it.consume()
                        holds(index, step(it.position.x))
                    }
                    done()
                }
            }.drawBehind {
                val edge = 17.dp.toPx()
                val thick = 12.dp.toPx()
                val place = { step: Int -> edge + (size.width - 2 * edge) * step / QUARTERS }
                val bar = { from: Float, to: Float, colour: Color -> drawRoundRect(colour, Offset(from, center.y - thick / 2), Size(to - from, thick), CornerRadius(thick / 2)) }
                bar(0f, size.width, palette.raised)
                (1..3).forEach { drawCircle(palette.faint, 2.5.dp.toPx(), Offset(place(it * QUARTERS / 4), center.y)) }
                if (steps[0] <= steps[1]) bar(place(steps[0]), place(steps[1]), palette.accent)
                else {
                    bar(place(steps[0]), size.width, palette.accent)
                    bar(0f, place(steps[1]), palette.accent)
                }
                steps.forEach { drawCircle(palette.accent, edge, Offset(place(it), center.y)) }
            },
        )
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) { listOf("12:00", "18:00", "00:00", "06:00", "12:00").forEach { Text(it, color = palette.muted, style = Type.small) } }
    }
}
