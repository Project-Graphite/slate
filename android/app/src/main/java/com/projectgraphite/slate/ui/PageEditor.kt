package com.projectgraphite.slate.ui

import com.projectgraphite.slate.widgets.title
import android.view.HapticFeedbackConstants
import com.projectgraphite.slate.board.BoardStore
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.spring
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.verticalScroll
import com.projectgraphite.slate.board.arrange
import com.projectgraphite.slate.board.columnsFor
import com.projectgraphite.slate.board.fitted
import com.projectgraphite.slate.board.homeIndex
import com.projectgraphite.slate.board.keep
import com.projectgraphite.slate.board.rowHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Section
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.placed
import com.projectgraphite.slate.board.with
import com.projectgraphite.slate.tools.CardButton
import com.projectgraphite.slate.tools.CardEvent
import com.projectgraphite.slate.tools.NoticeCard
import com.projectgraphite.slate.tools.at
import com.projectgraphite.slate.widgets.Widget
import com.projectgraphite.slate.widgets.icon
import com.projectgraphite.slate.widgets.left
import com.projectgraphite.slate.widgets.run
import com.projectgraphite.slate.widgets.shown
import kotlin.math.roundToInt
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update

private var taken by mutableStateOf(emptyList<Pair<Board, Board>>())

fun BoardStore.changeUndoably(edit: (Board) -> Board): Boolean {
    val before = board.value
    val changed = change(edit)
    val after = board.value
    if (changed && (after.pages != before.pages || after.saved != before.saved)) taken = (taken + (before to after)).takeLast(20)
    return changed
}

fun Board.undoable() = taken.lastOrNull()?.let { (before, after) -> before.takeIf { !preferences.locked && pages == after.pages && saved == after.saved } }

fun BoardStore.undo() {
    val before = board.value.undoable() ?: return
    if (change { it.copy(pages = before.pages, saved = before.saved) }) taken = taken.dropLast(1)
}

fun Slate.changeAndTell(text: String, tag: String, icon: String, edit: (Board) -> Board): Boolean {
    if (!store.changeUndoably(edit)) return false
    val made = taken.lastOrNull()
    cards.say(NoticeCard(text, tag = tag, icon = icon, buttons = listOf(CardButton("Undo")))) { event ->
        if (event is CardEvent.Pressed) {
            if (taken.lastOrNull() === made && store.board.value.undoable() != null) store.undo()
            else notify("Can’t undo this. The pages have changed since", false)
        }
        true
    }
    return true
}

fun Board.glyph(page: Page) = page.icon.ifEmpty { if (page.id == pages[homeIndex()].id) "home" else page.tiles.maxByOrNull { it.w * it.h }?.let { it.kind.icon } ?: "dashboard" }

private val Tile.place get() = Rect(Offset(x.toFloat(), y.toFloat()), Size(w.toFloat(), h.toFloat()))

private class Grab(val id: String, val resizes: Boolean, val finger: Float) {
    var travel by mutableStateOf(Offset.Zero)

    fun place(tile: Tile, page: Page) = tile.run {
        if (resizes) Rect(
            place.topLeft,
            Size(
                (w + travel.x).coerceIn(minOf(kind.minWidth, w).toFloat(), (page.columns - x).toFloat()),
                (h + travel.y).coerceIn(minOf(kind.minHeight, h).toFloat(), (page.rows - y).toFloat()),
            ),
        )
        else Rect(Offset((x + travel.x).coerceIn(0f, (page.columns - w).toFloat()), (y + travel.y).coerceIn(0f, (page.rows - h).toFloat())), place.size)
    }

    fun wanted(page: Page) = page.tiles.find { it.id == id }?.let { tile ->
        place(tile, page).run { tile.copy(x = left.roundToInt(), y = top.roundToInt(), w = width.roundToInt(), h = height.roundToInt()) }
    }
}

private fun Modifier.at(cellWidth: Dp, cellHeight: Dp, gap: Dp, place: () -> Rect) = layout { measurable, _ ->
    val rect = place()
    val placeable = measurable.measure(Constraints.fixed((cellWidth * rect.width - gap).roundToPx(), (cellHeight * rect.height - gap).roundToPx()))
    layout(placeable.width, placeable.height) { placeable.placeRelativeWithLayer((cellWidth * rect.left).roundToPx(), (cellHeight * rect.top).roundToPx()) }
}

