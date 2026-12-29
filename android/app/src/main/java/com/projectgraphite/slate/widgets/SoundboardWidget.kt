package com.projectgraphite.slate.widgets

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.ClipOp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.KEY_NAMES
import com.projectgraphite.slate.board.SOUND_PRESS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.keysNamed
import com.projectgraphite.slate.board.keysPictured
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.CallSound
import com.projectgraphite.slate.link.Playable
import com.projectgraphite.slate.link.Players
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Choice
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.OwnSoundSheet
import com.projectgraphite.slate.ui.SoundsAudienceSheet
import com.projectgraphite.slate.ui.Text
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.TileSheet
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.expecting
import com.projectgraphite.slate.ui.ownsHold
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.put

private const val NARROWEST_PAD = 84f
private const val LOWEST_PAD = 76f
private const val SMALLEST_PAD = 56f
private const val PAD_GAP = 8f
private const val PEEK = 0.35f
private const val CONTROLS = 2

data class Pads(val columns: Int, val height: Float)

fun padsFor(count: Int, width: Float, height: Float, named: Boolean = true, pictured: Boolean = true): Pads {
    val lowest = if (named && pictured) LOWEST_PAD else SMALLEST_PAD
    val most = ((width + PAD_GAP) / ((if (named) NARROWEST_PAD else SMALLEST_PAD) + PAD_GAP)).toInt().coerceAtLeast(1)
    val tall = { rows: Int -> (height - PAD_GAP * (rows - 1)) / rows }
    val rows = { columns: Int -> (count + columns - 1) / columns }
    val fitting = (1..minOf(most, count)).filter { tall(rows(it)) >= lowest }
    val columns = fitting.maxByOrNull { minOf((width - PAD_GAP * (it - 1)) / it, tall(rows(it)) * 1.4f) }
    if (columns != null) return Pads(columns, tall(rows(columns)))
    val whole = (height / (lowest + PAD_GAP)).toInt()
    return Pads(most, ((height - PAD_GAP * whole) / (whole + PEEK)).coerceAtLeast(lowest))
}

suspend fun Slate.quietly(action: String, build: JsonObjectBuilder.() -> Unit = {}): Boolean = try {
    link.act(action, build)
    true
} catch (error: ActionFailed) {
    notify(error.message.orEmpty(), false)
    false
}

@Composable
fun SoundboardWidget(tile: Tile) {
    val slate = LocalSlate.current
    val known by slate.link.topics.studio.players.value.collectAsStateWithLifecycle()
    val players = known
    if (players == null || players.sounds.isEmpty()) return Card(title = "Soundboard", detail = TileSheet(tile.id, tile.kind)) {
        if (players == null) Hint("Waiting for the PC") else FirstSounds(players)
    }
    var turned by rememberSaveable(tile.id) { mutableStateOf("") }
    val group = turned.takeIf(players.groups::contains).orEmpty()
    val grouped = players.groups.isNotEmpty()
    Card(title = "Soundboard".takeUnless { grouped }, detail = TileSheet(tile.id, tile.kind)) {
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(10.dp)) {
            if (grouped) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                LazyRow(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    items(listOf("") + players.groups) { one -> Choice(one.ifEmpty { "All" }, one == group) { turned = one } }
                }
                Glyph("more", tint = LocalPalette.current.faint, size = 16.dp)
            }
            PadGrid(players, players.sounds.filter { group.isEmpty() || it.group == group }, tile[SOUND_PRESS] == "again", tile[KEY_NAMES], Modifier.weight(1f))
            if (players.undo != null) Undo(players.undo)
        }
    }
}

@Composable
private fun Undo(name: String) {
    val slate = LocalSlate.current
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        Line("$name was deleted", Modifier.weight(1f), Type.small, LocalPalette.current.muted)
        TextButton("Undo", icon = "undo") { slate.act("sound.undo") }
    }
}

@Composable
private fun FirstSounds(players: Players) = BoxWithConstraints(Modifier.fillMaxSize(), Alignment.Center) {
    val slate = LocalSlate.current
    val roomy = maxHeight >= 160.dp
    Column(Modifier.widthIn(max = 320.dp).verticalScroll(rememberScrollState()), Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally) {
        Text("Tap a key to play a sound on the PC.", Modifier.padding(bottom = if (roomy) 6.dp else 0.dp), LocalPalette.current.muted, Type.small, textAlign = TextAlign.Center)
        TextButton("Add five sounds", Modifier.fillMaxWidth(), "plus", strong = true) { slate.act("sound.starters") }
        if (roomy) TextButton("Open the folder on the PC", Modifier.fillMaxWidth(), "folder") { slate.act("sound.folder") }
        if (players.undo != null) Undo(players.undo)
    }
}

