package com.projectgraphite.slate.ui

import androidx.compose.animation.core.animateIntOffsetAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.round
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.DOCK
import com.projectgraphite.slate.board.Dock
import com.projectgraphite.slate.board.Face
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Results
import com.projectgraphite.slate.board.Setting
import com.projectgraphite.slate.board.Side
import com.projectgraphite.slate.board.Way
import com.projectgraphite.slate.board.clockMinutes
import com.projectgraphite.slate.board.clockText
import com.projectgraphite.slate.board.with
import com.projectgraphite.slate.link.Devices
import com.projectgraphite.slate.link.read
import com.projectgraphite.slate.tools.typed
import com.projectgraphite.slate.ui.Steps
import com.projectgraphite.slate.widgets.choices
import com.projectgraphite.slate.widgets.headline
import java.util.Locale
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.first

private const val QUARTER = 15
private const val DAY = 24 * 60
private const val HANDFUL = 8
private const val PATIENCE = 2_000L
private val worded = setOf(Way.ACCENT, Way.PLACE, Way.FONT)

fun Setting.isOn(value: String) = value == choices.first().first

fun Setting.turned(on: Boolean) = choices[if (on) 0 else 1].first

@Composable
fun Titled(title: String, words: String = "", modifier: Modifier = Modifier, undo: (() -> Unit)? = null, content: @Composable () -> Unit) = Column(modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
    val palette = LocalPalette.current
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Text(title, Modifier.weight(1f), style = Type.strong)
        if (words.isNotEmpty()) Text(words, color = palette.muted, style = Type.small)
        if (undo != null) GlyphButton("undo", "Use default for $title", size = 32.dp, glyph = 16.dp, onClick = undo)
    }
    content()
}

@Composable
fun SettingView(setting: Setting, preferences: Preferences, undo: (() -> Unit)? = null, large: Boolean = false, choose: (String) -> Unit) {
    val value = setting.read(preferences)
    val words = if (setting.way in worded || setting.choices.isNotEmpty() && value.isEmpty()) setting.said(preferences) else ""
    when (setting.way) {
        Way.SWITCH -> Switched(setting.title, setting.isOn(value)) { choose(setting.turned(it)) }
        Way.CHIP -> Choice(setting.title, setting.isOn(value)) { choose(setting.turned(!setting.isOn(value))) }
        Way.TIME -> Time(setting.title, value, setting.typed.orEmpty(), choose)
        Way.STEPS, Way.LEVEL -> Stepped(setting.title, setting.choices, value, undo, large || setting.way == Way.LEVEL, choose = choose)
        else -> Titled(setting.title, words, undo = undo) {
            when (setting.way) {
                Way.THEME -> Tiles(setting.choices, 88.dp) { (id, name), modifier -> Pictured(name, id == value, 54.dp, modifier, onClick = { choose(id) }) { Sketch(setting.write(preferences, id)) } }
                Way.STYLE -> Tiles(setting.choices, 60.dp) { (id, name), modifier -> Pictured(name, id == value, 46.dp, modifier, onClick = { choose(id) }) { Sketch(setting.write(preferences, id)) } }
                Way.ACCENT -> Swatches(setting.choices, value, setting.choices.last().first, { paletteFor(setting.write(preferences, it)).accent }, choose)
                Way.WORDS -> OwnColour(value, setting.typed.orEmpty(), choose)
                Way.FONT -> Fonts(setting.choices, value, choose)
                Way.SIDE -> Tiles(setting.choices, 70.dp) { (id, name), modifier -> Pictured(name, id == value, 50.dp, modifier, onClick = { choose(id) }) { DrawnSide(Side.valueOf(id)) } }
                Way.DOCK -> Tiles(setting.choices, 100.dp) { (id, name), modifier ->
                    Pictured(name, id == value, 50.dp, modifier, LocalPalette.current.background, { choose(id) }) { Miniature(preferences, Modifier.fillMaxSize(), 330.dp) { Box(Modifier.fillMaxSize(), Alignment.Center) { SampleDock(Dock.valueOf(id)) } } }
                }
                Way.TURN -> Tiles(setting.choices, 54.dp) { (id, name), modifier -> Pictured(name, id == value, 46.dp, modifier, onClick = { choose(id) }) { DrawnTurn(id) } }
                Way.HOLD -> Tiles(setting.choices, 96.dp) { (id, name), modifier -> Pictured(name, id == value, 56.dp, modifier, onClick = { choose(id) }) { DrawnHold(id) } }
                Way.DEVICES -> Devices(Results.valueOf(value)) { choose(it.name) }
                Way.PLACE -> Places(setting, value, preferences, choose)
                Way.SOUND -> Tiles(setting.choices, 104.dp) { (id, name), modifier -> Choice(name, id == value, modifier) { choose(id) } }
                else -> Picks(setting.choices, value, choose)
            }
        }
    }
}

