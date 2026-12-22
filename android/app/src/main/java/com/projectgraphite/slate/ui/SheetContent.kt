package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.BuildConfig
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.APP_ICON
import com.projectgraphite.slate.board.Awake
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Pace
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Reading
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.defaultBoard
import com.projectgraphite.slate.board.newId
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.FoundPlace
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.PcApp
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.CalendarSources
import com.projectgraphite.slate.widgets.DeviceChoices
import com.projectgraphite.slate.widgets.KeyIcon
import com.projectgraphite.slate.widgets.NewSessionContent
import com.projectgraphite.slate.widgets.SessionContent
import com.projectgraphite.slate.widgets.cityName
import kotlinx.coroutines.delay
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put
import java.util.TimeZone

private suspend inline fun <reified T> Slate.ask(action: String, noinline build: JsonObjectBuilder.() -> Unit = {}): List<T> = try {
    wire.decodeFromJsonElement(link.act(action, build))
} catch (error: ActionFailed) {
    notify(error.message)
    emptyList()
}

@Composable
fun SheetContent(sheet: Sheet, board: Board, current: Int, goTo: (String) -> Unit, onClose: () -> Unit) {
    val slate = LocalSlate.current
    val page = board.pages[current.coerceAtMost(board.pages.lastIndex)]
    val tile = { id: String -> board.pages.firstNotNullOfOrNull { known -> known.tiles.firstOrNull { it.id == id } } }
    when (sheet) {
        Sheet.Settings -> SheetFrame("Settings", onClose) { SettingsContent(board.preferences) }
        Sheet.Places -> SheetFrame("Weather place", onClose) { PlacesContent(onClose) }
        Sheet.AddTile -> SheetFrame("Add a widget", onClose) {
            Kind.entries.forEach { kind ->
                val room = page.roomFor(kind)
                Choice(kind.title, false, Modifier.fillMaxWidth(), if (room == null) "This page is full, so it opens on a new page" else kind.about) {
                    if (room == null) Page(name = kind.title, tiles = listOf(Tile(kind = kind, x = 0, y = 0))).let { added ->
                        slate.store.change { it.insert(added, after = page.id) }
                        goTo(added.id)
                    }
                    else slate.store.change { it.update(page.with(room)) }
                    onClose()
                }
            }
        }
        Sheet.NewSession -> SheetFrame("New session", onClose) { NewSessionContent(onClose) }
        is Sheet.Session -> SheetFrame("Session", onClose) { SessionContent(sheet.id, onClose) }
        is Sheet.Devices -> SheetFrame(if (sheet.side == "output") "Output device" else "Input device", onClose) {
            val sound by slate.link.topics.sound.value.collectAsStateWithLifecycle()
            val side = if (sheet.side == "output") sound?.output else sound?.input
            DeviceChoices(side?.devices.orEmpty(), side?.id) { slate.act("audio.device") { put("side", sheet.side); put("id", it) } }
        }
        is Sheet.PageName -> SheetFrame("Page", onClose) { PageContent(board, page, goTo, onClose) }
        is Sheet.TileSettings -> tile(sheet.tile)?.let { SheetFrame(it.kind.title, onClose) { TileContent(it) } } ?: onClose()
        is Sheet.EditKey -> tile(sheet.tile)?.let { found -> KeyEditor(found, found.keys.firstOrNull { it.id == sheet.key }, board) } ?: onClose()
    }
}