@Composable
fun PageEditor(page: Page, look: Preferences, power: Power, marked: String?) {
    val palette = LocalPalette.current
    val slate = LocalSlate.current
    val view = LocalView.current
    val density = LocalDensity.current
    val scroll = remember(page.id) { ScrollState(0) }
    val sheets = LocalSheets.current
    var selected by remember(page.id) { mutableStateOf<String?>(null) }
    var grab by remember(page.id) { mutableStateOf<Grab?>(null) }
    BoxWithConstraints(Modifier.fillMaxSize().padding(start = look.margin.dp, end = look.margin.dp, top = look.margin.dp)) {
        val columns = page.columnsFor(maxWidth.value, maxHeight.value)
        val shown = remember(page, columns) { page.fitted(columns) }
        val wanted by remember(shown) { derivedStateOf { grab?.wanted(shown) } }
        val next = remember(shown, wanted) { wanted?.let(shown::makeRoom) }
        val gap = GAP
        val cellWidth = (maxWidth + gap) / shown.columns
        val cellHeight = page.rowHeight(shown.arrange(shown.columns), maxHeight.value, gap.value).dp
        val scrolls = cellHeight * shown.rows > maxHeight + gap
        val save = { changed: Page -> slate.store.changeUndoably { board -> board.update(board.pages.first { it.id == page.id }.keep(changed)) } }
        val drop by rememberUpdatedState {
            if (next == null) slate.notify("Does not fit") else if (!shown.tiles.containsAll(next.tiles)) save(next)
            grab = null
        }

        fun Modifier.grabs(id: String, resizes: Boolean) = pointerInput(cellWidth, cellHeight, scrolls) {
            val begin = { at: Offset ->
                view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                selected = id
                grab = Grab(id, resizes, if (resizes) at.y - size.height - gap.toPx() else at.y)
            }
            val follow = { change: PointerInputChange, amount: Offset ->
                change.consume()
                grab?.run { travel += Offset(amount.x / cellWidth.toPx(), amount.y / cellHeight.toPx()) }
                Unit
            }
            if (scrolls && !resizes) detectDragGesturesAfterLongPress(begin, { drop() }, { grab = null }, follow)
            else detectDragGestures(begin, { drop() }, { grab = null }, follow)
        }

        val ids = shown.tiles.map(Tile::id).toSet()
        var known by remember(page.id) { mutableStateOf(ids) }
        LaunchedEffect(ids) {
            val added = shown.tiles.find { it.id !in known }
            known = ids
            if (added != null) {
                selected = added.id
                scroll.animateScrollTo(with(density) { (cellHeight * added.y).roundToPx() })
            }
        }
        LaunchedEffect(marked) {
            val moved = shown.tiles.find { it.id == marked } ?: return@LaunchedEffect
            selected = marked
            scroll.animateScrollTo(with(density) { (cellHeight * moved.y).roundToPx() })
        }
        if (scrolls) grab?.let { held ->
            LaunchedEffect(held) {
                val row = with(density) { cellHeight.toPx() }
                val edge = with(density) { 72.dp.toPx() }
                var last = withFrameNanos { it }
                while (true) withFrameNanos { now ->
                    val place = shown.tiles.find { it.id == held.id }?.let { held.place(it, shown) } ?: return@withFrameNanos
                    val finger = (if (held.resizes) place.bottom else place.top) * row + held.finger - scroll.value
                    val beyond = maxOf(finger - scroll.viewportSize + edge, 0f) + minOf(finger - edge, 0f)
                    if (beyond * held.travel.y > 0) held.travel += Offset(0f, scroll.dispatchRawDelta(beyond * (now - last) / 150_000_000) / row)
                    last = now
                }
            }
        }
        Box(Modifier.fillMaxSize().verticalScroll(scroll)) {
            Box(Modifier.fillMaxWidth().height(cellHeight * shown.rows - gap).clickable(remember { MutableInteractionSource() }, null) { selected = null }) {
                Box(
                    Modifier.fillMaxSize().drawBehind {
                        for (x in 0..shown.columns) for (y in 0..shown.rows) drawCircle(palette.faint, 1.5.dp.toPx(), Offset(cellWidth.toPx() * x - gap.toPx() / 2, cellHeight.toPx() * y - gap.toPx() / 2))
                    },
                )
                next?.tiles?.find { it.id == wanted?.id }?.let { landing -> Box(Modifier.at(cellWidth, cellHeight, gap) { landing.place }.border(2.dp, palette.muted, CardShape)) }
                shown.tiles.forEach { tile ->
                    key(tile.id) {
                        val held = grab?.takeIf { it.id == tile.id }
                        val place = (next ?: shown).tiles.first { it.id == tile.id }.place
                        val glide = remember { Animatable(place, Rect.VectorConverter) }
                        LaunchedEffect(held, place) {
                            if (held == null) glide.animateTo(place, spring(stiffness = Spring.StiffnessMediumLow))
                            else snapshotFlow { held.place(tile, shown) }.collect { glide.snapTo(it) }
                        }
                        EditableTile(
                            tile, look, power,
                            Modifier.zIndex(if (held == null) 0f else 1f).at(cellWidth, cellHeight, gap) { held?.place(tile, shown) ?: glide.value },
                            Modifier.grabs(tile.id, false),
                            Modifier.grabs(tile.id, true),
                            selected == tile.id,
                            held != null,
                            held == null || next != null,
                            { sheets.open(TileSheet(tile.id, tile.kind)) },
                        ) { save(shown.copy(tiles = shown.tiles - tile)) }
                    }
                }
            }
        }
    }
}

