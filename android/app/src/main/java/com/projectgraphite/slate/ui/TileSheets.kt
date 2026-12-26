package com.projectgraphite.slate.ui

import com.projectgraphite.slate.widgets.title
import com.projectgraphite.slate.widgets.modTile
import com.projectgraphite.slate.widgets.modKind
import com.projectgraphite.slate.widgets.found
import com.projectgraphite.slate.link.written
import com.projectgraphite.slate.link.filtersOf
import com.projectgraphite.slate.board.MOD_FILTERS
import com.projectgraphite.slate.board.Group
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
import com.projectgraphite.slate.board.COMMON
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.MINUTES
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.duplicate
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.newId
import com.projectgraphite.slate.board.offers
import com.projectgraphite.slate.board.with
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.FoundPlace
import com.projectgraphite.slate.link.PcApp
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.tools.words
import com.projectgraphite.slate.widgets.CalendarSources
import com.projectgraphite.slate.widgets.KeyIcon
import com.projectgraphite.slate.widgets.Ready
import com.projectgraphite.slate.widgets.cityName
import com.projectgraphite.slate.widgets.offeredKeys
import java.util.TimeZone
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

class AddTileSheet(private val page: String) : Sheet("Add a widget", scrolls = false) {
    override val topics = listOf("mods")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val topics = slate.link.topics
        val sheets = LocalSheets.current
        val goTo = LocalGoTo.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val off by topics.off.value.collectAsStateWithLifecycle()
        val here = board.pages.firstOrNull { it.id == page } ?: return
        var query by remember { mutableStateOf("") }
        val rooms = remember(here) { Kind.entries.associateWith { here.roomFor(it) } }
        val mods by topics.mods.value.collectAsStateWithLifecycle()
        val about = { room: Tile?, text: String -> if (room == null) "${tr(text)} · ${tr("on a new page")}" else text }
        val place = { kind: Kind, width: Int, height: Int, name: String, made: (Tile) -> Tile ->
            val room = here.roomFor(kind, width, height)
            if (room != null) slate.store.changeUndoably { it.update(here.with(made(room))) }
            else board.blank(name, page).let { blank -> blank.copy(tiles = listOfNotNull(blank.roomFor(kind, width, height)?.let(made))) }.let { added ->
                slate.store.changeUndoably { it.insert(added, after = page) }
                goTo(added.id)
            }
            sheets.close()
        }
        val found = Kind.entries.filter { kind -> kind != Kind.MOD && topics.offers(kind, off) && matches(query, kind.title, kind.about, kind.group.title) }
        val modded = mods.found(query)
        TextBox(query, "Search widgets", draft = false) { query = it }
        if (found.isEmpty() && modded.isEmpty()) Text("Nothing matches", color = LocalPalette.current.muted)
        LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            slate.copiedTile?.takeIf { query.isBlank() }?.let { copied ->
                item {
                    val name = copied.name.ifEmpty { copied.title() }
                    Choice("Paste $name", null, Modifier.fillMaxWidth(), about(rooms[copied.kind], "The widget you copied")) {
                        place(copied.kind, copied.kind.width, copied.kind.height, name) { room -> copied.renewed().copy(x = room.x, y = room.y, w = room.w, h = room.h, keys = copied.keys.map { key -> key.copy(id = newId()) }) }
                    }
                }
            }
            found.groupBy(Kind::group).toSortedMap().forEach { (group, kinds) ->
                item(group) { Heading(group.title) }
                items(kinds, { it }) { kind -> Choice(kind.title, null, Modifier.fillMaxWidth(), about(rooms[kind], kind.about)) { place(kind, kind.width, kind.height, kind.title) { it } } }
            }
            if (modded.isNotEmpty()) item(Group.MODS) { Heading(Group.MODS.title) }
            items(modded) { (mod, widget) ->
                val made = modTile(mod.id, widget)
                val room = remember(here, made.w, made.h) { here.roomFor(made.kind, made.w, made.h) }
                Choice(widget.name, null, Modifier.fillMaxWidth(), about(room, widget.about), widget.icon.ifEmpty { "sparkle" }) {
                    place(made.kind, made.w, made.h, widget.name) { made.copy(x = it.x, y = it.y, w = it.w, h = it.h) }
                }
            }
        }
    }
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
        TextButton("Duplicate this page", Modifier.fillMaxWidth(), "copy") { insert(page.duplicate("${page.name} copy")) }
        if (board.pages.size > 1) HoldButton("Hold to delete “${page.name}”", Modifier.fillMaxWidth(), "trash") {
            store.changeUndoably { known -> known.copy(pages = known.pages.filter { it.id != id }) }
            sheets.close()
        }
    }
}