@Composable
private fun SettingsContent(preferences: Preferences) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val state by slate.link.state.collectAsStateWithLifecycle()
    val change = { edit: Preferences.() -> Preferences -> slate.store.change { it.copy(preferences = it.preferences.edit()) } }
    Heading("Background")
    Options(listOf(true, false), preferences.black, { if (it) "Black" else "Graphite" }) { change { copy(black = it) } }
    Heading("Covers and app icons")
    Options(listOf(false, true), preferences.colour, { if (it) "Colour" else "Grey" }) { change { copy(colour = it) } }
    Heading("Updates from the PC")
    Options(Pace.entries, preferences.pace, { it.title }) { change { copy(pace = it) } }
    Heading("Keep the screen on")
    Options(Awake.entries, preferences.awake, { it.title }) { change { copy(awake = it) } }
    Heading("When nobody touches it, show")
    Options(listOf(true, false), preferences.aod, { if (it) "Always-on display" else "The page, dimmed" }) { change { copy(aod = it) } }
    Heading("After")
    Options(listOf(1, 5, 15, 0), preferences.dimAfter, { if (it == 0) "Never" else "$it min" }) { change { copy(dimAfter = it) } }
    Heading("Brightness then")
    Options(listOf(1, 8, 25), preferences.dimTo, { "$it%" }) { change { copy(dimTo = it) } }
    Heading("When the PC is locked or away")
    Options(listOf(false, true), preferences.sleepWithPc, { if (it) "Let the screen turn off" else "Only dim" }) { change { copy(sleepWithPc = it) } }
    Heading("Warn when a battery is at or below")
    Options(listOf(10, 20, 30), preferences.lowBattery, { "$it%" }) { change { copy(lowBattery = it) } }
    Heading("Paired PC")
    when (val now = state) {
        is LinkState.Connected -> Text("Connected to ${now.pc}")
        is LinkState.Away -> Text("${now.pc} is away. ${now.reason}")
        is LinkState.Connecting -> Text("Connecting to ${now.pc}")
        LinkState.Unpaired -> Unit
    }
    HoldButton("Hold to forget this PC", Modifier.fillMaxWidth(), "trash", slate.link::forget)
    Heading("Layout")
    HoldButton("Hold to bring back the first layout", Modifier.fillMaxWidth(), "refresh") { slate.store.change { it.copy(pages = defaultBoard().pages) } }
    Text("Slate ${BuildConfig.VERSION_NAME}. Weather by Open-Meteo.", color = palette.muted, style = Type.small)
}

@Composable
private fun PlacesContent(onClose: () -> Unit) {
    val slate = LocalSlate.current
    var query by remember { mutableStateOf("") }
    val places by produceState(emptyList<FoundPlace>(), query) {
        if (query.length > 1) {
            delay(350)
            value = slate.ask("places") { put("query", query.trim()) }
        }
    }
    TextBox(query, "City") { query = it }
    places.forEach { place ->
        Choice(place.name, false, Modifier.fillMaxWidth(), place.region) {
            slate.act("place") { put("place", wire.encodeToJsonElement(FoundPlace.serializer(), place)) }
            onClose()
        }
    }
}

@Composable
private fun PageContent(board: Board, page: Page, goTo: (String) -> Unit, onClose: () -> Unit) {
    val store = LocalSlate.current.store
    var name by remember(page.id) { mutableStateOf(page.name) }
    TextBox(name, "Name") {
        name = it
        if (it.isNotBlank()) store.change { known -> known.update(known.pages.first { it.id == page.id }.copy(name = name.trim())) }
    }
    TextButton("Add an empty page after this one", Modifier.fillMaxWidth(), "plus") {
        val added = Page(name = "Page ${board.pages.size + 1}")
        store.change { it.insert(added, after = page.id) }
        goTo(added.id)
        onClose()
    }
    TextButton("Duplicate this page", Modifier.fillMaxWidth(), "copy") {
        val copy = page.copy(id = newId(), name = "${page.name} copy", tiles = page.tiles.map { it.copy(id = newId()) })
        store.change { it.insert(copy, after = page.id) }
        goTo(copy.id)
        onClose()
    }
    if (board.pages.size > 1) HoldButton("Hold to delete “${page.name}”", Modifier.fillMaxWidth(), "trash") {
        store.change { known -> known.copy(pages = known.pages.filter { it.id != page.id }) }
        onClose()
    }
}

