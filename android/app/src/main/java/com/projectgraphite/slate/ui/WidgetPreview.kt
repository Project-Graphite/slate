package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.board.Footprint
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.TITLE_WORDS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.arrange
import com.projectgraphite.slate.board.controlPage
import com.projectgraphite.slate.board.footprint
import com.projectgraphite.slate.board.with
import com.projectgraphite.slate.widgets.Widget

val LocalStill = staticCompositionLocalOf { false }
val LocalPower = compositionLocalOf { Power() }
val LocalArrange = staticCompositionLocalOf<(String) -> Unit> { {} }
val LocalRoom = staticCompositionLocalOf<() -> DpSize> { { DpSize.Zero } }
val starters = setOf(Kind.EXTRA_SCREEN, Kind.WINDOW_PART, Kind.WEB_PAGE)
private val AROUND = 10.dp

fun Page.footprint(room: DpSize, look: Preferences): Footprint = footprint(room.width.value - 2 * look.margin, room.height.value - look.margin, look.gap.toFloat())

fun Page.shapeOf(id: String, room: DpSize, look: Preferences): DpSize {
    val print = footprint(room, look)
    val placed = arrange(print.columns).tiles.first { it.tile.withStacked.any { tile -> tile.id == id } }
    return DpSize(print.wide(placed.w).dp, print.high(placed.h).dp)
}

fun Tile.sampled(): Tile = when (kind) {
    Kind.KEYS -> copy(keys = controlPage(false).tiles.first { it.kind == Kind.KEYS }.keys.take(6))
    Kind.TITLE -> with(TITLE_WORDS, "Work")
    Kind.STACK -> copy(stack = listOf(Kind.WEATHER, Kind.CLOCK).map { Tile("$id-$it", it, 0, 0) })
    else -> this
}

@Composable
fun Starter(icon: String, name: String) = Card {
    Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
        Glyph(icon, tint = LocalPalette.current.muted, size = 32.dp)
        Text(name, style = Type.label.copy(textAlign = TextAlign.Center), maxLines = 2)
    }
}

@Composable
fun Preview(tile: Tile, shape: DpSize, look: Preferences, modifier: Modifier = Modifier, wallpaper: Boolean = false) = BoxWithConstraints(
    modifier.clip(PictureShape).background(paletteFor(look).background).clearAndSetSemantics {},
    Alignment.Center,
) {
    if (wallpaper) Backdrop(look)
    val power = LocalPower.current
    Scaled(minOf(1f, (maxWidth - AROUND * 2) / shape.width, (maxHeight - AROUND * 2) / shape.height), look) {
        CompositionLocalProvider(LocalStill provides true) { Box(Modifier.size(shape)) { Widget(tile, look, power) } }
    }
    Box(Modifier.matchParentSize().pointerInput(Unit) {})
}
