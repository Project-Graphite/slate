package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Footprint
import com.projectgraphite.slate.board.Group
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.STACK_LIMIT
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.newId
import com.projectgraphite.slate.board.offers
import com.projectgraphite.slate.board.over
import com.projectgraphite.slate.widgets.found
import com.projectgraphite.slate.widgets.modTile
import com.projectgraphite.slate.widgets.title
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

private val PICTURE = 150.dp

private class Offered(val tile: Tile, val title: String, val about: String, val icon: String, val group: Group?, val made: Tile = tile)

class AddTileSheet(private val page: String, private val stack: String? = null) : Sheet("Add a widget", scrolls = false) {
    override val widest = 1040.dp
    override val topics = listOf("mods")
    private var inSight by mutableStateOf(emptyList<Tile>())
    override val tiles get() = inSight

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val goTo = LocalGoTo.current
        val topics = slate.link.topics
        val board by slate.store.board.collectAsStateWithLifecycle()
        val off by topics.off.value.collectAsStateWithLifecycle()
        val mods by topics.mods.value.collectAsStateWithLifecycle()
        val here = board.pages.firstOrNull { it.id == page && (stack == null || it.tiles.any { tile -> tile.id == stack }) } ?: return Gone()
        val look = remember(board.preferences, here.look) { board.preferences.over(here.look) }
        val print = here.footprint(LocalRoom.current(), look)
        var query by rememberSaveable { mutableStateOf("") }
        val copied = slate.copiedTile?.takeIf { query.isBlank() && (stack == null || it.kind != Kind.STACK) }?.let { Offered(it.copy(id = "copied"), "Paste ${it.name.ifEmpty { it.title() }}", "The widget you copied", it.kind.icon, null, it) }
        val offered = remember(query, off, mods, stack) {
            Kind.entries.filter { kind -> kind != Kind.MOD && (stack == null || kind != Kind.STACK) && topics.offers(kind, off) && matches(query, kind.title, kind.about, kind.group.title) }
                .map { Offered(Tile("preview-$it", it, 0, 0).sampled(), it.title, it.about, it.icon, it.group, Tile(kind = it, x = 0, y = 0)) } +
                mods.found(query).map { (mod, widget) -> modTile(mod.id, widget).let { Offered(it.copy(id = "preview-${mod.id}-${widget.id}"), widget.name, widget.about, widget.icon.ifEmpty { "sparkle" }, Group.MODS, it) } }
        }
        val rooms = remember(here, offered, copied?.made) { (offered + listOfNotNull(copied)).associate { it.tile.id to (stack != null || here.roomFor(it.made.kind, it.made.w, it.made.h) != null) } }
        val add = { one: Offered ->
            val fresh = one.made.renewed().run { copy(keys = keys.map { it.copy(id = newId()) }) }
            if (stack != null) {
                slate.store.changeUndoably { known -> known.changeTile(stack) { if (it.stack.size < STACK_LIMIT) it.copy(stack = it.stack + fresh) else it } }
                sheets.back()
                if (slate.store.board.value.tileOf(fresh.id) != null) sheets.open(TileSheet(fresh.id, fresh.kind))
            } else if (one.made.kind == Kind.WINDOW_PART && one != copied) sheets.open(WindowPartSheet(PartPlace.New(page)))
            else slate.place(page, fresh.kind, fresh.w, fresh.h, one.title, goTo) { fresh.copy(x = it.x, y = it.y, w = it.w, h = it.h) }.let { placed ->
                sheets.close()
                if (placed != null) sheets.open(TileSheet(placed.id, placed.kind))
            }
        }
        val grid = rememberLazyGridState()
        val turn = remember { Mutex() }
        LaunchedEffect(offered, copied?.made) {
            snapshotFlow { if (grid.isScrollInProgress) null else grid.layoutInfo.visibleItemsInfo.map { it.key } }.collect { keys ->
                if (keys != null) inSight = (offered + listOfNotNull(copied)).map { it.tile }.filter { it.id in keys && it.kind !in starters }
            }
        }
        TextBox(query, "Search widgets", draft = false) { query = it }
        if (offered.isEmpty()) Text("Nothing matches", color = LocalPalette.current.muted)
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
            LazyVerticalGrid(
                GridCells.Adaptive(if (maxWidth < 600.dp) 150.dp else 220.dp), Modifier.fillMaxSize(), grid,
                horizontalArrangement = Arrangement.spacedBy(14.dp), verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                copied?.let { item(it.tile.id) { Offer(it, print, look, rooms.getValue(it.tile.id), grid, turn) { add(it) } } }
                offered.groupBy { it.group }.toSortedMap(compareBy { it }).forEach { (group, all) ->
                    item("group-$group", { GridItemSpan(maxLineSpan) }) { Heading(group!!.title) }
                    items(all, { it.tile.id }) { one -> Offer(one, print, look, rooms[one.tile.id] != false, grid, turn) { add(one) } }
                }
            }
        }
    }
}

@Composable
private fun Offer(one: Offered, print: Footprint, look: Preferences, fits: Boolean, grid: LazyGridState, turn: Mutex, onAdd: () -> Unit) {
    val palette = LocalPalette.current
    var ready by rememberSaveable(one.tile.id) { mutableStateOf(false) }
    if (!ready) LaunchedEffect(Unit) {
        snapshotFlow { grid.isScrollInProgress }.first { !it }
        turn.withLock { withFrameNanos {} }
        ready = true
    }
    Column(Modifier.clip(PictureShape).clickable(role = Role.Button, onClickLabel = "Add", onClick = rememberPress(onAdd)).padding(bottom = 6.dp)) {
        if (ready) Preview(one.tile, DpSize(print.wide(one.tile.w).dp, print.high(one.tile.h).dp), look, Modifier.fillMaxWidth().height(PICTURE))
        else Box(Modifier.fillMaxWidth().height(PICTURE).clip(PictureShape).background(paletteFor(look).background), Alignment.Center) { Glyph(one.icon, tint = palette.faint, size = 32.dp) }
        Line(one.title, Modifier.padding(start = 4.dp, end = 4.dp, top = 8.dp), Type.strong)
        Text(if (fits) one.about else "${tr("On a new page")} · ${tr(one.about)}", Modifier.padding(horizontal = 4.dp), palette.muted, style = Type.small, maxLines = 2, overflow = TextOverflow.Ellipsis)
    }
}
