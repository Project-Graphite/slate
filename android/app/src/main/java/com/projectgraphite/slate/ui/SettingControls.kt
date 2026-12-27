package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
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
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Dock
import com.projectgraphite.slate.board.Face
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Results
import com.projectgraphite.slate.board.Setting
import com.projectgraphite.slate.board.Side
import com.projectgraphite.slate.board.Way
import com.projectgraphite.slate.board.clockMinutes
import kotlin.math.roundToInt

private const val QUARTER = 15
private const val DAY = 24 * 60
private val worded = setOf(Way.STEPS, Way.ACCENT, Way.PLACE, Way.FONT)

fun Setting.isOn(value: String) = value == choices.first().first

fun Setting.turned(on: Boolean) = choices[if (on) 0 else 1].first

@Composable
fun Titled(title: String, words: String = "", modifier: Modifier = Modifier, undo: (() -> Unit)? = null, content: @Composable () -> Unit) = Column(modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
    val palette = LocalPalette.current
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Text(title, Modifier.weight(1f), style = Type.strong)
        if (words.isNotEmpty()) Text(words, color = palette.muted, style = Type.small)
        if (undo != null) GlyphButton("undo", "$title as everywhere", size = 32.dp, glyph = 16.dp, onClick = undo)
    }
    content()
}

@Composable
fun SettingView(setting: Setting, preferences: Preferences, undo: (() -> Unit)? = null, choose: (String) -> Unit) {
    val value = setting.read(preferences)
    val words = if (setting.way in worded || setting.choices.isNotEmpty() && value.isEmpty()) setting.said(preferences) else ""
    when (setting.way) {
        Way.SWITCH -> Switched(setting.title, setting.isOn(value)) { choose(setting.turned(it)) }
        Way.CHIP -> Choice(setting.title, setting.isOn(value)) { choose(setting.turned(!setting.isOn(value))) }
        Way.TIME -> Time(setting.title, value, setting.typed.orEmpty(), choose)
        else -> Titled(setting.title, words, undo = undo) {
            when (setting.way) {
                Way.STEPS -> Steps(setting.title, setting.choices, setting.choices.indexOfFirst { it.first == value }, choose = choose)
                Way.THEME -> Tiles(setting.choices, 88.dp) { (id, name), modifier -> Pictured(name, id == value, 54.dp, modifier, onClick = { choose(id) }) { Sketch(setting.write(preferences, id)) } }
                Way.STYLE -> Tiles(setting.choices, 60.dp) { (id, name), modifier -> Pictured(name, id == value, 46.dp, modifier, onClick = { choose(id) }) { Sketch(setting.write(preferences, id)) } }
                Way.ACCENT -> Accents(setting, value, preferences, choose)
                Way.WORDS -> OwnColour(value, setting.typed.orEmpty(), choose)
                Way.FONT -> Fonts(setting, value, choose)
                Way.SIDE -> Tiles(setting.choices, 70.dp) { (id, name), modifier -> Pictured(name, id == value, 50.dp, modifier, onClick = { choose(id) }) { DrawnSide(Side.valueOf(id)) } }
                Way.DOCK -> Tiles(setting.choices, 128.dp) { (id, name), modifier ->
                    Pictured(name, id == value, 50.dp, modifier, LocalPalette.current.background, { choose(id) }) { Miniature(preferences, Modifier.fillMaxSize(), 330.dp) { Box(Modifier.fillMaxSize(), Alignment.Center) { SampleDock(Dock.valueOf(id)) } } }
                }
                Way.TURN -> Tiles(setting.choices, 54.dp) { (id, name), modifier -> Pictured(name, id == value, 46.dp, modifier, onClick = { choose(id) }) { DrawnTurn(id) } }
                Way.HOLD -> Tiles(setting.choices, 96.dp) { (id, name), modifier -> Pictured(name, id == value, 56.dp, modifier, onClick = { choose(id) }) { DrawnHold(id) } }
                Way.DEVICES -> Devices(Results.valueOf(value)) { choose(it.name) }
                Way.PLACE -> Places(setting, value, preferences, choose)
                else -> if (setting.choices.size <= 4 && setting.choices.sumOf { tr(it.second).length } <= 40) Segments(setting.choices, value, choose)
                else Options(setting.choices, setting.choices.firstOrNull { it.first == value }, { it?.second.orEmpty() }) { it?.let { (id) -> choose(id) } }
            }
        }
    }
}

