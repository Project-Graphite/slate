package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import com.projectgraphite.slate.board.over
import com.projectgraphite.slate.tools.CardButton
import com.projectgraphite.slate.tools.CardEvent
import com.projectgraphite.slate.tools.NoticeCard
import com.projectgraphite.slate.widgets.title
import com.projectgraphite.slate.widgets.modKind
import com.projectgraphite.slate.widgets.found
import com.projectgraphite.slate.link.written
import com.projectgraphite.slate.link.filtersOf
import com.projectgraphite.slate.board.MOD_FILTERS
import androidx.compose.runtime.SideEffect
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import com.projectgraphite.slate.board.templates
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.APP_ICON
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.duplicate
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.newId
import com.projectgraphite.slate.board.with
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.FoundPlace
import com.projectgraphite.slate.link.PcApp
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.tools.words
import com.projectgraphite.slate.widgets.Ready
import com.projectgraphite.slate.widgets.offeredKeys
import kotlinx.coroutines.delay
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put

suspend inline fun <reified T> Slate.listed(action: String, noinline build: JsonObjectBuilder.() -> Unit = {}): List<T> = wire.decodeFromJsonElement(link.act(action, build))

suspend inline fun <reified T> Slate.ask(action: String, noinline build: JsonObjectBuilder.() -> Unit = {}): List<T> = try {
    listed(action, build)
} catch (error: ActionFailed) {
    notify(error.message.orEmpty(), false)
    emptyList()
}

fun matches(query: String, vararg texts: String) = texts.any { it.contains(query.trim(), ignoreCase = true) || tr(it).contains(query.trim(), ignoreCase = true) }

fun Slate.place(page: String, kind: Kind, width: Int, height: Int, name: String, goTo: (String) -> Unit, made: (Tile) -> Tile): Tile? {
    val board = store.board.value
    val here = board.pages.first { it.id == page }
    val room = here.roomFor(kind, width, height)
    if (room != null) return made(room).takeIf { tile -> store.changeUndoably { it.update(here.with(tile)) } }
    val blank = board.blank(name, page)
    val tile = blank.roomFor(kind, width, height)?.let(made)
    if (!store.changeUndoably { it.insert(blank.copy(tiles = listOfNotNull(tile)), after = page) }) return null
    goTo(blank.id)
    return tile
}

class PageSheet(private val id: String) : Sheet("Page") {
    @Composable
    override fun ColumnScope.Content() {
        val store = LocalSlate.current.store
        val sheets = LocalSheets.current
        val goTo = LocalGoTo.current
        val board by store.board.collectAsStateWithLifecycle()
        val page = board.pages.firstOrNull { it.id == id } ?: return
        val index = board.pages.indexOf(page)
        var name by remember { mutableStateOf(page.name) }
        val move = { to: Int -> store.change { known -> known.copy(pages = known.pages.toMutableList().apply { add(to, removeAt(index)) }) } }
        TextBox(name, "Name", draft = false) { typed ->
            name = typed
            if (typed.isNotBlank()) store.change { known -> known.update(known.pages.first { it.id == id }.copy(name = typed.trim())) }
        }
        Heading("Icon in the dock")
        IconPicker(board.glyph(page)) { icon -> store.change { known -> known.update(known.pages.first { it.id == id }.copy(icon = icon)) } }
        OwnMark(page.icon) { icon -> store.change { known -> known.update(known.pages.first { it.id == id }.copy(icon = icon)) } }
        PageExtras(page)
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton("Earlier", Modifier.weight(1f), "back", enabled = index > 0) { move(index - 1) }
            TextButton("Later", Modifier.weight(1f), "forward", enabled = index < board.pages.lastIndex) { move(index + 1) }
        }
        val insert = { added: Page ->
            store.changeUndoably { it.insert(added, after = id) }
            goTo(added.id)
            sheets.close()
        }
        TextButton("Add an empty page after this one", Modifier.fillMaxWidth(), "plus") { insert(board.blank("Page ${board.pages.size + 1}", id)) }
        TextButton("Add a ready-made page", Modifier.fillMaxWidth(), "dashboard") { sheets.open(TemplatesSheet(id)) }
        TextButton("Duplicate page", Modifier.fillMaxWidth(), "copy") { insert(page.duplicate("${page.name} copy")) }
        if (board.pages.size > 1) HoldButton("Hold to delete “${page.name}”", Modifier.fillMaxWidth(), "trash") {
            store.changeUndoably { known -> known.copy(pages = known.pages.filter { it.id != id }) }
            sheets.close()
        }
    }
}

