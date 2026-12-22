package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.COLUMNS
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.ROWS
import com.projectgraphite.slate.board.Tile
import kotlin.math.roundToInt

private val configurable = setOf(Kind.STAT, Kind.GRAPH, Kind.KEYS, Kind.TIMER, Kind.WORLD_CLOCK, Kind.WEATHER, Kind.CALENDAR, Kind.AGENDA)

private fun kindIcon(kind: Kind) = when (kind) {
    Kind.CLOCK, Kind.WORLD_CLOCK, Kind.TIMER -> "bell"
    Kind.CALENDAR, Kind.AGENDA -> "calendar"
    Kind.NOTE -> "edit"
    Kind.WEATHER -> "partCloud"
    Kind.MEDIA -> "music"
    Kind.STAT, Kind.GRAPH, Kind.PROCESSES -> "dashboard"
    Kind.DRIVES -> "folder"
    Kind.MIXER, Kind.SONAR -> "volumeUp"
    Kind.ROUTING -> "headphones"
    Kind.KEYS -> "keyboard"
    Kind.BATTERIES -> "battery"
    Kind.AGENTS, Kind.LIMITS, Kind.TOKENS -> "sparkle"
    Kind.STARTUP -> "power"
    Kind.MACHINE -> "monitor"
}

@Composable
fun PageEditor(page: Page) {
    val palette = LocalPalette.current
    val store = LocalSlate.current.store
    var selected by remember(page.id) { mutableStateOf<String?>(null) }
    BoxWithConstraints(Modifier.fillMaxSize(), Alignment.Center) {
        BoxWithConstraints(
            (if (maxHeight > maxWidth) Modifier.fillMaxWidth().aspectRatio(COLUMNS / ROWS.toFloat()) else Modifier.fillMaxSize())
                .clickable(remember { MutableInteractionSource() }, null) { selected = null },
        ) {
            val cellWidth = (maxWidth + GAP) / COLUMNS
            val cellHeight = (maxHeight + GAP) / ROWS
            Box(
                Modifier.fillMaxSize().drawBehind {
                    for (x in 0..COLUMNS) for (y in 0..ROWS) drawCircle(palette.faint, 1.5.dp.toPx(), Offset(cellWidth.toPx() * x - GAP.toPx() / 2, cellHeight.toPx() * y - GAP.toPx() / 2))
                },
            )
            page.tiles.forEach { tile ->
                key(tile.id) {
                    EditableTile(page, tile, tile.id == selected, cellWidth, cellHeight, { selected = tile.id }) { changed -> store.change { it.update(changed) } }
                }
            }
        }
    }
}

