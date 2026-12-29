package com.projectgraphite.slate.ui

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.round
import androidx.compose.ui.zIndex
import androidx.core.content.edit
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.BoardStore
import com.projectgraphite.slate.board.COLUMNS
import com.projectgraphite.slate.board.Hold
import com.projectgraphite.slate.board.Layout
import com.projectgraphite.slate.board.MARK_PICTURE
import com.projectgraphite.slate.board.MARK_TEXT
import com.projectgraphite.slate.board.PAGE_LOOKS
import com.projectgraphite.slate.board.PICTURE
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.ROWS
import com.projectgraphite.slate.board.Section
import com.projectgraphite.slate.board.Setting
import com.projectgraphite.slate.board.TEXT
import com.projectgraphite.slate.board.Use
import com.projectgraphite.slate.board.changes
import com.projectgraphite.slate.board.defaultBoard
import com.projectgraphite.slate.board.duplicate
import com.projectgraphite.slate.board.homeIndex
import com.projectgraphite.slate.board.looking
import com.projectgraphite.slate.board.over
import com.projectgraphite.slate.board.placed
import com.projectgraphite.slate.board.templates
import com.projectgraphite.slate.tools.CardButton
import com.projectgraphite.slate.tools.CardEvent
import com.projectgraphite.slate.tools.NoticeCard
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update

private val grids = listOf(4 to ROWS, 6 to 12, COLUMNS to ROWS, 16 to 10, 16 to 12, 20 to 12)
private val PULL = 48.dp

private enum class MarkWay(val title: String) { ICONS("Icons"), TEXT("Text"), PICTURE("Picture") }

val LocalEdit = staticCompositionLocalOf<(String) -> Unit> { {} }

class Paging {
    var page by mutableStateOf<String?>(null)
    var adding by mutableStateOf(false)
    var looks by mutableStateOf(false)
    var marks by mutableStateOf(false)

    fun open(page: String?, adding: Boolean) {
        this.page = page
        this.adding = adding
        looks = false
        marks = false
    }
}

@Composable
fun PagesArea(paging: Paging, alone: Boolean) {
    val sheets = LocalSheets.current
    val board by LocalSlate.current.store.board.collectAsStateWithLifecycle()
    val here = LocalPage.current
    val page = board.pages.firstOrNull { it.id == paging.page } ?: board.pages.firstOrNull { it.id == here } ?: board.pages.first()
    val locked = board.preferences.locked
    val pane = @Composable { modifier: Modifier ->
        if (locked) Locked()
        else if (paging.adding) Gallery(page, board, paging, alone, modifier)
        else key(page.id) { PagePane(page, board, paging, alone, modifier) }
    }
    if (alone && (paging.page != null || paging.adding)) return pane(Modifier.fillMaxSize())
    val shelf = @Composable { modifier: Modifier ->
        Scrolls(modifier) {
            if (alone && locked) Locked()
            if (!locked) PageSets(board)
            Pages(board, page.takeUnless { alone }, paging, locked) { id, adding -> if (alone) sheets.open(SettingsSheet(Section.PAGES, id, adding)) else paging.open(id, adding) }
            GamePages(board.preferences)
            if (!locked) OriginalPages()
        }
    }
    if (alone) shelf(Modifier.fillMaxSize())
    else Row(Modifier.fillMaxSize(), Arrangement.spacedBy(28.dp)) {
        shelf(Modifier.weight(1.2f).fillMaxHeight())
        Box(Modifier.weight(1f).fillMaxHeight()) { pane(Modifier.fillMaxSize()) }
    }
}

@Composable
private fun Locked() {
    val store = LocalSlate.current.store
    Titled("Pages are locked") { TextButton("Unlock", Modifier.fillMaxWidth(), "unlock") { store.change { it.copy(preferences = it.preferences.copy(locked = false)) } } }
}