class TileSheet(private val id: String, kind: Kind, private val around: Tile? = null) : Sheet(kind.title, scrolls = false) {
    override val widest = 1040.dp
    override val topics = listOf("mods")
    private var named by mutableStateOf(kind.title)
    override val title get() = named
    private var shown by mutableStateOf<Tile?>(null)
    override val tiles get() = listOfNotNull(shown)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val tile = board.tileOf(id) ?: return
        val page = board.pages.first { page -> page.tiles.any { it.withStacked.contains(tile) } }
        val look = remember(board.preferences, page.look) { board.preferences.over(page.look) }
        val kindTitle = tile.title()
        SideEffect {
            named = kindTitle
            shown = tile
        }
        val stage = @Composable { modifier: Modifier -> Preview(tile, page.shapeOf(id, LocalRoom.current(), look), look, modifier, wallpaper = true) }
        val settings = @Composable { modifier: Modifier ->
            Column(modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(18.dp)) {
                Specific(tile)
                OwnOptions(tile, look)
                SharedSettings(tile.kind, tile)
                Appearance(tile, look)
                Titled("Name") { TextBox(tile.name, kindTitle, draft = false) { name -> slate.store.changeTile(id) { it.copy(name = name) } } }
                TileActions(tile, around?.let { board.tileOf(it.id) } ?: board.holder(id))
            }
        }
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
            if (maxWidth >= 600.dp) Row(Modifier.fillMaxSize(), Arrangement.spacedBy(24.dp)) {
                stage(Modifier.weight(0.85f).fillMaxHeight())
                settings(Modifier.weight(1f).fillMaxHeight())
            } else Column(Modifier.fillMaxSize(), Arrangement.spacedBy(16.dp)) {
                stage(Modifier.fillMaxWidth().height(minOf(210.dp, this@BoxWithConstraints.maxHeight * 0.36f)))
                settings(Modifier.weight(1f).fillMaxWidth())
            }
        }
    }
}

@Composable
private fun Specific(tile: Tile) {
    val sheets = LocalSheets.current
    when (tile.kind) {
        Kind.MOD -> ModFilters(tile)
        Kind.STACK -> StackContent(tile)
        Kind.KEYS -> KeysContent(tile)
        Kind.APP_KEYS -> TextButton("Keys for each app", Modifier.fillMaxWidth(), "keyboard") { sheets.open(AppKeysSheet(tile.id)) }
        Kind.WINDOW_PART -> TextButton("Choose the window and the part", Modifier.fillMaxWidth(), "windowPart") { sheets.open(WindowPartSheet(PartPlace.Known(tile.id))) }
        Kind.NOTE -> NoteShown(tile)
        Kind.MIXER -> MixerApps(tile)
        else -> Unit
    }
}

@Composable
private fun TileActions(tile: Tile, around: Tile?) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val arrange = LocalArrange.current
    val setUp = LocalSetUp.current
    val title = tile.name.ifEmpty { tile.title() }
    Column(Modifier.fillMaxWidth().padding(top = 6.dp), Arrangement.spacedBy(8.dp)) {
        if (around != null) TextButton("${around.name.ifEmpty { around.kind.title }} settings", Modifier.fillMaxWidth(), around.kind.icon) { setUp?.invoke(around, null) }
        if (slate.store.board.value.holder(tile.id) == null) TextButton("Move and resize", Modifier.fillMaxWidth(), "expand") { arrange(tile.id) }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton("Copy", Modifier.weight(1f), "copy") {
                slate.copiedTile = tile
                slate.notify("Copied. Paste it from “Add a widget” on any page", true)
                sheets.close()
            }
            TextButton("Delete", Modifier.weight(1f), "trash", danger = true) {
                sheets.close()
                slate.delete(tile.id, title)
            }
        }
    }
}

