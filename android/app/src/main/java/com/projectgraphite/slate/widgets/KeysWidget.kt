package com.projectgraphite.slate.widgets

import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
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
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.APP_ICON
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.KEY_COLUMNS
import com.projectgraphite.slate.board.KEY_NAMES
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.keysNamed
import com.projectgraphite.slate.board.keysPictured
import com.projectgraphite.slate.ui.AppIcon
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.cardSurface
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalGap
import com.projectgraphite.slate.ui.LocalGoTo
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.rememberTick
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.sp
import com.projectgraphite.slate.ui.LiveGlyph
import com.projectgraphite.slate.ui.LocalCorners
import com.projectgraphite.slate.ui.Text
import com.projectgraphite.slate.ui.TileSheet
import com.projectgraphite.slate.ui.ownsHold
import java.util.Locale

private val FIGURE = Regex("""\d[\d.,:]*\S*( ([KMGT]?B/s|[KMGT]B|W|RPM))?""")

fun columnsFor(count: Int, width: Float, height: Float): Int = (1..count).maxByOrNull { columns ->
    minOf(width / columns, height / ((count + columns - 1) / columns) * 1.25f)
} ?: 1

enum class KeyWords { ONLY, FULL, SMALL, NUMBER, NONE }

data class KeyLook(val columns: Int, val height: Float, val gap: Float, val icon: Float, val words: KeyWords)

const val SMALLEST_KEY = 48f
private const val TIGHT = 6f
private const val TALLEST = 1.5f

fun keyLook(count: Int, width: Float, height: Float, gap: Float, chosen: Int, named: Boolean, pictured: Boolean = true): KeyLook {
    val filling = columnsFor(count, width, height)
    val columns = (if (chosen > 0) chosen else filling).coerceAtMost(((width + TIGHT) / (SMALLEST_KEY + TIGHT)).toInt().coerceAtLeast(1))
    val rows = (count + columns - 1) / columns
    val side = { between: Float -> (width - between * (columns - 1)) / columns to (height - between * (rows - 1)) / rows }
    val between = if (side(gap).toList().min() < 72f) minOf(gap, TIGHT) else gap
    val (wide, room) = side(between)
    val high = maxOf(if (columns > filling) minOf(room, wide * TALLEST) else room, SMALLEST_KEY)
    val alone = (minOf(wide, high) * 0.56f).coerceIn(26f, 76f)
    val words = when {
        !pictured -> KeyWords.ONLY
        !named || high < 60f || wide < 60f -> if (high - alone >= 32f) KeyWords.NUMBER else KeyWords.NONE
        high < 84f || wide < 84f -> KeyWords.SMALL
        else -> KeyWords.FULL
    }
    return KeyLook(
        columns,
        high,
        between,
        when (words) {
            KeyWords.FULL -> (minOf(wide, high) * 0.34f).coerceIn(22f, 48f)
            KeyWords.SMALL -> (minOf(wide, high) * 0.38f).coerceIn(20f, 28f)
            else -> alone
        },
        words,
    )
}

@Composable
fun KeysWidget(tile: Tile, colour: Boolean) {
    if (tile.keys.isEmpty()) return Card(detail = TileSheet(tile.id, tile.kind)) { Hint("Tap to add keys") }
    KeyGrid(tile.keys, tile[KEY_NAMES], colour, tile[KEY_COLUMNS].toInt(), Modifier.fillMaxSize())
}

@Composable
fun KeyGrid(keys: List<DeckKey>, shown: String, colour: Boolean, chosen: Int, modifier: Modifier) {
    val gap = LocalGap.current
    BoxWithConstraints(modifier) {
        val look = keyLook(keys.size, maxWidth.value, maxHeight.value, gap.value, chosen, keysNamed(shown), keysPictured(shown))
        CompositionLocalProvider(LocalCorners provides minOf(LocalCorners.current, look.height.dp * 0.28f)) {
            Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(look.gap.dp)) {
                keys.chunked(look.columns).forEach { row ->
                    Row(Modifier.height(look.height.dp).fillMaxWidth(), Arrangement.spacedBy(look.gap.dp)) {
                        row.forEach { KeyButton(it, look.words, colour, look.icon.dp, Modifier.weight(1f)) }
                        repeat(look.columns - row.size) { Box(Modifier.weight(1f)) }
                    }
                }
            }
        }
    }
}