@Composable
private fun PageSets(board: Board) {
    val store = LocalSlate.current.store
    var naming by remember { mutableStateOf(false) }
    var editing by remember { mutableStateOf(false) }
    var name by remember { mutableStateOf("") }
    Titled("Page sets") {
        Chips {
            board.saved.forEach { set -> Choice(set.name, set.pages == board.pages) { store.changeUndoably { it.copy(pages = set.pages) } } }
            Choice("Save set", null, icon = "plus") { naming = !naming }
            if (board.saved.isNotEmpty()) GlyphButton("edit", "Edit page sets", active = editing) { editing = !editing }
        }
        if (naming) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            TextBox(name, "Name", Modifier.weight(1f), draft = false) { name = it }
            TextButton(if (board.saved.any { it.name == name.trim() }) "Replace" else "Save", enabled = name.isNotBlank(), strong = true) {
                store.changeUndoably { known -> known.copy(saved = known.saved.filter { it.name != name.trim() } + Layout(name.trim(), known.pages)) }
                name = ""
                naming = false
            }
        }
        if (editing) board.saved.forEach { set ->
            SettingRow(set.name, null, null) {
                TextButton("Replace", icon = "refresh", enabled = set.pages != board.pages) { store.changeUndoably { known -> known.copy(saved = known.saved.map { if (it.name == set.name) Layout(set.name, known.pages) else it }) } }
                GlyphButton("trash", "Delete ${set.name}") { store.changeUndoably { it.copy(saved = it.saved - set) } }
            }
        }
    }
}

@Composable
private fun Pages(board: Board, chosen: Page?, paging: Paging, locked: Boolean, onOpen: (String, Boolean) -> Unit) = Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
    val palette = LocalPalette.current
    val store = LocalSlate.current.store
    val room = LocalRoom.current()
    val pages = board.turning.pages
    val home = board.pages[board.homeIndex()].id
    val over = remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().heightIn(min = 40.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        Text("Pages", Modifier.weight(1f), style = Type.strong)
        if (board.undoable() != null) TextButton("Undo", icon = "undo", onClick = store::undo)
    }
    Shelf(
        pages, Page::id, if (room.width > room.height) 140.dp else 96.dp, { it * (room.height / room.width) + 30.dp }, 12.dp, PictureShape, Page::name,
        { if (!locked) onOpen(pages[it].id, false) }, { from, to -> store.changeUndoably { it.placed(pages[from].id, to) } }, Modifier.zIndex(1f), !locked,
        over, { index -> pages[index].id.let { id -> if (id != home) store.change { it.copy(preferences = it.preferences.copy(dropPage = id)) } } },
        if (locked) null else { modifier ->
            Column(modifier.clip(PictureShape).clickable(role = Role.Button, onClick = rememberPress { onOpen((chosen ?: pages.last()).id, true) }), Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally) {
                Box(Modifier.fillMaxWidth().aspectRatio(room.width / room.height).clip(PictureShape).border(if (paging.adding) 2.dp else 1.dp, if (paging.adding) palette.accent else palette.outline, PictureShape), Alignment.Center) { Glyph("plus", tint = palette.muted) }
                Line("Add page", style = Type.small, color = palette.muted)
            }
        },
    ) { page, held, modifier ->
        val on = held || !paging.adding && page.id == chosen?.id
        Column(modifier, Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally) {
            PagePicture(page, board.preferences, Modifier.fillMaxWidth().then(if (on) Modifier.border(2.dp, palette.accent, PictureShape) else Modifier))
            Row(Modifier.padding(horizontal = 4.dp), Arrangement.spacedBy(5.dp), Alignment.CenterVertically) {
                if (page.id == home) Glyph("home", tint = if (on) palette.ink else palette.muted, size = 14.dp)
                Line(page.name, style = Type.small, color = if (on) palette.ink else palette.muted)
            }
        }
    }
    PulledPage(board, over.value, chosen != null && chosen == board.dropped && !paging.adding, locked) { onOpen(it, false) }
}