fun Slate.delete(tile: String, name: String) {
    if (store.changeUndoably { it.without(tile) }) cards.say(NoticeCard("$name was deleted", tag = "tile:$tile", icon = "trash", buttons = listOf(CardButton("Undo")))) { event ->
        if (event is CardEvent.Pressed) store.undo()
        true
    }
}

@Composable
private fun ModFilters(tile: Tile) {
    val store = LocalSlate.current.store
    val chosen = filtersOf(tile[MOD_FILTERS])
    tile.modKind()?.filters?.forEach { filter ->
        val all = listOf("" to filter.all) + filter.choices.filter { it.size == 2 }.map { (id, name) -> id to name }
        Titled(filter.title) {
            Picks(all, (all.firstOrNull { it.first == chosen[filter.key] } ?: all.first()).first) { value ->
                val next = written(if (value.isEmpty()) chosen - filter.key else chosen + (filter.key to value))
                store.changeTile(tile.id) { it.with(MOD_FILTERS, next) }
            }
        }
    }
}

class PlacesSheet : Sheet("Weather location") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        var query by remember { mutableStateOf("") }
        TextBox(query, "City", draft = false) { query = it }
        if (query.length > 1) asked("No matching cities", query) {
            delay(350)
            slate.listed<FoundPlace>("places") { put("query", query.trim()) }
        }?.forEach { place ->
            Choice(place.name, null, Modifier.fillMaxWidth(), place.region) {
                slate.act("place") { put("place", wire.encodeToJsonElement(FoundPlace.serializer(), place)) }
                sheets.back()
            }
        }
    }
}

@Composable
private fun KeysContent(tile: Tile) {
    val slate = LocalSlate.current
    val store = slate.store
    val sheets = LocalSheets.current
    Titled("Keys") {
        slate.copiedKey?.let { copied ->
            TextButton("Paste ${copied.label.ifEmpty { "the key" }}", Modifier.fillMaxWidth(), "clipboard") { store.changeTile(tile.id) { it.copy(keys = it.keys + copied.copy(id = newId())) } }
        }
        KeyShelf(tile.keys, { sheets.open(KeySheet(tile.id, null)) }, { from, to -> store.changeTile(tile.id) { it.copy(keys = it.keys.shifted(from, to)) } }) { sheets.open(KeySheet(tile.id, tile.keys[it])) }
    }
}

private val dialSlots = listOf("" to "Key", "left" to "Dial left", "right" to "Dial right", "press" to "Dial press")

private enum class KeyType(val title: String) { ACTION("Action"), APP("App"), HOTKEY("Hotkey"), LINK("Web link"), PAGE("Page"), BUILD("More") }

class KeySheet(private val tile: String, private val known: DeckKey?, private val set: String = "") : Sheet(if (known == null) "New key" else "Edit key") {
    private var draft by mutableStateOf(known)
    override val unsaved get() = draft != known
    private var type by mutableStateOf(
        when (known?.action) {
            is KeyAction.App -> KeyType.APP
            is KeyAction.Hotkey -> KeyType.HOTKEY
            is KeyAction.Link -> KeyType.LINK
            is KeyAction.Page -> KeyType.PAGE
            is KeyAction.Text, is KeyAction.Steps, is KeyAction.Toggle, is KeyAction.Hold, is KeyAction.Folder -> KeyType.BUILD
            else -> KeyType.ACTION
        },
    )