@Composable
private fun PadGrid(players: Players, sounds: List<Playable>, again: Boolean, shown: String, modifier: Modifier) = BoxWithConstraints(modifier.fillMaxWidth()) {
    val pads = padsFor(sounds.size + CONTROLS, maxWidth.value, maxHeight.value, keysNamed(shown), keysPictured(shown))
    val height = with(LocalDensity.current) { pads.height.dp.toPx().toInt().toDp() }
    val width = (maxWidth - PAD_GAP.dp * (pads.columns - 1)) / pads.columns
    val pinned = pads.columns > CONTROLS
    LazyVerticalGrid(
        GridCells.Fixed(pads.columns),
        Modifier.fillMaxSize().then(
            if (pinned) Modifier.drawWithContent {
                clipRect(right = ((width + PAD_GAP.dp) * CONTROLS).toPx(), bottom = (height + PAD_GAP.dp).toPx(), clipOp = ClipOp.Difference) { this@drawWithContent.drawContent() }
            } else Modifier,
        ).clickable(remember { MutableInteractionSource() }, null) {},
        horizontalArrangement = Arrangement.spacedBy(PAD_GAP.dp),
        verticalArrangement = Arrangement.spacedBy(PAD_GAP.dp),
    ) {
        item(" stop") { if (pinned) Spacer(Modifier.height(height)) else StopPad(players, shown, height, Modifier.fillMaxWidth()) }
        item(" call") { if (pinned) Spacer(Modifier.height(height)) else CallPad(players.call, shown, height, Modifier.fillMaxWidth()) }
        items(sounds, key = { it.id }) { Pad(it, again, shown, height, height >= 110.dp && maxWidth / pads.columns >= 130.dp, Modifier.animateItem()) }
    }
    if (pinned) Row(horizontalArrangement = Arrangement.spacedBy(PAD_GAP.dp)) {
        StopPad(players, shown, height, Modifier.width(width))
        CallPad(players.call, shown, height, Modifier.width(width))
    }
}

@Composable
private fun StopPad(players: Players, shown: String, height: Dp, modifier: Modifier) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val (busy, expect) = expecting(players.sounds.any(Playable::playing))
    ControlPad("close", "Stop all", if (busy) palette.ink else palette.muted, shown, height, modifier) { expect(false) { slate.quietly("sound.stop") } }
}

@Composable
private fun CallPad(call: CallSound?, shown: String, height: Dp, modifier: Modifier) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val sheets = LocalSheets.current
    val (on, expect) = expecting(call?.on == true)
    val settings = { sheets.open(SoundsAudienceSheet()) }
    ControlPad(
        if (on) "mic" else "micOff",
        if (on) "Everyone" else "Only you",
        if (!on) palette.muted else if (call?.another == true) palette.warning else palette.positive,
        shown, height, modifier, settings,
    ) { if (call == null) settings() else expect(!on) { slate.quietly("sound.call") { put("on", !on) } } }
}

@Composable
private fun ControlPad(icon: String, name: String, ink: Color, shown: String, height: Dp, modifier: Modifier, onHold: (() -> Unit)? = null, onClick: () -> Unit) = Box(
    modifier.height(height).clip(ControlShape).background(LocalPalette.current.raised)
        .ownsHold().combinedClickable(role = Role.Button, onLongClick = onHold, onClick = rememberPress(onClick))
        .padding(horizontal = 8.dp, vertical = 6.dp),
) { PadFace(icon, name, ink, shown, height) }

@Composable
private fun PadFace(icon: String, name: String, ink: Color, shown: String, height: Dp, more: @Composable () -> Unit = {}) {
    val named = keysNamed(shown)
    if (!keysPictured(shown)) Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        NameOnly(name, ink, Modifier.weight(1f))
        more()
    } else Column(Modifier.fillMaxSize(), Arrangement.spacedBy(if (height < 100.dp) 4.dp else 8.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
        Glyph(icon, tint = ink, size = if (named) (height * 0.28f).coerceIn(22.dp, 44.dp) else (height * 0.4f).coerceIn(24.dp, 56.dp), description = name.takeUnless { named })
        if (named) Text(name, color = ink, style = Type.label, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
        more()
    }
}

@Composable
private fun Pad(sound: Playable, again: Boolean, shown: String, height: Dp, roomy: Boolean, modifier: Modifier) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val sheets = LocalSheets.current
    val (playing, expect) = expecting(sound.playing, sound.since)
    val press = rememberPress {
        expect(again || !playing) { slate.quietly(if (again) "sound.play" else "sound.toggle") { put("id", sound.id) } }
    }
    val hold = rememberPress { sheets.open(OwnSoundSheet(sound.id, sound.name)) }
    val back by animateColorAsState(if (playing) palette.accent else palette.raised, tween(if (playing) 60 else 180))
    val ink by animateColorAsState(if (playing) palette.onInk else if (sound.bad) palette.faint else palette.ink, tween(if (playing) 60 else 180))
    val now = if (playing) rememberTick(100) else null
    val gone by animateFloatAsState(now?.let(sound::gone) ?: 0f, tween(if (playing) 100 else 0, easing = LinearEasing))
    Box(
        modifier.fillMaxWidth().height(height).clip(ControlShape).background(back)
            .drawBehind { drawRect(ink.copy(alpha = 0.18f), size = Size(size.width * gone, size.height)) }
            .ownsHold().combinedClickable(role = Role.Button, onLongClickLabel = "Change sound", onLongClick = hold, onClick = press)
            .padding(horizontal = 8.dp, vertical = 6.dp),
    ) {
        PadFace(sound.icon.ifEmpty { "music" }, sound.name, ink, shown, height) {
            if (roomy && sound.bad) Line("Cannot be played", style = Type.small, color = ink)
        }
        if (roomy) now?.let(sound::left)?.let { Line(runningTime(it + 999), Modifier.align(Alignment.TopEnd).padding(top = 2.dp, end = 2.dp), Type.small, ink) }
    }
}
