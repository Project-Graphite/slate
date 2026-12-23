package com.projectgraphite.slate.ui

import com.projectgraphite.slate.board.BoardStore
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import com.projectgraphite.slate.board.arrange
import com.projectgraphite.slate.board.columnsFor
import com.projectgraphite.slate.board.fitted
import com.projectgraphite.slate.board.keep
import com.projectgraphite.slate.board.rowHeight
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
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Tile
import kotlin.math.roundToInt

private var taken by mutableStateOf(emptyList<Pair<Board, Board>>())

fun BoardStore.takeAway(edit: (Board) -> Board): Boolean {
    val before = board.value
    val changed = change(edit)
    val after = board.value
    if (changed && (after.pages != before.pages || after.saved != before.saved)) taken = (taken + (before to after)).takeLast(20)
    return changed
}

fun Board.undoable() = taken.lastOrNull()?.let { (before, after) -> before.takeIf { pages == after.pages && saved == after.saved } }

fun BoardStore.undo() {
    val before = board.value.undoable() ?: return
    if (change { it.copy(pages = before.pages, saved = before.saved) }) taken = taken.dropLast(1)
}

@Composable
fun UndoButton(board: Board) {
    val store = LocalSlate.current.store
    if (board.undoable() != null) TextButton("Undo", Modifier.fillMaxWidth(), "undo", onClick = store::undo)
}

fun Page.glyph(first: Boolean = false) = icon.ifEmpty { if (first) "home" else tiles.maxByOrNull { it.w * it.h }?.let { it.kind.icon } ?: "dashboard" }

@Composable
fun PageEditor(page: Page) {
    val palette = LocalPalette.current
    val store = LocalSlate.current.store
    var selected by remember(page.id) { mutableStateOf<String?>(null) }
    BoxWithConstraints(Modifier.fillMaxSize().padding(start = 14.dp, end = 14.dp, top = 14.dp)) {
        val shown = page.fitted(page.columnsFor(maxWidth.value, maxHeight.value))
        val gap = GAP
        val cellWidth = (maxWidth + gap) / shown.columns
        val cellHeight = page.rowHeight(shown.arrange(shown.columns), maxHeight.value, gap.value).dp
        Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
            Box(Modifier.fillMaxWidth().height(cellHeight * shown.rows - gap).clickable(remember { MutableInteractionSource() }, null) { selected = null }) {
                Box(
                    Modifier.fillMaxSize().drawBehind {
                        for (x in 0..shown.columns) for (y in 0..shown.rows) drawCircle(palette.faint, 1.5.dp.toPx(), Offset(cellWidth.toPx() * x - gap.toPx() / 2, cellHeight.toPx() * y - gap.toPx() / 2))
                    },
                )
                shown.tiles.forEach { tile ->
                    key(tile.id) {
                        EditableTile(shown, tile, tile.id == selected, cellWidth, cellHeight, { selected = tile.id }, { store.takeAway { board -> board.update(board.pages.first { it.id == page.id }.keep(shown.copy(tiles = shown.tiles.filter { it.id != tile.id }))) } }) { changed ->
                            store.change { board -> board.update(board.pages.first { it.id == page.id }.keep(changed)) }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun EditableTile(page: Page, tile: Tile, selected: Boolean, cellWidth: Dp, cellHeight: Dp, onSelect: () -> Unit, onDelete: () -> Unit, onChange: (Page) -> Unit) {
    val palette = LocalPalette.current
    val sheets = LocalSheets.current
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
                Glyph(tile.kind.icon, tint = palette.muted)
                Line(tile.name.ifEmpty { if (tile.kind == Kind.STAT || tile.kind == Kind.GRAPH) tile.reading.title else tile.kind.title }, style = Type.label)
            }
        }
        if (selected) {
            Row(Modifier.align(Alignment.TopEnd)) {
                GlyphButton("settings", "Set up ${tile.kind.title}") { sheets.open(TileSheet(tile.id, tile.kind)) }
                GlyphButton("trash", "Delete ${tile.kind.title}", onClick = onDelete)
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
fun EditBar(board: Board, current: Int, goTo: (String) -> Unit, upright: Boolean, onDone: () -> Unit) {
    val sheets = LocalSheets.current
    val store = LocalSlate.current.store
    val page = board.pages[current.coerceAtMost(board.pages.lastIndex)]
    DockBar(board, current, goTo, upright) {
        if (board.undoable() != null) Bubble("Undo", "undo", named = !upright, onClick = store::undo)
        Bubble("Page", "edit", named = !upright) { sheets.open(PageSheet(page.id)) }
        Bubble("Widget", "plus", named = !upright) { sheets.open(AddTileSheet(page.id)) }
        Bubble("Done", "check", named = !upright, active = true, onClick = onDone)
    }
}