    @Composable
    override fun ColumnScope.Content() {
        val store = LocalSlate.current.store
        val sheets = LocalSheets.current
        val board by store.board.collectAsStateWithLifecycle()
        val pick = { label: String, icon: String, action: KeyAction -> draft = draft?.copy(label = label, icon = icon, action = action) ?: DeckKey(label = label, icon = icon, action = action, set = set) }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            if (known != null) HoldButton("Hold to delete", Modifier.weight(1f), "trash") {
                store.changeTile(tile) { it.copy(keys = it.keys.filter { key -> key.id != known.id }) }
                sheets.back()
            }
            TextButton("Save", Modifier.weight(1f), strong = true, enabled = draft != null) {
                draft?.let { key -> store.changeTile(tile) { it.copy(keys = if (known == null) it.keys + key else it.keys.map { old -> if (old.id == key.id) key else old }) } }
                sheets.back()
            }
        }
        val slate = LocalSlate.current
        draft?.let { key ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                TextBox(key.label, "Name", Modifier.weight(1f)) { draft = key.copy(label = it) }
                GlyphButton("copy", "Copy key") {
                    slate.copiedKey = key
                    slate.notify("Copied. Paste it in any set of keys", true)
                }
                GlyphButton("image", "Custom icon") { sheets.open(MarkSheet(key.icon) { icon -> draft = draft?.copy(icon = icon) }) }
            }
            if (board.pages.any { page -> page.tiles.any { it.id == tile && it.kind == Kind.APP_KEYS } }) {
                Options(dialSlots, dialSlots.first { it.first == key.dial }, { it.second }) { draft = key.copy(dial = it.first) }
            }
            if (key.action !is KeyAction.App || key.icon != APP_ICON) IconPicker(key.icon) { draft = key.copy(icon = it) }
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                TextButton("When held: ${key.held?.words() ?: "nothing"}", Modifier.weight(1f)) { sheets.open(ActionSheet { _, _, action -> draft = draft?.copy(held = action) }) }
                if (key.held != null) GlyphButton("trash", "Do nothing when held") { draft = key.copy(held = null) }
            }
        }
        Options(KeyType.entries, type, { it.title }) { type = it }
        when (type) {
            KeyType.APP -> Column(Modifier.height(360.dp), Arrangement.spacedBy(10.dp)) { AppPicker((draft?.action as? KeyAction.App)?.id) { pick(it.name, APP_ICON, KeyAction.App(it.id)) } }
            KeyType.HOTKEY -> HotkeyPicker((draft?.action as? KeyAction.Hotkey)?.keys.orEmpty()) { pick(draft?.label.orEmpty(), draft?.icon?.takeIf { icon -> icon != APP_ICON } ?: "keyboard", KeyAction.Hotkey(it)) }
            KeyType.LINK -> TextBox((draft?.action as? KeyAction.Link)?.url.orEmpty(), "https://") { pick(draft?.label.orEmpty(), draft?.icon?.takeIf { icon -> icon != APP_ICON } ?: "link", KeyAction.Link(it)) }
            KeyType.PAGE -> board.pages.forEach { page -> Choice(page.name, draft?.action == KeyAction.Page(page.id), Modifier.fillMaxWidth()) { pick(page.name, board.glyph(page), KeyAction.Page(page.id)) } }
            KeyType.ACTION -> Column(Modifier.height(360.dp), Arrangement.spacedBy(10.dp)) { ActionPicker(draft?.action) { pick(it.label, it.icon, it.action) } }
            KeyType.BUILD -> BuildPicker(draft?.action) { label, icon, action ->
                val same = draft?.takeIf { it.action::class == action::class }
                pick(same?.label ?: label, same?.icon ?: icon, action)
            }
        }
    }
}

class MarkSheet(private val chosen: String, private val onChoose: (String) -> Unit) : Sheet("Custom icon") {
    @Composable
    override fun ColumnScope.Content() = OwnMark(chosen, onChoose)
}

