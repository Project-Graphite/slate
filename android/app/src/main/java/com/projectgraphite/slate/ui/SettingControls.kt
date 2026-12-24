package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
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
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Setting
import com.projectgraphite.slate.board.Way
import com.projectgraphite.slate.board.clockMinutes
import kotlin.math.roundToInt

private const val QUARTER = 15
private const val DAY = 24 * 60
private const val MANY = 9

@Composable
fun SettingCard(shown: List<Setting>, preferences: Preferences, change: (Setting, String) -> Unit) {
    val palette = LocalPalette.current
    val shape = RoundedCornerShape(14.dp)
    Column(Modifier.fillMaxWidth().clip(shape).border(1.dp, palette.outline, shape)) {
        shown.distinctBy { it.together ?: it.key }.forEachIndexed { index, setting ->
            if (index > 0) Box(Modifier.fillMaxWidth().height(1.dp).background(palette.outline))
            if (setting.together != null) Several(setting.together, shown.filter { it.together == setting.together }, preferences, change)
            else One(setting, preferences) { change(setting, it) }
        }
    }
}

@Composable
private fun One(setting: Setting, preferences: Preferences, choose: (String) -> Unit) {
    val value = setting.read(preferences)
    if (setting.way == Way.SWITCH) return Switched(setting.title, value.toBoolean()) { choose("$it") }
    val chosen = setting.choices.firstOrNull { it.first == value }
    if (setting.way == Way.PICK && setting.choices.size > MANY) return Listed(setting, chosen?.second.orEmpty())
    Column(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 10.dp), Arrangement.spacedBy(8.dp)) {
        if (setting.way == Way.TIME) return@Column Time(setting.title, value, setting.typed.orEmpty(), choose)
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Text(setting.title, Modifier.weight(1f), style = Type.strong)
            if (setting.way in listOf(Way.STEPS, Way.THEME, Way.ACCENT)) Text(chosen?.second.orEmpty(), color = LocalPalette.current.muted, style = Type.small)
        }
        when (setting.way) {
            Way.STEPS -> Steps(setting.title, setting.choices, setting.choices.indexOf(chosen), choose)
            Way.THEME -> Themes(setting, value, preferences, choose)
            Way.ACCENT -> Accents(setting, value, preferences, choose)
            Way.WORDS -> TextBox(value, setting.typed.orEmpty(), draft = false, onChange = choose)
            else -> if (setting.choices.size <= 4 && setting.choices.sumOf { tr(it.second).length } <= 40) Segments(setting.choices, value, choose)
            else Options(setting.choices, chosen, { it?.second.orEmpty() }) { it?.let { (id) -> choose(id) } }
        }
    }
}

private class ChoicesSheet(private val setting: Setting) : Sheet(setting.title) {
    @Composable
    override fun ColumnScope.Content() {
        val store = LocalSlate.current.store
        val board by store.board.collectAsStateWithLifecycle()
        Options(setting.choices, setting.choices.firstOrNull { it.first == setting.read(board.preferences) }, { it?.second.orEmpty() }) { chosen ->
            if (chosen != null) store.change { it.copy(preferences = setting.write(it.preferences, chosen.first)) }
        }
    }
}

@Composable
private fun Listed(setting: Setting, chosen: String) {
    val sheets = LocalSheets.current
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(role = Role.Button, onClick = rememberPress { sheets.open(ChoicesSheet(setting)) }).padding(horizontal = 14.dp, vertical = 10.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        Text(setting.title, Modifier.weight(1f), style = Type.strong)
        Text(chosen, color = LocalPalette.current.muted)
    }
}

@Composable
private fun Switched(title: String, on: Boolean, turn: (Boolean) -> Unit) = Row(
    Modifier.fillMaxWidth().heightIn(min = 52.dp).toggleable(on, role = Role.Switch, onValueChange = turn).padding(horizontal = 14.dp, vertical = 10.dp),
    Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
) {
    Text(title, Modifier.weight(1f), style = Type.strong)
    Knob(on)
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Several(title: String, shown: List<Setting>, preferences: Preferences, change: (Setting, String) -> Unit) =
    Column(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 10.dp), Arrangement.spacedBy(8.dp)) {
        Text(title, style = Type.strong)
        FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) {
            shown.forEach { setting ->
                val on = setting.read(preferences).toBoolean()
                Choice(setting.title, on) { change(setting, "${!on}") }
            }
        }
    }

@Composable
private fun Segments(choices: List<Pair<String, String>>, value: String, choose: (String) -> Unit) {
    val palette = LocalPalette.current
    Row(Modifier.fillMaxWidth().clip(ControlShape).background(palette.raised).padding(3.dp), Arrangement.spacedBy(3.dp), Alignment.CenterVertically) {
        choices.forEach { (id, name) ->
            val on = id == value
            Box(
                Modifier.weight(maxOf(tr(name).length, 5).toFloat()).heightIn(min = 42.dp).clip(ControlShape)
                    .background(if (on) palette.accent else palette.raised)
                    .selectable(on, role = Role.RadioButton, onClick = rememberPress { choose(id) })
                    .padding(horizontal = 6.dp, vertical = 4.dp),
                Alignment.Center,
            ) { Text(name, color = if (on) palette.onInk else palette.ink, style = Type.label.copy(textAlign = TextAlign.Center), maxLines = 2) }
        }
    }
}

