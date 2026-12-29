package com.projectgraphite.slate.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.verticalScroll
import com.projectgraphite.slate.board.Edges
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Dock
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Section
import com.projectgraphite.slate.board.Sign
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.sin
import kotlinx.coroutines.flow.map

private const val BEAT = 1_400
private const val BEATS_AT_FIRST = 20
val BAR = 74.dp

@Composable
private fun rememberBeat(signs: Map<String, Sign>, moves: Boolean): () -> Float {
    val beat = remember { Animatable(0f) }
    LaunchedEffect(signs, moves) {
        beat.snapTo(0f)
        if (signs.isEmpty() || !moves) return@LaunchedEffect
        var beats = 0
        while (true) {
            beat.animateTo(1f, tween(BEAT, easing = LinearEasing))
            beat.snapTo(0f)
            delay(if (beats++ < BEATS_AT_FIRST) 1_600 else 15_000)
        }
    }
    return beat::value
}

@Composable
fun DockBar(
    board: Board,
    current: Int,
    goTo: (String) -> Unit,
    upright: Boolean,
    small: Boolean = false,
    signs: Map<String, Sign> = emptyMap(),
    moves: Boolean = false,
    turning: Modifier = Modifier,
    measured: Modifier = Modifier,
    onMove: ((String, Int) -> Unit)? = null,
    onAdd: (() -> Unit)? = null,
    tools: @Composable () -> Unit,
) {
    val sheets = LocalSheets.current
    val guarded = rememberGuard()
    val window = LocalConfiguration.current
    val scroll = rememberScrollState()
    val along = rememberScrollState()
    val here = remember { BringIntoViewRequester() }
    val beat = rememberBeat(signs, moves)
    val turns = if (scroll.maxValue == 0) turning else Modifier
    LaunchedEffect(current) { snapshotFlow { scroll.viewportSize to scroll.maxValue }.collectLatest { here.bringIntoView() } }
    val order = rememberOrder(board.pages.map(Page::id), if (small) 2.dp else 4.dp)
    val settle = { id: String -> guarded { sheets.open(SettingsSheet(Section.PAGES, id)) } }
    val pages = @Composable {
        board.pages.forEachIndexed { index, page -> key(page.id) {
            val dock = board.preferences.dock
            Bubble(
                page.name,
                board.glyph(page).takeIf { upright || small || dock != Dock.NAMES },
                (if (index == current) Modifier.bringIntoViewRequester(here) else Modifier).then(if (onMove == null) Modifier else Modifier.ordered(order, index, upright)),
                named = !upright && !small && (dock == Dock.NAMES || dock == Dock.BUBBLES && index == current && window.screenWidthDp >= 400),
                active = index == current,
                small = small,
                sign = signs[page.id].takeIf { index != current },
                beat = beat,
                onHold = { if (!board.preferences.locked) settle(page.id) }.takeIf { onMove == null },
                dragged = if (onMove == null) Modifier else Modifier.carries(order, index, upright, true) { to -> if (to == index) settle(page.id) else onMove(page.id, to) },
            ) { goTo(page.id) }
        } }
        if (onAdd != null) Bubble("Add page", "plus", tint = LocalPalette.current.muted, onClick = onAdd)
    }
    if (small) Capsule(Modifier.padding(bottom = 6.dp).then(measured).widthIn(max = window.screenWidthDp.dp - 32.dp).alpha(0.9f).then(turns)) {
        Row(Modifier.horizontalScroll(scroll, scroll.maxValue > 0), Arrangement.spacedBy(2.dp)) {
            pages()
            tools()
        }
    }
    else Box(if (upright) turns.fillMaxHeight().width(BAR).padding(vertical = 8.dp) else turns.fillMaxWidth().height(BAR).padding(horizontal = 8.dp), Alignment.Center) {
        if (upright) Column(measured, Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally) {
            Capsule(Modifier.weight(1f, fill = false), true) {
                Column(Modifier.verticalScroll(scroll, scroll.maxValue > 0), Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally) { pages() }
            }
            Capsule(Modifier.heightIn(max = window.screenHeightDp.dp - 120.dp), true) {
                Column(Modifier.verticalScroll(along, along.maxValue > 0), Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally) { tools() }
            }
        } else Row(measured, Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            Capsule(Modifier.weight(1f, fill = false)) {
                Row(Modifier.horizontalScroll(scroll, scroll.maxValue > 0), Arrangement.spacedBy(4.dp)) { pages() }
            }
            Capsule(Modifier.widthIn(max = window.screenWidthDp.dp - 120.dp)) {
                Row(Modifier.horizontalScroll(along, along.maxValue > 0), Arrangement.spacedBy(4.dp)) { tools() }
            }
        }
    }
}