@Composable
private fun PulledPage(board: Board, aimed: Boolean, chosen: Boolean, locked: Boolean, onOpen: (String) -> Unit) {
    val palette = LocalPalette.current
    val view = LocalView.current
    val store = LocalSlate.current.store
    val dropped = board.dropped
    var travel by remember(dropped?.id) { mutableStateOf<Offset?>(null) }
    val back by rememberUpdatedState { store.change { it.copy(preferences = it.preferences.copy(dropPage = "")) } }
    Row(
        Modifier.fillMaxWidth().zIndex(if (travel == null) 0f else 2f).offset { (travel ?: Offset.Zero).round() }.clip(ControlShape).background(palette.raised)
            .border(if (aimed || chosen || travel != null) 2.dp else 1.dp, if (aimed || chosen || travel != null) palette.accent else palette.raised, ControlShape)
            .then(if (dropped == null || locked) Modifier else Modifier.clickable(role = Role.Button, onClick = rememberPress { onOpen(dropped.id) }))
            .then(
                if (dropped == null || locked) Modifier else Modifier.pointerInput(dropped.id) {
                    detectDragGesturesAfterLongPress(
                        {
                            view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                            travel = Offset.Zero
                        },
                        {
                            if ((travel ?: Offset.Zero).y < -PULL.toPx()) back()
                            travel = null
                        },
                        { travel = null },
                    ) { change, by ->
                        change.consume()
                        travel = (travel ?: Offset.Zero) + by
                    }
                },
            ).padding(10.dp),
        Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
    ) {
        Box(Modifier.height(56.dp), Alignment.Center) {
            if (dropped == null) Glyph("sliders", Modifier.padding(horizontal = 24.dp), palette.muted) else PagePicture(dropped, board.preferences, Modifier.fillMaxHeight())
        }
        Column(Modifier.weight(1f)) {
            Line(if (aimed) "Drop it here" else dropped?.name ?: "Control centre", style = Type.label)
            Line("Swipe-down page", style = Type.small, color = palette.muted)
        }
        if (dropped != null && !locked) GlyphButton("undo", "Put page back in dock") { back() }
    }
}

@Composable
private fun GamePages(preferences: Preferences) = ByItself("gamePage", { SampleGame() }) {
    if (preferences.gamePage) BringBack("Tap a game to restore its page.", preferences.gamesWithoutPage, { it }, { "undo" }) { copy(gamesWithoutPage = gamesWithoutPage - it) }
}

@Composable
private fun OriginalPages() {
    val slate = LocalSlate.current
    val phone = LocalConfiguration.current.smallestScreenWidthDp < 600
    HoldButton("Hold to restore the original pages", Modifier.fillMaxWidth(), "refresh") { slate.store.changeUndoably { it.copy(pages = defaultBoard(slate.abilities(), phone = phone).pages) } }
}

private fun BoardStore.edit(page: String, change: (Page) -> Page) = change { known -> known.update(change(known.pages.first { it.id == page })) }

private fun Slate.addPage(page: Page, after: String): Boolean = store.changeUndoably { it.insert(page, after) }.also { added ->
    if (added) cards.say(NoticeCard("${page.name} was added", tag = "page:${page.id}", icon = "dashboard", buttons = listOf(CardButton("Undo")))) { event ->
        if (event is CardEvent.Pressed) store.undo()
        true
    }
}