@Composable
fun Picks(choices: List<Pair<String, String>>, value: String, choose: (String) -> Unit) =
    if (choices.size <= 4 && choices.sumOf { tr(it.second).length } <= 40) Segments(choices, value, choose)
    else Options(choices, choices.firstOrNull { it.first == value }, { it?.second.orEmpty() }) { it?.let { (id) -> choose(id) } }

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Chips(content: @Composable () -> Unit) = FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) { content() }

@Composable
fun Switched(title: String, on: Boolean, turn: (Boolean) -> Unit) = Row(
    Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(ControlShape).background(LocalPalette.current.raised).toggleable(on, role = Role.Switch, onValueChange = turn).padding(horizontal = 14.dp, vertical = 8.dp),
    Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
) {
    Text(title, Modifier.weight(1f), style = Type.strong)
    Knob(on, LocalPalette.current.surface)
}

@Composable
fun Segments(choices: List<Pair<String, String>>, value: String, choose: (String) -> Unit) {
    val palette = LocalPalette.current
    Row(Modifier.fillMaxWidth().clip(ControlShape).background(palette.raised).padding(3.dp), Arrangement.spacedBy(3.dp), Alignment.CenterVertically) {
        choices.forEach { (id, name) ->
            val on = id == value
            Box(
                Modifier.weight(tr(name).length + 6f).heightIn(min = 42.dp).clip(ControlShape)
                    .background(if (on) palette.accent else palette.raised)
                    .selectable(on, role = Role.RadioButton, onClick = rememberPress { choose(id) })
                    .padding(horizontal = 6.dp, vertical = 4.dp),
                Alignment.Center,
            ) { Text(name, color = if (on) palette.onInk else palette.ink, style = Type.label.copy(textAlign = TextAlign.Center), maxLines = 2) }
        }
    }
}

@Composable
fun Counted(title: String, words: String, fewer: String, more: String, less: (() -> Unit)?, further: (() -> Unit)?) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
    Text(title, Modifier.weight(1f), style = Type.strong)
    GlyphButton("minus", "$title $fewer", enabled = less != null) { less?.invoke() }
    Text(words, Modifier.widthIn(min = 72.dp), style = Type.headline.copy(textAlign = TextAlign.Center))
    GlyphButton("plus", "$title $more", enabled = further != null) { further?.invoke() }
}

@Composable
fun Stepped(title: String, choices: List<Pair<String, String>>, value: String, undo: (() -> Unit)? = null, large: Boolean = false, words: String? = null, choose: (String) -> Unit) {
    val at = choices.indexOfFirst { it.first == value }
    val said = words ?: choices.getOrNull(at)?.second.orEmpty()
    if (choices.size > HANDFUL) return Counted(title, said, "down", "up", { choose(choices[at - 1].first) }.takeIf { at > 0 }, { choose(choices[at + 1].first) }.takeIf { at < choices.lastIndex })
    var held by remember { mutableStateOf<Int?>(null) }
    var left by remember { mutableStateOf(false) }
    LaunchedEffect(left, at) {
        if (!left) return@LaunchedEffect
        if (at != held) delay(PATIENCE)
        held = null
        left = false
    }
    Titled(title, if (large) "" else held?.let { choices[it].second } ?: said, undo = undo) {
        Steps(title, choices, held ?: at, large, { index ->
            left = false
            held = index
        }) {
            held?.takeIf { it != at }?.let { choose(choices[it].first) }
            left = true
        }
    }
}