@Composable
private fun TileContent(tile: Tile) {
    val store = LocalSlate.current.store
    when (tile.kind) {
        Kind.STAT, Kind.GRAPH -> Reading.entries.filter { tile.kind == Kind.STAT || it != Reading.UPTIME }.forEach { reading ->
            Choice(reading.title, reading == tile.reading, Modifier.fillMaxWidth()) { store.changeTile(tile.id) { it.copy(reading = reading) } }
        }
        Kind.TIMER -> Options(listOf(5, 10, 25, 50), tile.minutes, { "$it min" }) { minutes -> store.changeTile(tile.id) { it.copy(minutes = minutes) } }
        Kind.WORLD_CLOCK -> ZonesContent(tile)
        Kind.KEYS -> KeysContent(tile)
        Kind.CALENDAR, Kind.AGENDA -> CalendarSources()
        else -> Unit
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
    TextBox(query, "Add a city") { query = it }
    if (query.length > 1) zones.filter { it !in tile.zones && cityName(it).contains(query.trim(), ignoreCase = true) }.take(8).forEach { zone ->
        Choice(cityName(zone), false, Modifier.fillMaxWidth(), zone.substringBefore('/')) {
            store.changeTile(tile.id) { it.copy(zones = it.zones + zone) }
            query = ""
        }
    }
}

@Composable
private fun KeysContent(tile: Tile) {
    val store = LocalSlate.current.store
    val open = LocalOpenSheet.current
    val palette = LocalPalette.current
    TextButton("Add a key", Modifier.fillMaxWidth(), "plus") { open(Sheet.EditKey(tile.id, null)) }
    tile.keys.forEachIndexed { index, key ->
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            KeyIcon(key, 24.dp, false, palette.ink)
            TextButton(key.label.ifEmpty { "Unnamed" }, Modifier.weight(1f)) { open(Sheet.EditKey(tile.id, key.id)) }
            GlyphButton("arrowUp", "Move ${key.label} earlier", enabled = index > 0) {
                store.changeTile(tile.id) { it.copy(keys = it.keys.toMutableList().apply { add(index - 1, removeAt(index)) }) }
            }
            GlyphButton("arrowDown", "Move ${key.label} later", enabled = index < tile.keys.lastIndex) {
                store.changeTile(tile.id) { it.copy(keys = it.keys.toMutableList().apply { add(index + 1, removeAt(index)) }) }
            }
        }
    }
}

private enum class KeyType(val title: String) { APP("App"), HOTKEY("Hotkey"), LINK("Web link"), ACTION("Action"), PAGE("Page") }

private data class Ready(val label: String, val icon: String, val action: KeyAction)

private val actions = listOf(
    Ready("Play or pause", "play", KeyAction.Media("toggle")),
    Ready("Next track", "next", KeyAction.Media("next")),
    Ready("Previous track", "previous", KeyAction.Media("previous")),
    Ready("Mute the PC", "volumeMute", KeyAction.WindowsMute("output")),
    Ready("Mute the microphone", "mic", KeyAction.WindowsMute("input")),
    Ready("Swap Sonar output", "speaker", KeyAction.SonarSwap("output")),
    Ready("Swap Sonar microphone", "refresh", KeyAction.SonarSwap("mic")),
    Ready("Mute Sonar master", "volumeMute", KeyAction.SonarMute("master")),
    Ready("Mute Sonar game", "game", KeyAction.SonarMute("game")),
    Ready("Mute Sonar chat", "message", KeyAction.SonarMute("chat")),
    Ready("Mute Sonar media", "music", KeyAction.SonarMute("media")),
    Ready("Mute Sonar aux", "sparkle", KeyAction.SonarMute("aux")),
    Ready("Mute Sonar microphone", "mic", KeyAction.SonarMute("mic")),
    Ready("Lock the PC", "lock", KeyAction.System("lock")),
    Ready("Turn the displays off", "monitor", KeyAction.System("displays-off")),
    Ready("Put the PC to sleep", "moon", KeyAction.System("sleep")),
)