@Composable
private fun Switched(title: String, on: Boolean, turn: (Boolean) -> Unit) = Row(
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
fun Steps(name: String, choices: List<Pair<String, String>>, at: Int, modifier: Modifier = Modifier, choose: (String) -> Unit) {
    val palette = LocalPalette.current
    val haptics = LocalHapticFeedback.current
    val current by rememberUpdatedState(at)
    val last = choices.lastIndex
    val pick by rememberUpdatedState { index: Int ->
        if (index != current) {
            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
            choose(choices[index].first)
        }
    }
    val said = tr(name)
    val now = choices.getOrNull(at)?.second?.let { tr(it) }.orEmpty()
    Box(
        modifier.fillMaxWidth().height(40.dp)
            .semantics {
                contentDescription = said
                stateDescription = now
                progressBarRangeInfo = ProgressBarRangeInfo(at.coerceAtLeast(0).toFloat(), 0f..last.toFloat(), last - 1)
                setProgress { pick(it.roundToInt().coerceIn(0, last)); true }
            }
            .pointerInput(last) {
                detectTapGestures { pick(stop(it.x, size.width, 12.dp.toPx(), last)) }
            }
            .pointerInput(last) {
                detectHorizontalDragGestures { change, _ ->
                    change.consume()
                    pick(stop(change.position.x, size.width, 12.dp.toPx(), last))
                }
            }
            .drawBehind {
                val edge = 12.dp.toPx()
                val y = size.height / 2
                val place = { index: Int -> edge + (size.width - 2 * edge) * index / last }
                val track = 6.dp.toPx()
                drawRoundRect(palette.raised, Offset(edge, y - track / 2), Size(size.width - 2 * edge, track), CornerRadius(track / 2))
                if (at >= 0) drawRoundRect(palette.accent, Offset(edge, y - track / 2), Size(place(at) - edge, track), CornerRadius(track / 2))
                choices.indices.forEach { drawCircle(if (it <= at) palette.accent else palette.faint, 4.dp.toPx(), Offset(place(it), y)) }
                if (at >= 0) drawCircle(palette.accent, 11.dp.toPx(), Offset(place(at), y))
            },
    )
}

private fun stop(x: Float, width: Int, edge: Float, last: Int): Int = (((x - edge) / (width - 2 * edge)).coerceIn(0f, 1f) * last).roundToInt()

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Accents(setting: Setting, value: String, preferences: Preferences, choose: (String) -> Unit) = FlowRow(
    Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp),
) {
    setting.choices.forEach { (id, name) ->
        val on = id == value
        val said = tr(name)
        Box(
            Modifier.size(44.dp).clip(CircleShape).semantics { contentDescription = said }.selectable(on, role = Role.RadioButton, onClick = rememberPress { choose(id) })
                .border(2.dp, if (on) LocalPalette.current.ink else LocalPalette.current.surface, CircleShape).padding(6.dp)
                .clip(CircleShape).background(paletteFor(setting.write(preferences, id)).accent),
            Alignment.Center,
        ) { if (id == setting.choices.last().first) Glyph("edit", tint = LocalPalette.current.onInk, size = 16.dp) }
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
    val pick by rememberUpdatedState(choose)
    val said = tr("Your own colour")
    Box(
        Modifier.weight(1f).height(48.dp)
            .semantics { contentDescription = said }
            .pointerInput(Unit) { detectTapGestures { pick(coloured(it.x / size.width)) } }
            .pointerInput(Unit) {
                detectHorizontalDragGestures { change, _ ->
                    change.consume()
                    pick(coloured(change.position.x / size.width))
                }
            }
            .drawBehind {
                val thick = 20.dp.toPx()
                drawRoundRect(Brush.horizontalGradient(hues), Offset(0f, (size.height - thick) / 2), Size(size.width, thick), CornerRadius(thick / 2))
                hueOf(value)?.let { at ->
                    val x = (at * size.width).coerceIn(thick / 2, size.width - thick / 2)
                    drawCircle(ink, 15.dp.toPx(), Offset(x, size.height / 2))
                    drawCircle(ownColour(value) ?: ink, 12.dp.toPx(), Offset(x, size.height / 2))
                }
            },
    )
    TextBox(value, hint, Modifier.width(120.dp), draft = false, onChange = choose)
}

@Composable
private fun Fonts(setting: Setting, value: String, choose: (String) -> Unit) {
    val pictures = LocalSlate.current.pictures
    Tiles(setting.choices, 52.dp) { (id, name), modifier ->
        Pictured(name, id == value, 46.dp, modifier, named = false, onClick = { choose(id) }) {
            if (id == Face.OWN.name && id != value) Glyph("plus", tint = LocalPalette.current.muted, size = 18.dp)
            else Text("Aa", color = LocalPalette.current.ink, style = Type.title.copy(fontFamily = pictures.family(Face.valueOf(id))))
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
    if (now == Results.PROBLEMS) Text("Only problems show.", color = LocalPalette.current.muted, style = Type.small)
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
private fun Places(setting: Setting, value: String, preferences: Preferences, choose: (String) -> Unit) {
    val palette = LocalPalette.current
    Box(Modifier.fillMaxWidth().aspectRatio(1.6f).clip(RoundedCornerShape(10.dp))) {
        Miniature(preferences, Modifier.fillMaxSize().graphicsLayer { alpha = 0.45f }) { SamplePage(preferences) }
        Column(Modifier.fillMaxSize().padding(8.dp)) {
            setting.choices.chunked(3).forEachIndexed { index, row ->
                if (index > 0) Spacer(Modifier.weight(0.9f))
                Row(Modifier.fillMaxWidth().weight(1f), Arrangement.spacedBy(8.dp)) {
                    row.forEach { (id, name) ->
                        val on = id == value
                        val said = tr(name)
                        val ink = if (on) palette.onInk else palette.muted
                        Row(
                            Modifier.weight(1f).fillMaxHeight().semantics { contentDescription = said }.clip(RoundedCornerShape(8.dp))
                                .background(if (on) palette.accent else palette.surface.copy(alpha = 0.94f)).border(1.dp, if (on) palette.accent else palette.faint, RoundedCornerShape(8.dp))
                                .selectable(on, role = Role.RadioButton, onClick = rememberPress { choose(id) }).padding(horizontal = 10.dp),
                            Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
                        ) {
                            Glyph("bell", tint = ink, size = 18.dp)
                            Column(Modifier.weight(1f), Arrangement.spacedBy(5.dp)) { listOf(1f, 0.6f).forEach { Box(Modifier.fillMaxWidth(it).height(3.dp).clip(CircleShape).background(ink)) } }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Time(title: String, value: String, usual: String, choose: (String) -> Unit) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
    val minutes = clockMinutes(value) ?: clockMinutes(usual) ?: 0
    val step = { by: Int -> ((minutes / QUARTER * QUARTER + by + DAY) % DAY).let { choose("${"${it / 60}".padStart(2, '0')}:${"${it % 60}".padStart(2, '0')}") } }
    Text(title, Modifier.weight(1f), style = Type.strong)
    GlyphButton("minus", "$title earlier") { step(-QUARTER) }
    Text(value, Modifier.width(64.dp), style = Type.headline.copy(textAlign = TextAlign.Center))
    GlyphButton("plus", "$title later") { step(QUARTER) }
}