@Composable
private fun EditableTile(tile: Tile, look: Preferences, power: Power, modifier: Modifier, moves: Modifier, resizes: Modifier, selected: Boolean, held: Boolean, fits: Boolean, onOpen: () -> Unit, onDelete: () -> Unit) {
    val palette = LocalPalette.current
    val title = tile.name.ifEmpty { tile.title() }
    Box(modifier) {
        Box(Modifier.fillMaxSize().alpha(if (held) 0.8f else 1f).clearAndSetSemantics {}) { CompositionLocalProvider(LocalStill provides true) { Widget(tile, look, power) } }
        Box(
            Modifier.fillMaxSize().clip(CardShape)
                .border(if (selected || held) 2.dp else 1.dp, if (!fits) palette.danger else if (selected || held) palette.ink else palette.faint, CardShape)
                .semantics { contentDescription = title }
                .clickable(role = Role.Button, onClickLabel = "Settings", onClick = rememberPress(onOpen))
                .then(moves),
        )
        if (!held) Box(Modifier.align(Alignment.TopEnd).size(48.dp).clickable(remember { MutableInteractionSource() }, null, role = Role.Button, onClickLabel = "Delete $title", onClick = rememberPress(onDelete)).padding(5.dp), Alignment.TopEnd) {
            Mark { Glyph("close", tint = palette.ink, size = 14.dp, description = "Delete $title") }
        }
        Box(Modifier.align(Alignment.BottomEnd).size(48.dp).then(resizes).padding(5.dp), Alignment.BottomEnd) { Mark { ResizeMark(palette.ink) } }
    }
}

@Composable
private fun Mark(content: @Composable () -> Unit) {
    val palette = LocalPalette.current
    Box(Modifier.size(28.dp).clip(CircleShape).background(palette.raised).border(1.dp, palette.faint, CircleShape), Alignment.Center) { content() }
}

@Composable
private fun ResizeMark(color: Color) = Box(
    Modifier.size(9.dp).drawBehind {
        val width = 2.dp.toPx()
        drawLine(color, Offset(size.width, 0f), Offset(size.width, size.height), width, StrokeCap.Round)
        drawLine(color, Offset(0f, size.height), Offset(size.width, size.height), width, StrokeCap.Round)
    },
)

@Composable
fun EditBar(board: Board, current: Int, goTo: (String) -> Unit, upright: Boolean, onDone: () -> Unit) {
    val named = !upright && LocalConfiguration.current.screenWidthDp >= 600
    val sheets = LocalSheets.current
    val store = LocalSlate.current.store
    val page = board.pages[current.coerceAtMost(board.pages.lastIndex)].id
    DockBar(board, current, goTo, upright, onMove = { id, to -> store.changeUndoably { it.placed(id, to) } }, onAdd = { sheets.open(SettingsSheet(Section.PAGES, page, adding = true)) }) { EditTools(page, named, onDone) }
}

@Composable
fun EditTools(page: String, named: Boolean, onDone: () -> Unit) {
    val sheets = LocalSheets.current
    val store = LocalSlate.current.store
    if (store.board.collectAsStateWithLifecycle().value.undoable() != null) Bubble("Undo", "undo", named = named, onClick = store::undo)
    Bubble("Page", "edit", named = named) { sheets.open(SettingsSheet(Section.PAGES, page)) }
    Bubble("Widget", "plus", named = named) { sheets.open(AddTileSheet(page)) }
    Bubble("Done", "check", named = named, active = true, onClick = onDone)
}