@Composable
private fun Steps(name: String, choices: List<Pair<String, String>>, at: Int, choose: (String) -> Unit) {
    val palette = LocalPalette.current
    val haptics = LocalHapticFeedback.current
    val current by rememberUpdatedState(at)
    val last = choices.lastIndex
    val mirrored = LocalLayoutDirection.current == LayoutDirection.Rtl
    val pick by rememberUpdatedState { index: Int ->
        if (index != current) {
            haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
            choose(choices[index].first)
        }
    }
    val said = tr(name)
    val now = choices.getOrNull(at)?.second?.let { tr(it) }.orEmpty()
    Box(
        Modifier.fillMaxWidth().height(40.dp)
            .semantics {
                contentDescription = said
                stateDescription = now
                progressBarRangeInfo = ProgressBarRangeInfo(at.coerceAtLeast(0).toFloat(), 0f..last.toFloat(), last - 1)
                setProgress { pick(it.roundToInt().coerceIn(0, last)); true }
            }
            .pointerInput(last, mirrored) {
                detectTapGestures { pick(stop(it.x, size.width, 12.dp.toPx(), last, mirrored)) }
            }
            .pointerInput(last, mirrored) {
                detectHorizontalDragGestures { change, _ ->
                    change.consume()
                    pick(stop(change.position.x, size.width, 12.dp.toPx(), last, mirrored))
                }
            }
            .drawBehind {
                val edge = 12.dp.toPx()
                val y = size.height / 2
                val place = { index: Int -> (edge + (size.width - 2 * edge) * index / last).let { if (mirrored) size.width - it else it } }
                val track = 6.dp.toPx()
                drawRoundRect(palette.raised, Offset(edge, y - track / 2), Size(size.width - 2 * edge, track), CornerRadius(track / 2))
                if (at >= 0) minOf(place(0), place(at)).let { left ->
                    drawRoundRect(palette.accent, Offset(left, y - track / 2), Size(maxOf(place(0), place(at)) - left, track), CornerRadius(track / 2))
                }
                choices.indices.forEach { drawCircle(if (it <= at) palette.accent else palette.faint, 4.dp.toPx(), Offset(place(it), y)) }
                if (at >= 0) drawCircle(palette.accent, 11.dp.toPx(), Offset(place(at), y))
            },
    )
}

private fun stop(x: Float, width: Int, edge: Float, last: Int, mirrored: Boolean): Int {
    val along = ((x - edge) / (width - 2 * edge)).coerceIn(0f, 1f)
    return ((if (mirrored) 1f - along else along) * last).roundToInt()
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Themes(setting: Setting, value: String, preferences: Preferences, choose: (String) -> Unit) = FlowRow(
    Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Arrangement.spacedBy(10.dp),
) {
    setting.choices.forEach { (id, name) ->
        val look = paletteFor(setting.write(preferences, id))
        val on = id == value
        Column(
            Modifier.width(80.dp).clip(ControlShape).selectable(on, role = Role.RadioButton, onClick = rememberPress { choose(id) }),
            Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally,
        ) {
            Column(
                Modifier.fillMaxWidth().height(54.dp).clip(ControlShape).background(look.background)
                    .border(if (on) 2.dp else 1.dp, if (on) LocalPalette.current.accent else LocalPalette.current.outline, ControlShape).padding(8.dp),
                Arrangement.spacedBy(5.dp),
            ) {
                Row(Modifier.fillMaxWidth().weight(1f).clip(RoundedCornerShape(5.dp)).background(look.surface).padding(horizontal = 6.dp), Arrangement.spacedBy(5.dp), Alignment.CenterVertically) {
                    Box(Modifier.size(9.dp).clip(CircleShape).background(look.accent))
                    Box(Modifier.weight(1f).height(4.dp).clip(CircleShape).background(look.ink))
                }
                Box(Modifier.width(34.dp).height(4.dp).clip(CircleShape).background(look.muted))
            }
            Text(name, color = if (on) LocalPalette.current.ink else LocalPalette.current.muted, style = Type.small.copy(textAlign = TextAlign.Center), maxLines = 2)
        }
    }
}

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

@Composable
private fun Time(title: String, value: String, usual: String, choose: (String) -> Unit) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
    val minutes = clockMinutes(value) ?: clockMinutes(usual) ?: 0
    val step = { by: Int -> ((minutes / QUARTER * QUARTER + by + DAY) % DAY).let { choose("${"${it / 60}".padStart(2, '0')}:${"${it % 60}".padStart(2, '0')}") } }
    Text(title, Modifier.weight(1f), style = Type.strong)
    GlyphButton("minus", "$title earlier") { step(-QUARTER) }
    Text(value, Modifier.width(64.dp), style = Type.headline.copy(textAlign = TextAlign.Center))
    GlyphButton("plus", "$title later") { step(QUARTER) }
}