@Composable
private fun Steps(name: String, choices: List<Pair<String, String>>, at: Int, large: Boolean, hold: (Int) -> Unit, leave: () -> Unit) {
    val palette = LocalPalette.current
    val haptics = LocalHapticFeedback.current
    val current by rememberUpdatedState(at)
    val last = choices.lastIndex
    val pick by rememberUpdatedState { index: Int ->
        if (index != current) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
        hold(index)
    }
    val done by rememberUpdatedState(leave)
    val inset = if (large) 28.dp else 12.dp
    val said = tr(name)
    val now = choices.getOrNull(at)?.second?.let { tr(it) }.orEmpty()
    Column(
        Modifier.fillMaxWidth()
            .semantics(mergeDescendants = true) {
                contentDescription = said
                stateDescription = now
                progressBarRangeInfo = ProgressBarRangeInfo(at.coerceAtLeast(0).toFloat(), 0f..last.toFloat(), last - 1)
                setProgress {
                    pick(it.roundToInt().coerceIn(0, last))
                    done()
                    true
                }
            }
            .picks(last, { done() }) { pick(stop(it, size.width, inset.toPx(), last)) },
    ) {
        Box(
            Modifier.fillMaxWidth().height(if (large) 52.dp else 40.dp).drawBehind {
                val edge = inset.toPx()
                val y = size.height / 2
                val place = { index: Int -> edge + (size.width - 2 * edge) * index / last }
                val track = (if (large) 12 else 6).dp.toPx()
                val cap = if (large) edge - track else 0f
                drawRoundRect(palette.raised, Offset(edge - cap, y - track / 2), Size(size.width - 2 * (edge - cap), track), CornerRadius(track / 2))
                if (at >= 0) drawRoundRect(palette.accent, Offset(edge - cap, y - track / 2), Size(place(at) - edge + cap, track), CornerRadius(track / 2))
                choices.indices.forEach { drawCircle(if (it < at && large) palette.onInk else if (it <= at) palette.accent else palette.faint, (if (large) 2.5f else 4f).dp.toPx(), Offset(place(it), y)) }
                if (at >= 0) drawCircle(palette.accent, (if (large) 17 else 11).dp.toPx(), Offset(place(at), y))
            },
        )
        if (large) Layout(
            { choices.forEachIndexed { index, (_, word) -> Text(word, color = if (index == at) palette.ink else palette.muted, style = Type.small, maxLines = 1, softWrap = false) } },
            Modifier.clearAndSetSemantics {},
        ) { words, room ->
            val laid = words.map { it.measure(Constraints()) }
            val edge = inset.toPx()
            layout(room.maxWidth, laid.maxOf { it.height }) {
                laid.forEachIndexed { index, word -> word.placeRelative((edge + (room.maxWidth - 2 * edge) * index / last - word.width / 2f).roundToInt().coerceIn(0, (room.maxWidth - word.width).coerceAtLeast(0)), 0) }
            }
        }
    }
}

private fun stop(x: Float, width: Int, edge: Float, last: Int): Int = (((x - edge) / (width - 2 * edge)).coerceIn(0f, 1f) * last).roundToInt()
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Swatches(choices: List<Pair<String, String>>, value: String, own: String?, colour: @Composable (String) -> Color, choose: (String) -> Unit) = FlowRow(
    Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp),
) {
    choices.forEach { (id, name) ->
        val on = id == value
        val said = tr(name)
        Box(
            Modifier.size(44.dp).clip(CircleShape).semantics { contentDescription = said }.selectable(on, role = Role.RadioButton, onClick = rememberPress { choose(id) })
                .border(2.dp, if (on) LocalPalette.current.ink else LocalPalette.current.surface, CircleShape).padding(6.dp)
                .clip(CircleShape).background(colour(id)),
            Alignment.Center,
        ) { if (id == own) Glyph("edit", tint = LocalPalette.current.onInk, size = 16.dp) }
    }
}

private val hues = (0..12).map { Color.hsv(it * 30f % 360, 0.55f, 0.92f) }

private fun coloured(share: Float) = "#%06x".format(java.util.Locale.ROOT, android.graphics.Color.HSVToColor(floatArrayOf(share.coerceIn(0f, 1f) * 359f, 0.55f, 0.92f)) and 0xFFFFFF)

private fun hueOf(text: String): Float? = ownColour(text)?.let { own ->
    FloatArray(3).also { android.graphics.Color.RGBToHSV((own.red * 255).roundToInt(), (own.green * 255).roundToInt(), (own.blue * 255).roundToInt(), it) }[0] / 359f
}

@Composable
private fun OwnColour(value: String, hint: String, choose: (String) -> Unit) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
    val ink = LocalPalette.current.ink
    var held by remember(value) { mutableStateOf<String?>(null) }
    val now = held ?: value
    val leave by rememberUpdatedState { held?.let(choose) }
    val said = tr("Your own colour")
    Box(
        Modifier.weight(1f).height(48.dp)
            .semantics { contentDescription = said }
            .picks(Unit, { leave() }) { held = coloured(it / size.width) }
            .drawBehind {
                val thick = 20.dp.toPx()
                drawRoundRect(Brush.horizontalGradient(hues), Offset(0f, (size.height - thick) / 2), Size(size.width, thick), CornerRadius(thick / 2))
                hueOf(now)?.let { at ->
                    val x = (at * size.width).coerceIn(thick / 2, size.width - thick / 2)
                    drawCircle(ink, 15.dp.toPx(), Offset(x, size.height / 2))
                    drawCircle(ownColour(now) ?: ink, 12.dp.toPx(), Offset(x, size.height / 2))
                }
            },
    )
    TextBox(now, hint, Modifier.width(120.dp), draft = false, onChange = choose)
}

@Composable
fun Fonts(choices: List<Pair<String, String>>, value: String, choose: (String) -> Unit) {
    val pictures = LocalSlate.current.pictures
    Tiles(choices, 52.dp) { (id, name), modifier ->
        Pictured(name, id == value, 46.dp, modifier, named = false, onClick = { choose(id) }) {
            if (id == Face.OWN.name && id != value) Glyph("plus", tint = LocalPalette.current.muted, size = 18.dp)
            else Text("Aa", color = LocalPalette.current.ink, style = if (id.isEmpty()) Type.title else Type.title.copy(fontFamily = pictures.family(Face.valueOf(id))))
        }
    }
}