@Composable
fun Capsule(modifier: Modifier = Modifier, upright: Boolean = false, content: @Composable () -> Unit) {
    val palette = LocalPalette.current
    val look = modifier.then(if (LocalStyle.current.edges == Edges.BORDER) Modifier.clip(CircleShape) else Modifier.shadow(12.dp, CircleShape, ambientColor = Color.Black, spotColor = Color.Black))
        .background(palette.raised).border(1.dp, palette.outline, CircleShape).padding(5.dp)
    if (upright) Column(look, Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally) { content() }
    else Row(look, Arrangement.spacedBy(4.dp), Alignment.CenterVertically) { content() }
}

private fun Modifier.signed(sign: Sign?, beat: () -> Float, palette: Palette) = if (sign == null) this else drawBehind {
    val now = beat()
    when (sign) {
        Sign.ON, Sign.MOUSE -> drawRect(palette.positive.copy(alpha = 0.2f + 0.25f * sin(PI.toFloat() * now)))
        Sign.WORKS -> repeat(3) { dot ->
            val swell = sin(PI.toFloat() * (now * 1.6f - dot * 0.3f).coerceIn(0f, 1f))
            drawCircle(palette.accent.copy(alpha = 0.45f + 0.55f * swell), (1.5f + swell).dp.toPx(), Offset(center.x + ((dot - 1) * 7).dp.toPx(), size.height - 5.dp.toPx()))
        }
        Sign.CALLS -> drawCircle(palette.warning, 4.dp.toPx(), center + Offset(size.height, -size.height) * 0.22f)
    }
}

@Composable
fun Bubble(
    name: String,
    icon: String?,
    modifier: Modifier = Modifier,
    named: Boolean = false,
    active: Boolean = false,
    tint: Color = LocalPalette.current.ink,
    small: Boolean = false,
    sign: Sign? = null,
    beat: () -> Float = { 0f },
    onHold: (() -> Unit)? = null,
    dragged: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val palette = LocalPalette.current
    val touch = remember { MutableInteractionSource() }
    val pressed by touch.collectIsPressedAsState()
    val size by animateFloatAsState(if (pressed) 0.9f else 1f, spring(Spring.DampingRatioMediumBouncy, Spring.StiffnessMedium))
    val back by animateColorAsState(if (active) palette.accent else palette.accent.copy(alpha = 0f), tween(200))
    val ink by animateColorAsState(if (active) palette.onInk else if (sign == Sign.ON || sign == Sign.MOUSE) palette.positive else tint, tween(200))
    val tall = if (small) 36.dp else 48.dp
    val spoken = listOfNotNull(name, sign?.caption?.let { tr(it) }).joinToString()
    Row(
        modifier.graphicsLayer {
            scaleX = size
            scaleY = size
            if (sign == Sign.CALLS || sign == Sign.MOUSE) translationY = beat().let { abs(sin(2 * PI.toFloat() * it)) * (it - 1) } * 7.dp.toPx()
        }.height(tall).defaultMinSize(minWidth = tall).clip(CircleShape).background(back).signed(sign, beat, palette)
            .combinedClickable(touch, null, role = Role.Tab, onLongClick = onHold, onClick = rememberPress(onClick))
            .then(dragged).semantics { contentDescription = spoken; selected = active }.padding(horizontal = if (small) 9.dp else 13.dp),
        Arrangement.Center,
        Alignment.CenterVertically,
    ) {
        val glyph = if (sign == Sign.MOUSE) "cursor" else icon
        if (glyph != null) Glyph(glyph, tint = ink, size = if (small) 18.dp else 22.dp)
        AnimatedVisibility(
            named,
            enter = expandHorizontally(spring(stiffness = Spring.StiffnessMediumLow)) + fadeIn(tween(200)),
            exit = shrinkHorizontally(spring(stiffness = Spring.StiffnessMediumLow)) + fadeOut(tween(100)),
        ) { Line(name, Modifier.padding(start = if (glyph == null) 4.dp else 9.dp, end = 4.dp), Type.strong, ink) }
    }
}