class TemplatesSheet(private val after: String) : Sheet("Ready-made pages", wide = true) {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val goTo = LocalGoTo.current
        val palette = LocalPalette.current
        val pc by slate.link.topics.pc.value.collectAsStateWithLifecycle()
        val has = pc?.abilities.orEmpty().toSet()
        templates.mapNotNull { template -> template.page(has)?.let { template to it } }.forEach { (template, page) ->
            Row(
                Modifier.fillMaxWidth().clip(ControlShape).background(palette.raised).clickable {
                    slate.store.change { it.insert(page, after = after) }
                    goTo(page.id)
                    sheets.close()
                }.padding(12.dp),
                Arrangement.spacedBy(14.dp),
                Alignment.CenterVertically,
            ) {
                Canvas(Modifier.width(96.dp).height(64.dp)) {
                    page.tiles.forEach { tile ->
                        drawRoundRect(
                            palette.muted,
                            Offset(size.width * tile.x / page.columns, size.height * tile.y / page.rows),
                            Size(size.width * tile.w / page.columns - 3.dp.toPx(), size.height * tile.h / page.rows - 3.dp.toPx()),
                            CornerRadius(3.dp.toPx()),
                        )
                    }
                }
                Column(Modifier.weight(1f)) {
                    Text(template.title, style = Type.strong)
                    Text(template.about, color = palette.muted, style = Type.small)
                }
            }
        }
    }
}

@Composable
fun IconPicker(chosen: String, onChoose: (String) -> Unit) = LazyVerticalGrid(GridCells.Adaptive(48.dp), Modifier.fillMaxWidth().height(148.dp)) {
    items(Icons.names) { GlyphButton(it, spokenIcon(it), active = it == chosen) { onChoose(it) } }
}

fun spokenIcon(name: String) = tr(name.replace(Regex("(?<=[a-z])(?=[A-Z0-9])"), " ").lowercase())

@Composable
fun ColumnScope.AppPicker(chosen: String?, onChoose: (PcApp) -> Unit) {
    val slate = LocalSlate.current
    var query by remember { mutableStateOf("") }
    TextBox(query, "Search the PC's apps", draft = false) { query = it }
    val shown = asked("No apps listed on the PC") { slate.listed<PcApp>("apps") } ?: return
    val found = shown.filter { it.name.contains(query.trim(), ignoreCase = true) }
    if (found.isEmpty()) Text("Nothing matches", color = LocalPalette.current.muted)
    LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        items(found, { it.id }) { app -> Choice(app.name, app.id == chosen, Modifier.fillMaxWidth()) { onChoose(app) } }
    }
}

@Composable
fun HotkeyPicker(keys: String, onChange: (String) -> Unit) {
    val parts = keys.split('+').filter(String::isNotEmpty)
    val modifiers = listOf("ctrl", "shift", "alt", "win")
    val held = parts.filter { it in modifiers }
    val last = parts.lastOrNull { it !in modifiers }.orEmpty()
    val join = { all: List<String>, end: String -> onChange((modifiers.filter(all::contains) + end).filter(String::isNotEmpty).joinToString("+")) }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        modifiers.forEach { name ->
            Choice(name.replaceFirstChar(Char::uppercase), name in held, Modifier.weight(1f)) { join(if (name in held) held - name else held + name, last) }
        }
    }
    TextBox(last, "Key, such as s, f5, left or printscreen") { join(held, it.trim().lowercase()) }
}

@Composable
fun ColumnScope.ActionPicker(chosen: KeyAction?, onChoose: (Ready) -> Unit) {
    var query by remember { mutableStateOf("") }
    val offered = offeredKeys().filter { matches(query, it.label, it.group) }
    TextBox(query, "Search actions", draft = false) { query = it }
    if (offered.isEmpty()) Text("Nothing matches", color = LocalPalette.current.muted)
    LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        offered.groupBy(Ready::group).forEach { (group, found) ->
            item(group) { Heading(group) }
            items(found) { ready -> Choice(ready.label, ready.action == chosen, Modifier.fillMaxWidth()) { onChoose(ready) } }
        }
    }
}