@Composable
private fun KeyEditor(tile: Tile, known: DeckKey?, board: Board) {
    val slate = LocalSlate.current
    val open = LocalOpenSheet.current
    var draft by remember { mutableStateOf(known) }
    var type by remember {
        mutableStateOf(
            when (known?.action) {
                null, is KeyAction.App -> KeyType.APP
                is KeyAction.Hotkey -> KeyType.HOTKEY
                is KeyAction.Link -> KeyType.LINK
                is KeyAction.Page -> KeyType.PAGE
                else -> KeyType.ACTION
            },
        )
    }
    val back = { open(Sheet.TileSettings(tile.id)) }
    val pick = { label: String, icon: String, action: KeyAction -> draft = draft?.copy(label = label, icon = icon, action = action) ?: DeckKey(label = label, icon = icon, action = action) }
    SheetFrame(if (known == null) "New key" else "Edit key", back, scrolls = false) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            if (known != null) HoldButton("Hold to delete", Modifier.weight(1f), "trash") {
                slate.store.changeTile(tile.id) { it.copy(keys = it.keys.filter { key -> key.id != known.id }) }
                back()
            }
            TextButton("Save", Modifier.weight(1f), strong = true, enabled = draft != null) {
                draft?.let { key -> slate.store.changeTile(tile.id) { it.copy(keys = if (known == null) it.keys + key else it.keys.map { old -> if (old.id == key.id) key else old }) } }
                back()
            }
        }
        draft?.let { key ->
            TextBox(key.label, "Name") { draft = key.copy(label = it) }
            if (key.action !is KeyAction.App || key.icon != APP_ICON) IconPicker(key.icon) { draft = key.copy(icon = it) }
        }
        Options(KeyType.entries, type, { it.title }) { type = it }
        when (type) {
            KeyType.APP -> AppPicker((draft?.action as? KeyAction.App)?.id) { pick(it.name, APP_ICON, KeyAction.App(it.id)) }
            KeyType.HOTKEY -> HotkeyPicker((draft?.action as? KeyAction.Hotkey)?.keys.orEmpty()) { pick(draft?.label.orEmpty(), draft?.icon?.takeIf { icon -> icon != APP_ICON } ?: "keyboard", KeyAction.Hotkey(it)) }
            KeyType.LINK -> TextBox((draft?.action as? KeyAction.Link)?.url.orEmpty(), "https://") { pick(draft?.label.orEmpty(), draft?.icon?.takeIf { icon -> icon != APP_ICON } ?: "link", KeyAction.Link(it)) }
            KeyType.PAGE -> board.pages.forEach { page -> Choice(page.name, draft?.action == KeyAction.Page(page.id), Modifier.fillMaxWidth()) { pick(page.name, "dashboard", KeyAction.Page(page.id)) } }
            KeyType.ACTION -> ActionPicker(draft?.action) { pick(it.label, it.icon, it.action) }
        }
    }
}

@Composable
private fun IconPicker(chosen: String, onChoose: (String) -> Unit) = LazyVerticalGrid(GridCells.Adaptive(48.dp), Modifier.fillMaxWidth().height(148.dp)) {
    items(Icons.names) { GlyphButton(it, it, active = it == chosen) { onChoose(it) } }
}

@Composable
private fun ColumnScope.AppPicker(chosen: String?, onChoose: (PcApp) -> Unit) {
    val slate = LocalSlate.current
    var query by remember { mutableStateOf("") }
    val apps by produceState<List<PcApp>?>(null) { value = slate.ask("apps") }
    TextBox(query, "Search the PC's apps") { query = it }
    val shown = apps ?: return Line("Reading the PC's apps", color = LocalPalette.current.muted)
    LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        items(shown.filter { it.name.contains(query.trim(), ignoreCase = true) }, { it.id }) { app ->
            Choice(app.name, app.id == chosen, Modifier.fillMaxWidth()) { onChoose(app) }
        }
    }
}

@Composable
private fun HotkeyPicker(keys: String, onChange: (String) -> Unit) {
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
private fun ColumnScope.ActionPicker(chosen: KeyAction?, onChoose: (Ready) -> Unit) {
    val slate = LocalSlate.current
    val commands by produceState(emptyList<String>()) { value = slate.ask("commands") }
    LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        items(commands.map { Ready(it, "keyboard", KeyAction.Command(it)) } + actions) { ready ->
            Choice(ready.label, ready.action == chosen, Modifier.fillMaxWidth()) { onChoose(ready) }
        }
    }
}