@Composable
private fun Devices(now: Results, choose: (Results) -> Unit) {
    val here = now == Results.BOTH || now == Results.TABLET
    val there = now == Results.BOTH || now == Results.PC
    val pick = { tablet: Boolean, pc: Boolean -> choose(if (tablet && pc) Results.BOTH else if (tablet) Results.TABLET else if (pc) Results.PC else Results.PROBLEMS) }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        Device("On this device", "tablet", here) { pick(!here, there) }
        Device("On the PC", "monitor", there) { pick(here, !there) }
    }
    if (now == Results.PROBLEMS) Text("Only problems appear.", color = LocalPalette.current.muted, style = Type.small)
}

@Composable
private fun RowScope.Device(name: String, icon: String, on: Boolean, turn: () -> Unit) {
    val palette = LocalPalette.current
    val press = rememberPress(turn)
    Row(
        Modifier.weight(1f).height(56.dp).clip(ControlShape).background(if (on) palette.accent else palette.raised).toggleable(on, role = Role.Checkbox) { press() }.padding(horizontal = 14.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        Glyph(icon, tint = if (on) palette.onInk else palette.muted)
        Text(name, Modifier.weight(1f), if (on) palette.onInk else palette.ink, Type.label, maxLines = 2)
        if (on) Glyph("check", tint = palette.onInk, size = 18.dp)
    }
}

@Composable
private fun Places(setting: Setting, value: String, preferences: Preferences, choose: (String) -> Unit) = BoxWithConstraints(Modifier.fillMaxWidth().aspectRatio(1.6f).clip(PictureShape)) {
    val palette = LocalPalette.current
    val shape = RoundedCornerShape(8.dp)
    val cell = DpSize((maxWidth - 32.dp) / 3, (maxHeight - 16.dp) / 3.8f)
    val (edge, step) = with(LocalDensity.current) { 8.dp.toPx() to Offset((cell.width + 8.dp).toPx(), (maxHeight - 16.dp - cell.height).toPx()) }
    val place = { index: Int -> Offset(edge + step.x * (index % 3), edge + step.y * (index / 3)) }
    val at = setting.choices.indexOfFirst { it.first == value }
    var travel by remember(value) { mutableStateOf<Offset?>(null) }
    val here = place(at) + (travel ?: Offset.Zero)
    val aimed = if (travel == null) at else slotAt(here.x + step.x / 2, (here.y + step.y / 2).coerceIn(0f, step.y * 2 - 1), 3, step, setting.choices.lastIndex)
    val drop by rememberUpdatedState {
        if (aimed != at) choose(setting.choices[aimed].first)
        travel = null
    }
    val spot by animateIntOffsetAsState(here.round(), if (travel == null) spring() else snap())
    Miniature(preferences, Modifier.fillMaxSize().graphicsLayer { alpha = 0.35f }) { SamplePage(preferences) }
    setting.choices.forEachIndexed { index, (id, name) ->
        val said = tr(name)
        Box(
            Modifier.offset { place(index).round() }.size(cell).semantics { contentDescription = said }.clip(shape)
                .border(if (index == aimed) 2.dp else 1.dp, if (index == aimed) palette.accent else palette.faint, shape)
                .selectable(index == at, role = Role.RadioButton, onClick = rememberPress { choose(id) }),
        )
    }
    Row(
        Modifier.offset { if (travel == null) spot else here.round() }.size(cell).clip(shape).background(palette.accent).clearAndSetSemantics {}
            .pointerInput(value, step) {
                detectDragGestures({ travel = Offset.Zero }, { drop() }, { travel = null }) { change, by ->
                    change.consume()
                    travel = (travel ?: Offset.Zero) + by
                }
            }.padding(horizontal = 10.dp),
        Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
    ) {
        Glyph("bell", tint = palette.onInk, size = 18.dp)
        Column(Modifier.weight(1f), Arrangement.spacedBy(5.dp)) { listOf(1f, 0.6f).forEach { Box(Modifier.fillMaxWidth(it).height(3.dp).clip(CircleShape).background(palette.onInk)) } }
    }
}

@Composable
private fun Time(title: String, value: String, usual: String, choose: (String) -> Unit) {
    val minutes = clockMinutes(value) ?: clockMinutes(usual) ?: 0
    val step = { by: Int -> choose(clockText((minutes / QUARTER * QUARTER + by + DAY) % DAY)) }
    Counted(title, value, "earlier", "later", { step(-QUARTER) }, { step(QUARTER) })
}
