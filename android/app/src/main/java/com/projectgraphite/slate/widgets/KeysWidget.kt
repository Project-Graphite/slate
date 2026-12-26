package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.board.get
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.APP_ICON
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.KEY_COLUMNS
import com.projectgraphite.slate.board.KEY_NAMES
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.ui.AppIcon
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.cardSurface
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalGap
import com.projectgraphite.slate.ui.LocalGoTo
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.rememberTick
import java.util.Locale

fun columnsFor(count: Int, width: Float, height: Float): Int = (1..count).maxByOrNull { columns ->
    minOf(width / columns, height / ((count + columns - 1) / columns) * 1.25f)
} ?: 1

@Composable
fun KeysWidget(tile: Tile, colour: Boolean) {
    if (tile.keys.isEmpty()) return Card { Hint("Add keys in edit mode") }
    KeyGrid(tile.keys, tile.shows(KEY_NAMES), colour, tile[KEY_COLUMNS].toInt(), Modifier.fillMaxSize())
}

@Composable
fun KeyGrid(keys: List<DeckKey>, named: Boolean, colour: Boolean, chosen: Int, modifier: Modifier) {
    val gap = LocalGap.current
    BoxWithConstraints(modifier) {
        val columns = (chosen.takeIf { it > 0 } ?: columnsFor(keys.size, maxWidth.value, maxHeight.value)).coerceAtMost(((maxWidth + gap) / (48.dp + gap)).toInt().coerceAtLeast(1))
        val rows = keys.chunked(columns)
        val cell = ((maxHeight - gap * (rows.size - 1)) / rows.size).coerceAtLeast(48.dp)
        val icon = minOf(maxWidth / columns, cell) * 0.3f
        Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(gap)) {
            rows.forEach { row ->
                Row(Modifier.height(cell).fillMaxWidth(), Arrangement.spacedBy(gap)) {
                    row.forEach { KeyButton(it, named && cell >= 72.dp, colour, icon.coerceIn(20.dp, 44.dp), Modifier.weight(1f)) }
                    repeat(columns - row.size) { Box(Modifier.weight(1f)) }
                }
            }
        }
    }
}

@Composable
fun KeyButton(key: DeckKey, named: Boolean, colour: Boolean, icon: Dp, modifier: Modifier) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val goTo = LocalGoTo.current
    val confirmed = slate.store.board.collectAsStateWithLifecycle().value.preferences.confirmRisky
    val sheets = LocalSheets.current
    val ready = remember(key.action) { readyFor(key.action) }
    val face = ready?.face?.invoke(slate) ?: slate.liveFace(key) ?: Face()
    val own = ready != null && key.label != ready.label
    val careful = ready?.careful == true && confirmed
    val run = rememberPress { ready?.sheet?.takeIf { face.tap == null }?.let(sheets::open) ?: slate.run(face.tap ?: key.action, goTo) }
    val hold = rememberPress { slate.run((if (careful) null else key.held ?: ready?.held) ?: face.tap ?: key.action, goTo) }
    val label = if (own) key.label else face.label ?: key.label
    var down by remember { mutableStateOf(false) }
    val lit = face.on || down
    val back by animateColorAsState(if (lit) palette.accent else palette.surface, tween(180))
    val ink by animateColorAsState(if (lit) palette.onInk else palette.ink, tween(180))
    Box(
        modifier.fillMaxHeight().cardSurface(back)
            .then(if (named && label.isNotEmpty()) Modifier else Modifier.semantics(mergeDescendants = true) { contentDescription = label.ifEmpty { ready?.label.orEmpty() } })
            .then(
                if (key.action is KeyAction.Hold) Modifier.held(slate, key.action.keys) { down = it }
                else if (key.action == TALK) Modifier.holdToTalk()
                else if (key.action == MIC_TALK) Modifier.holdToTalk(talking(true), talking(false))
                else Modifier.combinedClickable(
                    role = Role.Button,
                    onLongClick = hold.takeIf { careful || key.held != null || ready?.held != null },
                    onClick = if (careful) ({ slate.notify("Hold “$label” to run it") }) else run,
                ),
            ),
    ) {
        Column(Modifier.fillMaxSize().padding(4.dp), Arrangement.spacedBy(if (named) 6.dp else 2.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
            KeyIcon(if (own || face.icon == null) key else key.copy(icon = face.icon), icon, colour, ink)
            if (named && label.isNotEmpty()) Line(label, style = Type.label, color = ink)
            (face.since?.let { elapsed(slate.link.pcNow() - it) } ?: face.note)?.let { Line(it, style = Type.small, color = if (lit) ink else palette.muted) }
        }
        if (key.held != null || ready?.held != null) Glyph("more", Modifier.align(Alignment.TopEnd).padding(8.dp), if (lit) ink else palette.faint, 14.dp)
    }
}

@Composable
private fun elapsed(millis: Long): String {
    rememberTick(1_000)
    return runningTime(millis)
}

fun runningTime(millis: Long): String {
    val seconds = millis.coerceAtLeast(0) / 1_000
    return if (seconds < 3_600) "%d:%02d".format(Locale.ROOT, seconds / 60, seconds % 60) else "%d:%02d:%02d".format(Locale.ROOT, seconds / 3_600, seconds / 60 % 60, seconds % 60)
}

@Composable
fun KeyIcon(key: DeckKey, size: Dp, colour: Boolean, ink: Color) {
    val action = key.action
    if (key.icon == APP_ICON && action is KeyAction.App) AppIcon("app", action.id, Modifier.size(size), colour) { Glyph("sparkle", tint = ink, size = size) }
    else Glyph(key.icon, tint = ink, size = size)
}