class TileSheet(private val id: String, kind: Kind) : Sheet(kind.title) {
    override val topics = listOf("mods")
    private var named by mutableStateOf(kind.title)
    override val title get() = named

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val store = slate.store
        val sheets = LocalSheets.current
        val board by store.board.collectAsStateWithLifecycle()
        val tile = board.tileOf(id) ?: return
        val kindTitle = tile.title()
        SideEffect { named = kindTitle }
        when (tile.kind) {
            Kind.MOD -> ModFilters(tile)
            Kind.WORLD_CLOCK, Kind.DIAL -> ZonesContent(tile)
            Kind.STACK -> StackContent(tile)
            Kind.KEYS -> KeysContent(tile)
            Kind.APP_KEYS -> TextButton("Keys for each app", Modifier.fillMaxWidth(), "keyboard") { sheets.open(AppKeysSheet(id)) }
            Kind.CALENDAR, Kind.AGENDA -> CalendarSources()
            Kind.WEATHER -> TextButton("Choose the place", Modifier.fillMaxWidth(), "search") { sheets.open(PlacesSheet()) }
            else -> Unit
        }
        (if (tile.kind == Kind.MOD) COMMON else tile.kind.options + COMMON).forEach { option ->
            Heading(option.title)
            if (option.typed != null) TextBox(tile[option], option.typed, draft = false) { typed -> store.changeTile(id) { it.with(option, typed) } }
            else Options(option.choices.toList(), option.choices.first { it.first == tile[option] }, { it.second }) { (value, _) ->
                store.changeTile(id) { it.with(option, value) }
                if (option == MINUTES) {
                    val clocks = slate.link.topics.pad.timers.value.value
                    if (clocks?.timers?.any { it.id == id } == true) slate.pad("timer.save") {
                        put("id", id)
                        put("millis", value.toInt() * 60_000L)
                    }
                    if (clocks?.meetings?.containsKey(id) == true) slate.pad("meeting.set") {
                        put("id", id)
                        put("minutes", value.toInt())
                    }
                }
            }
        }
        Heading("Name")
        TextBox(tile.name, kindTitle, draft = false) { name -> store.changeTile(id) { it.copy(name = name) } }
        TextButton("Copy this widget", Modifier.fillMaxWidth(), "copy") {
            slate.copiedTile = tile
            slate.notify("Copied. Paste it from “Add a widget” on any page", true)
            sheets.close()
        }
    }
}

@Composable
private fun ModFilters(tile: Tile) {
    val store = LocalSlate.current.store
    val chosen = filtersOf(tile[MOD_FILTERS])
    tile.modKind()?.filters?.forEach { filter ->
        val all = listOf("" to filter.all) + filter.choices.filter { it.size == 2 }.map { (id, name) -> id to name }
        Heading(filter.title)
        Options(all, all.firstOrNull { it.first == chosen[filter.key] } ?: all.first(), { it.second }) { (value, _) ->
            val next = written(if (value.isEmpty()) chosen - filter.key else chosen + (filter.key to value))
            store.changeTile(tile.id) { it.with(MOD_FILTERS, next) }
        }
    }
}

class PlacesSheet : Sheet("Weather place") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        var query by remember { mutableStateOf("") }
        TextBox(query, "City", draft = false) { query = it }
        if (query.length > 1) asked("No city has that name", query) {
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
private fun ZonesContent(tile: Tile) {
    val store = LocalSlate.current.store
    var query by remember { mutableStateOf("") }
    val zones = remember { TimeZone.getAvailableIDs().filter { '/' in it && !it.startsWith("Etc/") && !it.startsWith("SystemV/") } }
    tile.zones.forEach { zone ->
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Line(cityName(zone), Modifier.weight(1f))
            GlyphButton("trash", "Remove ${cityName(zone)}") { store.changeTile(tile.id) { it.copy(zones = it.zones - zone) } }
        }
    }
    TextBox(query, "Add a city", draft = false) { query = it }
    if (query.length > 1) zones.filter { it !in tile.zones && cityName(it).contains(query.trim(), ignoreCase = true) }.take(8).forEach { zone ->
        Choice(cityName(zone), null, Modifier.fillMaxWidth(), zone.substringBefore('/')) {
            store.changeTile(tile.id) { it.copy(zones = it.zones + zone) }
            query = ""
        }
    }
}

@Composable
private fun KeysContent(tile: Tile) {
    val store = LocalSlate.current.store
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val slate = LocalSlate.current
    TextButton("Add a key", Modifier.fillMaxWidth(), "plus") { sheets.open(KeySheet(tile.id, null)) }
    slate.copiedKey?.let { copied ->
        TextButton("Paste ${copied.label.ifEmpty { "the key" }}", Modifier.fillMaxWidth(), "clipboard") { store.changeTile(tile.id) { it.copy(keys = it.keys + copied.copy(id = newId())) } }
    }
    tile.keys.forEachIndexed { index, key ->
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            KeyIcon(key, 24.dp, false, palette.ink)
            TextButton(key.label.ifEmpty { "Unnamed" }, Modifier.weight(1f)) { sheets.open(KeySheet(tile.id, key)) }
            GlyphButton("arrowUp", "Move ${key.label} earlier", enabled = index > 0) {
                store.changeTile(tile.id) { it.copy(keys = it.keys.toMutableList().apply { add(index - 1, removeAt(index)) }) }
            }
            GlyphButton("arrowDown", "Move ${key.label} later", enabled = index < tile.keys.lastIndex) {
                store.changeTile(tile.id) { it.copy(keys = it.keys.toMutableList().apply { add(index + 1, removeAt(index)) }) }
            }
        }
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
                GlyphButton("copy", "Copy this key") {
                    slate.copiedKey = key
                    slate.notify("Copied. Paste it in any set of keys", true)
                }
                GlyphButton("image", "Own icon") { sheets.open(MarkSheet(key.icon) { icon -> draft = draft?.copy(icon = icon) }) }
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

class MarkSheet(private val chosen: String, private val onChoose: (String) -> Unit) : Sheet("Own icon") {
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
    val shown = asked("The PC listed no apps") { slate.listed<PcApp>("apps") } ?: return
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