@Composable
private fun PagePane(page: Page, board: Board, paging: Paging, alone: Boolean, modifier: Modifier) {
    val slate = LocalSlate.current
    val store = slate.store
    val sheets = LocalSheets.current
    val goTo = LocalGoTo.current
    val edit = LocalEdit.current
    val turning = board.turning.pages
    val index = turning.indexOf(page)
    if (paging.marks) return MarkPane(page, board, paging, modifier)
    var name by remember { mutableStateOf(page.name) }
    val header = @Composable {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Box(
                Modifier.size(48.dp).clip(ControlShape).background(LocalPalette.current.raised).semantics { contentDescription = "Icon" }.clickable(role = Role.Button, onClick = rememberPress { paging.marks = true }),
                Alignment.Center,
            ) { Glyph(board.glyph(page)) }
            TextBox(name, "Name", Modifier.weight(1f), draft = false) { typed ->
                name = typed
                if (typed.isNotBlank()) store.edit(page.id) { it.copy(name = typed.trim()) }
            }
            if (index >= 0) {
                GlyphButton("back", "Earlier", enabled = index > 0) { store.changeUndoably { it.placed(page.id, index - 1) } }
                GlyphButton("forward", "Later", enabled = index < turning.lastIndex) { store.changeUndoably { it.placed(page.id, index + 1) } }
            }
        }
        Segments(listOf("page" to "Page", "look" to "Look"), if (paging.looks) "look" else "page") { paging.looks = it == "look" }
    }
    Column(modifier, Arrangement.spacedBy(14.dp)) {
        if (alone) PagePicture(page, board.preferences, Modifier.align(Alignment.CenterHorizontally).height(150.dp))
        header()
        key(paging.looks) {
            Scrolls(Modifier.weight(1f).fillMaxWidth()) {
                if (paging.looks) PageLook(page, board.preferences)
                else {
                    PagePlace(page, board)
                    Titled("Grid") {
                        Tiles(grids, 84.dp) { (columns, rows), each ->
                            Pictured("$columns × $rows", page.columns == columns && page.rows == rows, 48.dp, each, onClick = {
                                if (page.sized(columns, rows) == null) slate.notify("Move or shrink widgets to fit the new grid", false)
                                else store.edit(page.id) { it.sized(columns, rows) ?: it }
                            }) { DrawnGrid(columns, rows) }
                        }
                        if (page.fitted.isNotEmpty()) TextButton("Auto-arrange other screen sizes", Modifier.fillMaxWidth(), "refresh") { store.edit(page.id) { it.copy(fitted = emptyMap()) } }
                    }
                    OwnLook(page, board.preferences) { it.key == "homeAfter" }
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        TextButton("Edit widgets", Modifier.fillMaxWidth(), "edit", strong = true) { edit(page.id) }
                        TextButton("Duplicate", Modifier.fillMaxWidth(), "copy") {
                            val copy = page.duplicate("${page.name} copy")
                            if (store.changeUndoably { it.insert(copy, after = page.id) }) {
                                goTo(copy.id)
                                paging.page = copy.id
                            }
                        }
                        if (board.pages.size > 1) HoldButton("Hold to delete", Modifier.fillMaxWidth(), "trash", danger = true) {
                            if (store.changeUndoably { known -> known.copy(pages = known.pages.filter { it.id != page.id }) }) {
                                if (alone) sheets.back() else paging.page = null
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun PagePlace(page: Page, board: Board) {
    val store = LocalSlate.current.store
    val home = board.pages[board.homeIndex()].id == page.id
    val drops = board.dropped?.id == page.id
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        if (!drops) Choice("Home page", home, Modifier.weight(1f), icon = "home") { store.change { it.copy(preferences = it.preferences.copy(homePage = page.id)) } }
        if (home) Spacer(Modifier.weight(1f))
        else Choice("Swipe down", drops, Modifier.weight(1f), icon = "arrowDown") { store.change { it.copy(preferences = it.preferences.copy(dropPage = if (drops) "" else page.id)) } }
    }
}

@Composable
private fun OwnLook(page: Page, preferences: Preferences, which: (Setting) -> Boolean) {
    val store = LocalSlate.current.store
    val shown = remember(preferences, page.look) { preferences.over(page.look) }
    val set = { setting: Setting, value: String -> store.edit(page.id) { it.copy(look = it.look.looking(setting, value)) } }
    PAGE_LOOKS.filter { which(it) && (it.matters(shown) || page.look.changes(it)) }.forEach { setting ->
        SettingView(setting, shown, if (page.look.changes(setting)) ({ set(setting, "") }) else null) { set(setting, it) }
    }
}

@Composable
private fun PageLook(page: Page, preferences: Preferences) {
    val store = LocalSlate.current.store
    WallpaperChooser(page.look["wallpaper"].orEmpty()) { chosen -> store.edit(page.id) { it.copy(look = if (chosen.isEmpty()) it.look - "wallpaper" else it.look + ("wallpaper" to chosen)) } }
    OwnLook(page, preferences) { it.key != "homeAfter" }
    if (page.look.keys.any { it != "homeAfter" }) TextButton("Use the device’s look", Modifier.fillMaxWidth(), "undo") { store.edit(page.id) { it.copy(look = it.look.filterKeys { key -> key == "homeAfter" }) } }
}

@Composable
private fun MarkPane(page: Page, board: Board, paging: Paging, modifier: Modifier) = Column(modifier, Arrangement.spacedBy(14.dp)) {
    val store = LocalSlate.current.store
    var way by remember { mutableStateOf(if (page.icon.startsWith(MARK_TEXT)) MarkWay.TEXT else if (page.icon.startsWith(MARK_PICTURE)) MarkWay.PICTURE else MarkWay.ICONS) }
    val choose = { icon: String -> store.edit(page.id) { it.copy(icon = icon) } }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        GlyphButton("back", "Back to the page") { paging.marks = false }
        Text("Icon", Modifier.weight(1f), style = Type.headline)
        Glyph(board.glyph(page), size = 28.dp)
    }
    Segments(MarkWay.entries.map { it.name to it.title }, way.name) { way = MarkWay.valueOf(it) }
    when (way) {
        MarkWay.ICONS -> IconPicker(board.glyph(page), Modifier.weight(1f)) { choose(it) }
        MarkWay.TEXT -> LetterMark(page.icon) { choose(it) }
        MarkWay.PICTURE -> PictureMark { choose(it) }
    }
}

@Composable
private fun Gallery(after: Page, board: Board, paging: Paging, alone: Boolean, modifier: Modifier) = Column(modifier, Arrangement.spacedBy(14.dp)) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val goTo = LocalGoTo.current
    val edit = LocalEdit.current
    val pc by slate.link.topics.pc.value.collectAsStateWithLifecycle()
    val ready = remember(pc?.abilities) { templates.mapNotNull { template -> template.page(pc?.abilities.orEmpty().toSet())?.let { it to template.about } } }
    val blank = remember { board.blank("Page ${board.pages.size + 1}", after.id) }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        Text("Add after ${after.name}", Modifier.weight(1f), style = Type.headline)
        if (!alone) GlyphButton("close", "Close the gallery") { paging.adding = false }
    }
    Scrolls(Modifier.weight(1f).fillMaxWidth()) {
        Tiles(listOf(blank to "Choose its widgets yourself") + ready, 170.dp) { (page, about), each ->
            Column(
                each.clip(PictureShape).clickable(role = Role.Button, onClickLabel = "Add", onClick = rememberPress {
                    if (slate.addPage(page, after.id)) {
                        sheets.close()
                        if (page == blank) edit(page.id) else goTo(page.id)
                    }
                }).padding(bottom = 8.dp),
                Arrangement.spacedBy(3.dp),
            ) {
                Box(Modifier.fillMaxWidth(), Alignment.Center) {
                    PagePicture(page, board.preferences, Modifier.fillMaxWidth())
                    if (page == blank) Glyph("plus", tint = LocalPalette.current.muted)
                }
                Line(if (page == blank) "Blank" else page.name, Modifier.padding(start = 4.dp, top = 5.dp), Type.strong)
                Text(about, Modifier.padding(horizontal = 4.dp), LocalPalette.current.muted, style = Type.small, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

@Composable
private fun DrawnGrid(columns: Int, rows: Int) {
    val palette = LocalPalette.current
    Canvas(Modifier.height(34.dp).aspectRatio(1.4f)) {
        (0..columns).forEach { drawLine(palette.faint, Offset(size.width * it / columns, 0f), Offset(size.width * it / columns, size.height), 1f) }
        (0..rows).forEach { drawLine(palette.faint, Offset(0f, size.height * it / rows), Offset(size.width, size.height * it / rows), 1f) }
    }
}