@Composable
fun KeyButton(key: DeckKey, words: KeyWords, colour: Boolean, icon: Dp, modifier: Modifier) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val goTo = LocalGoTo.current
    val confirmed = slate.store.board.collectAsStateWithLifecycle().value.preferences.confirmRisky
    val ready = remember(key.action) { readyFor(key.action) }
    val face = ready?.face?.invoke(slate) ?: slate.liveFace(key) ?: Face()
    val own = ready != null && key.label != ready.label
    val careful = ready?.careful == true && confirmed
    val sheet = face.sheet ?: ready?.sheet?.takeIf { face.tap == null }
    val run = rememberPress { sheet?.let(slate.sheets::open) ?: slate.run(face.tap ?: key.action, goTo) }
    val hold = rememberPress { slate.run((if (careful) null else key.held ?: ready?.held) ?: face.tap ?: key.action, goTo) }
    val holds = careful || key.held != null || ready?.held != null
    val label = if (own) key.label else face.label ?: key.label
    val said = label.ifEmpty { ready?.label.orEmpty() }
    val state = face.since?.let { elapsed(slate.link.pcNow() - it) } ?: face.note
    val figure = state?.takeIf(FIGURE::matches)
    var down by remember { mutableStateOf(false) }
    val touch = remember { MutableInteractionSource() }
    val lit = (face.on || down) && !face.off
    val back by animateColorAsState(if (lit) palette.accent else palette.surface, tween(180))
    val ink by animateColorAsState(if (lit) palette.onInk else if (face.off) palette.faint else palette.ink, tween(180))
    Box(
        modifier.fillMaxHeight().cardSurface(back)
            .semantics(mergeDescendants = true) {
                contentDescription = said
                if (state != null) stateDescription = state
                if (face.off) disabled()
            }
            .then(
                if (key.action is KeyAction.Hold) Modifier.held(slate, key.action.keys) { down = it }
                else if (key.action == TALK) Modifier.holdToTalk { down = it }
                else if (key.action == MIC_TALK) Modifier.holdToTalk(talking(true), talking(false)) { down = it }
                else (if (holds && !face.off) Modifier.ownsHold() else Modifier).combinedClickable(
                    touch,
                    LocalIndication.current.takeUnless { face.off },
                    role = Role.Button,
                    onLongClick = hold.takeIf { holds && !face.off },
                    onClick = if (face.off) ({}) else if (careful) ({ slate.notify("Hold “$label” to run it") }) else run,
                ),
            ),
    ) {
        val shown = if (face.icon == null || ready != null && key.icon != ready.icon) key else key.copy(icon = face.icon)
        if (words == KeyWords.ONLY && said.isNotEmpty()) Column(Modifier.fillMaxSize().padding(horizontal = 6.dp, vertical = 4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            NameOnly(said, ink, Modifier.weight(1f))
            state?.let { Line(it, style = Type.small, color = if (lit) ink else if (face.off) palette.faint else palette.muted) }
        } else if (words == KeyWords.ONLY || words >= KeyWords.NUMBER) {
            KeyIcon(shown, icon, colour, ink, Modifier.align(Alignment.Center), face.moves)
            if (figure != null && words == KeyWords.NUMBER) Line(figure, Modifier.align(Alignment.BottomCenter).padding(bottom = 3.dp), TINY, if (lit) ink else palette.muted)
        } else Column(Modifier.fillMaxSize().padding(4.dp), Arrangement.spacedBy(if (words == KeyWords.FULL) 6.dp else 2.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
            KeyIcon(shown, icon, colour, ink, moves = face.moves)
            val style = if (words == KeyWords.FULL) Type.label else TINY
            val second = if (words == KeyWords.FULL) state else figure
            if (label.isNotEmpty() && second == null) Text(label, color = ink, style = style, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
            else if (label.isNotEmpty()) Line(label, style = style, color = ink)
            second?.let { Line(it, style = if (words == KeyWords.FULL) Type.small else TINY, color = if (lit) ink else if (face.off) palette.faint else palette.muted) }
        }
        if (words == KeyWords.FULL && (key.held != null || ready?.held != null)) Glyph("more", Modifier.align(Alignment.TopEnd).padding(8.dp), if (lit) ink else palette.faint, 14.dp)
    }
}

@Composable
fun NameOnly(name: String, ink: Color, modifier: Modifier = Modifier) = BoxWithConstraints(modifier.fillMaxWidth(), Alignment.Center) {
    val measurer = rememberTextMeasurer()
    val styles = listOfNotNull(Type.headline.takeIf { maxWidth >= 110.dp && maxHeight >= 72.dp }, Type.label, TINY)
    val style = remember(name, styles, constraints) {
        styles.firstOrNull { style ->
            name.split(" ").all { measurer.measure(it, style).size.width <= constraints.maxWidth } &&
                measurer.measure(name, style, constraints = Constraints(maxWidth = constraints.maxWidth)).size.height <= constraints.maxHeight
        } ?: styles.last()
    }
    val lines = with(LocalDensity.current) { (maxHeight / style.lineHeight.toDp()).toInt() }
    Text(name, color = ink, style = style, textAlign = TextAlign.Center, maxLines = lines.coerceAtLeast(1), overflow = TextOverflow.Ellipsis)
}

private val TINY @Composable get() = Type.label.copy(fontSize = 11.sp, lineHeight = 14.sp)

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
fun KeyIcon(key: DeckKey, size: Dp, colour: Boolean, ink: Color, modifier: Modifier = Modifier, moves: Boolean = false) {
    val action = key.action
    if (key.icon == APP_ICON && action is KeyAction.App) AppIcon("app", action.id, modifier.size(size), colour, key.label)
    else if (moves) LiveGlyph(key.icon, ink, size, modifier)
    else Glyph(key.icon, modifier, ink, size)
}