@Composable
private fun EditableTile(page: Page, tile: Tile, selected: Boolean, cellWidth: Dp, cellHeight: Dp, onSelect: () -> Unit, onChange: (Page) -> Unit) {
    val palette = LocalPalette.current
    val open = LocalOpenSheet.current
    val slate = LocalSlate.current
    val latestPage by rememberUpdatedState(page)
    val latestTile by rememberUpdatedState(tile)
    var drag by remember { mutableStateOf<Offset?>(null) }
    var stretch by remember { mutableStateOf(Offset.Zero) }

    fun moved(offset: Offset, width: Float, height: Float): Page? = latestTile.run {
        latestPage.move(this, x + (offset.x / width).roundToInt(), y + (offset.y / height).roundToInt())
    }

    fun resized(offset: Offset, width: Float, height: Float): Tile = latestTile.run {
        generateSequence(1f) { (it - 0.1f).takeIf { share -> share >= 0f } }
            .map { copy(w = (w + (offset.x * it / width).roundToInt()).coerceAtLeast(kind.minWidth), h = (h + (offset.y * it / height).roundToInt()).coerceAtLeast(kind.minHeight)) }
            .firstOrNull(latestPage::accepts) ?: this
    }

    val fits = with(LocalDensity.current) { drag.let { it == null || moved(it, cellWidth.toPx(), cellHeight.toPx()) != null } }

    Box(
        Modifier.zIndex(if (drag == null) 0f else 1f).cell(tile.x, tile.y, tile.w, tile.h, cellWidth, cellHeight)
            .offset { drag?.let { IntOffset(it.x.roundToInt(), it.y.roundToInt()) } ?: IntOffset.Zero },
    ) {
        Box(
            Modifier.fillMaxSize().clip(CardShape).background(palette.raised)
                .border(if (selected) 2.dp else 1.dp, if (!fits) palette.danger else if (selected) palette.ink else palette.outline, CardShape)
                .clickable(onClick = onSelect)
                .pointerInput(cellWidth, cellHeight) {
                    detectDragGestures(
                        onDragStart = {
                            onSelect()
                            drag = Offset.Zero
                        },
                        onDragEnd = {
                            drag?.let { moved(it, cellWidth.toPx(), cellHeight.toPx()) }?.let(onChange) ?: slate.notify("It does not fit there")
                            drag = null
                        },
                        onDragCancel = { drag = null },
                    ) { change, amount ->
                        change.consume()
                        drag = (drag ?: Offset.Zero) + amount
                    }
                },
            Alignment.Center,
        ) {
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Glyph(kindIcon(tile.kind), tint = palette.muted)
                Line(if (tile.kind == Kind.STAT || tile.kind == Kind.GRAPH) tile.reading.title else tile.kind.title, style = Type.label)
            }
        }
        if (selected) {
            Row(Modifier.align(Alignment.TopEnd)) {
                if (tile.kind in configurable) GlyphButton("settings", "Set up ${tile.kind.title}") { open(if (tile.kind == Kind.WEATHER) Sheet.Places else Sheet.TileSettings(tile.id)) }
                GlyphButton("trash", "Remove ${tile.kind.title}") { onChange(page.copy(tiles = page.tiles.filter { it.id != tile.id })) }
            }
            Box(
                Modifier.align(Alignment.BottomEnd).size(48.dp).pointerInput(cellWidth, cellHeight) {
                    detectDragGestures(onDragStart = { stretch = Offset.Zero }) { change, amount ->
                        change.consume()
                        stretch += amount
                        val next = resized(stretch, cellWidth.toPx(), cellHeight.toPx())
                        if (next != latestTile) {
                            stretch -= Offset((next.w - latestTile.w) * cellWidth.toPx(), (next.h - latestTile.h) * cellHeight.toPx())
                            onChange(latestPage.with(next))
                        }
                    }
                },
                Alignment.Center,
            ) { ResizeMark(palette.ink) }
        }
    }
}

@Composable
private fun ResizeMark(color: Color) = Box(
    Modifier.size(16.dp).drawBehind {
        val width = 3.dp.toPx()
        drawLine(color, Offset(size.width, 0f), Offset(size.width, size.height), width)
        drawLine(color, Offset(0f, size.height), Offset(size.width, size.height), width)
    },
)

@Composable
fun EditBar(board: Board, current: Int, goTo: (String) -> Unit, onDone: () -> Unit) {
    val store = LocalSlate.current.store
    val open = LocalOpenSheet.current
    val index = current.coerceAtMost(board.pages.lastIndex)
    val page = board.pages[index]
    val shift = { by: Int -> store.change { known -> known.copy(pages = known.pages.toMutableList().apply { add(index + by, removeAt(index)) }) }; goTo(page.id) }
    Row(Modifier.fillMaxWidth().height(60.dp).padding(bottom = 6.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
        PageTabs(board, index, goTo, Modifier.weight(1f))
        GlyphButton("back", "Move this page left", enabled = index > 0) { shift(-1) }
        GlyphButton("forward", "Move this page right", enabled = index < board.pages.lastIndex) { shift(1) }
        TextButton("Page") { open(Sheet.PageName(page.id)) }
        TextButton("Widget", icon = "plus") { open(Sheet.AddTile) }
        TextButton("Done", strong = true, onClick = onDone)
    }
}
