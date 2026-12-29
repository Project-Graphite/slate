package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.settings
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Game
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.OpenWindow
import com.projectgraphite.slate.link.PcApp
import com.projectgraphite.slate.link.Watching
import com.projectgraphite.slate.offers
import com.projectgraphite.slate.widgets.AllGames
import com.projectgraphite.slate.widgets.Cover
import com.projectgraphite.slate.widgets.WindowRow
import com.projectgraphite.slate.widgets.arranged
import com.projectgraphite.slate.widgets.does
import com.projectgraphite.slate.widgets.offeredKeys
import com.projectgraphite.slate.widgets.run
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.put

private val SPACE = 8.dp
private const val ROWS_A_FRAME = 1
private const val LIKELY = 4
private const val HIDDEN = "Hidden apps"

class Shelf(val title: String, val apps: List<PcApp>)

fun List<PcApp>.withGames(games: List<Game>): List<PcApp> {
    val names = games.mapTo(HashSet()) { it.name.lowercase() }
    return (filterNot { it.group == "game" && it.name.lowercase() in names } + games.map { PcApp(it.name, it.id, "game", it.played, game = true) }).sortedBy { it.name.lowercase() }
}

fun shelves(apps: List<PcApp>, favourites: List<String>, open: Set<String?>, columns: Int): List<List<Shelf>> {
    val pinned = favourites.mapNotNull { id -> apps.firstOrNull { it.id == id } }
    val closed = apps.filter { it.group != "game" && it.group != "extra" && it.id !in open && it !in pinned }
    val lines = mutableListOf(emptyList<Shelf>())
    fun put(title: String, apps: List<PcApp>, needed: Int, most: Int) {
        if (apps.isEmpty()) return
        if (minOf(needed, apps.size) > columns - lines.last().sumOf { it.apps.size }) lines += emptyList<Shelf>()
        lines[lines.lastIndex] += Shelf(title, apps.take(if (lines.last().isEmpty()) most else columns - lines.last().sumOf { it.apps.size }))
    }
    put("Favourites", pinned, 0, pinned.size)
    put("Likely next", closed.filter { it.likely > 0 }.sortedByDescending(PcApp::likely).take(LIKELY), 2, LIKELY)
    val offered = lines.flatten().flatMap { it.apps }
    put("Recent", closed.filter { it.used > 0 && it !in offered }.sortedByDescending(PcApp::used), LIKELY, if (columns < 2 * LIKELY) columns * 2 else columns)
    return lines.filter { it.isNotEmpty() }
}

fun OpenWindow.subject(): String {
    val tail = title.split(" - ", " – ", " — ", " | ").last()
    return if (tail != title && (tail.contains(app, ignoreCase = true) || app.contains(tail, ignoreCase = true))) title.dropLast(tail.length + 3) else title
}

fun <T> List<T>.sought(query: String, text: (T) -> String): List<Pair<Int, T>> {
    val words = query.trim().split(' ')
    return mapNotNull { one ->
        val name = text(one)
        when {
            words.any { !name.contains(it, ignoreCase = true) } -> null
            name.startsWith(query.trim(), ignoreCase = true) -> 0
            name.split(' ').any { it.startsWith(words.first(), ignoreCase = true) } -> 1
            else -> 2
        }?.let { it to one }
    }.sortedBy { it.first }
}

fun Slate.prefer(change: Preferences.() -> Preferences) = store.change { it.copy(preferences = it.preferences.change()) }

private val PcApp.start get() = if (game) does("game.launch", "game" to JsonPrimitive(id)) else KeyAction.App(id)

@Composable
private fun PcAppIcon(app: PcApp, size: Dp) = AppIcon(if (app.game) "game" else "app", app.id, Modifier.size(size), LocalSlate.current.store.board.collectAsStateWithLifecycle().value.preferences.colour, app.name)

@Composable
fun ColumnScope.AppsPanel(panels: Panels, goTo: (String) -> Unit) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val focus = LocalFocusManager.current
    val preferences = slate.store.board.collectAsStateWithLifecycle().value.preferences
    val connected = slate.link.state.collectAsStateWithLifecycle().value is LinkState.Connected
    val inFront = panels.front == Panel.APPS
    val list = rememberLazyListState()
    var query by remember { mutableStateOf("") }
    var failed by remember { mutableStateOf<String?>(null) }
    var ready by remember { mutableIntStateOf(0) }
    LaunchedEffect(Unit) { panels.listAtTop = { !list.canScrollBackward } }
    LaunchedEffect(connected, inFront) {
        if (connected && (inFront || panels.apps == null)) try {
            panels.apps = slate.listed<PcApp>("apps")
            failed = null
        } catch (error: ActionFailed) {
            failed = error.message
        }
    }
    LaunchedEffect(panels.apps == null) {
        val known = panels.apps ?: return@LaunchedEffect
        while (ready < known.size) {
            withFrameNanos {}
            ready += ROWS_A_FRAME
        }
        ready = Int.MAX_VALUE
    }
    if (panels.shown == Panel.APPS) Watching(2_000) { listOf(openWindows, games) }
    if (inFront) DisposableEffect(Unit) {
        onDispose {
            query = ""
            list.requestScrollToItem(0)
            focus.clearFocus()
        }
    }
    val open by slate.link.topics.openWindows.value.collectAsStateWithLifecycle()
    val played by slate.link.topics.games.value.collectAsStateWithLifecycle()
    val all = remember(panels.apps, played?.games) { panels.apps.orEmpty().withGames(played?.games.orEmpty()) }
    val apps = remember(all, preferences.hiddenApps) { all.filter { it.id !in preferences.hiddenApps } }
    val windows = open?.windows.orEmpty().filter { it.entry == null || it.entry !in preferences.hiddenApps }
    val games = remember(played, preferences.hiddenApps) {
        played?.games.orEmpty().filter { it.id !in preferences.hiddenApps }.arranged().sortedByDescending { it.id == played?.running?.id }
    }
    val start = { app: PcApp ->
        slate.run(app.start, goTo)
        panels.close()
    }
    val more = { app: PcApp -> sheets.open(PcAppSheet(app) { start(app) }) }
    val front = { window: OpenWindow ->
        slate.act("window.front") { put("window", window.id) }
        panels.close()
    }
    PanelHandle(Modifier.align(Alignment.CenterHorizontally).padding(top = 10.dp))
    BoxWithConstraints(Modifier.weight(1f)) {
        val side = if (maxWidth < 600.dp) 16.dp else 24.dp
        val room = maxWidth - side * 2
        val columns = ((room + SPACE) / (100.dp + SPACE)).toInt().coerceAtLeast(LIKELY)
        val cell = (room - SPACE * (columns - 1)) / columns
        val wide = ((room + SPACE) / (280.dp + SPACE)).toInt().coerceAtLeast(1)
        val covers = ((room + SPACE) / (104.dp + SPACE)).toInt().coerceAtLeast(3)
        Column(Modifier.fillMaxSize()) {
            Row(Modifier.fillMaxWidth().padding(horizontal = side, vertical = 10.dp), Arrangement.spacedBy(SPACE), Alignment.CenterVertically) {
                TextBox(query, "Search the PC and Slate", Modifier.weight(1f), draft = false) {
                    query = it
                    list.requestScrollToItem(0)
                }
                GlyphButton("close", "Close", onClick = panels::close)
            }
            val hits = if (query.isBlank()) emptyList() else found(query, apps, windows, all.filter { it.id in preferences.hiddenApps }, start, more, front, panels, goTo)
            LazyColumn(Modifier.weight(1f).fillMaxWidth().imePadding(), list, PaddingValues(start = side, end = side, bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(SPACE)) {
                item("top") {}
                if (query.isNotBlank()) {
                    if (hits.isEmpty()) item("nothing") { Text("Nothing matches", color = LocalPalette.current.muted) }
                    hits.forEach { (title, found) -> tiles(title, if (hits.size == 1) found else found.take(maxOf(wide * 2, LIKELY)), wide) { hit, modifier -> PanelTile(hit.title, hit.detail, modifier, onHold = hit.hold, onClick = hit.open, icon = hit.icon) } }
                    return@LazyColumn
                }
                val most = if (wide == 1) LIKELY else wide * 2
                val shown = if (windows.size > most) windows.take(most - 1) + null else windows
                tiles("Open now", shown, wide) { window, modifier ->
                    if (window == null) PanelTile("All ${windows.size} windows", "", modifier, icon = { Mark("windows") }) { sheets.open(WindowsSheet()) }
                    else WindowTile(window, open?.monitors ?: 1, modifier, { sheets.open(WindowSheet(window.id, window.app)) }) { front(window) }
                }
                items(shelves(apps, preferences.topApps, windows.mapTo(HashSet()) { it.entry }, columns), { line -> line.joinToString { it.title } }) { line ->
                    Row(horizontalArrangement = Arrangement.spacedBy(SPACE)) {
                        line.forEach { shelf ->
                            Column(verticalArrangement = Arrangement.spacedBy(SPACE)) {
                                Heading(shelf.title)
                                shelf.apps.chunked(columns).forEach { AppRow(it, cell, start, more) }
                            }
                        }
                    }
                }
                if (games.isNotEmpty()) item("Games") {
                    Column(verticalArrangement = Arrangement.spacedBy(SPACE)) {
                        Heading("Games")
                        Row(horizontalArrangement = Arrangement.spacedBy(SPACE)) {
                            val width = (room - SPACE * (covers - 1)) / covers
                            val spot = Modifier.size(width, width * 1.5f)
                            (if (games.size > covers) games.take(covers - 1) else games).forEach { game ->
                                val app = PcApp(game.name, game.id, "game", game = true)
                                key(game.id) { Cover(game, spot, onHold = { more(app) }) { start(app) } }
                            }
                            if (games.size > covers) AllGames(games.size, spot) { sheets.open(GamesSheet("recent", "all")) }
                        }
                    }
                }
                item("All apps") {
                    Column(verticalArrangement = Arrangement.spacedBy(SPACE)) {
                        Heading("All apps")
                        Options(AppGroup.entries, panels.group, AppGroup::title) { panels.group = it }
                    }
                }
                val rows = apps.matching("", panels.group).chunked(columns)
                items(rows.take(ready), { row -> row.first().id }) { AppRow(it, cell, start, more) }
                if (rows.isEmpty()) item("waiting") { Text(failed ?: if (panels.apps == null) "Waiting for the PC" else "Nothing here", color = LocalPalette.current.muted) }
                val hidden = all.filter { it.id in preferences.hiddenApps }
                if (hidden.isNotEmpty() && ready > rows.size) item(HIDDEN) {
                    Column(Modifier.padding(top = 12.dp)) { PanelTile(HIDDEN, amount(hidden.size), Modifier.width((room - SPACE * (wide - 1)) / wide), icon = { Mark("eye") }) { sheets.open(HiddenAppsSheet(all)) } }
                }
            }
        }
    }
}

private fun amount(count: Int) = if (count == 1) "1 app" else "$count apps"

private fun <T> LazyListScope.tiles(title: String, all: List<T>, wide: Int, tile: @Composable (T, Modifier) -> Unit) {
    if (all.isEmpty()) return
    item("$title.") { Heading(title) }
    items(all.chunked(wide)) { row ->
        Row(horizontalArrangement = Arrangement.spacedBy(SPACE)) {
            row.forEach { tile(it, Modifier.weight(1f)) }
            repeat(wide - row.size) { Spacer(Modifier.weight(1f)) }
        }
    }
}

@Composable
private fun AppRow(apps: List<PcApp>, cell: Dp, start: (PcApp) -> Unit, more: (PcApp) -> Unit) = Row(horizontalArrangement = Arrangement.spacedBy(SPACE)) {
    apps.forEach { app ->
        key(app.id) {
            Column(
                Modifier.width(cell).clip(ControlShape).combinedClickable(onClickLabel = tr("Open ${app.name}"), onLongClickLabel = tr("Available actions"), onLongClick = { more(app) }, onClick = rememberPress { start(app) }).padding(vertical = 8.dp, horizontal = 4.dp),
                Arrangement.spacedBy(6.dp),
                Alignment.CenterHorizontally,
            ) {
                PcAppIcon(app, 48.dp)
                Text(AnnotatedString(app.name), style = Type.small.copy(textAlign = TextAlign.Center), maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

@Composable
private fun Mark(icon: String) = Box(Modifier.size(32.dp), Alignment.Center) { Glyph(icon) }

@Composable
private fun PanelTile(
    title: String,
    detail: String,
    modifier: Modifier,
    faded: Boolean = false,
    trailing: @Composable () -> Unit = {},
    icon: @Composable () -> Unit,
    onHold: (() -> Unit)? = null,
    onClick: () -> Unit,
) {
    val palette = LocalPalette.current
    Row(
        modifier.heightIn(min = 56.dp).clip(ControlShape).background(palette.surface).combinedClickable(onLongClick = onHold, onClick = rememberPress(onClick)).padding(start = 12.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        icon()
        Column(Modifier.weight(1f)) {
            Line(title, color = if (faded) palette.muted else palette.ink)
            if (detail.isNotEmpty()) Line(detail, style = Type.small, color = palette.muted)
        }
        trailing()
    }
}

@Composable
private fun WindowTile(window: OpenWindow, screens: Int, modifier: Modifier, more: () -> Unit, front: () -> Unit) {
    val slate = LocalSlate.current
    val (there, expect) = expecting(true, window.id)
    PanelTile(
        window.subject(),
        listOf(window.app.takeIf { it != window.title }.orEmpty(), window.about(screens)).filter(String::isNotEmpty).joinToString(" · "),
        modifier,
        window.minimised || !there,
        { GlyphButton("close", "Close ${window.title}", enabled = there) { expect(false) { slate.perform("window.close") { put("window", window.id) } } } },
        { AppIcon("program", window.app, Modifier.size(32.dp), slate.store.board.collectAsStateWithLifecycle().value.preferences.colour) },
        more,
        front,
    )
}

private class Hit(val title: String, val detail: String, val icon: @Composable () -> Unit, val hold: (() -> Unit)? = null, val open: () -> Unit)

@Composable
private fun found(
    query: String,
    apps: List<PcApp>,
    windows: List<OpenWindow>,
    hidden: List<PcApp>,
    start: (PcApp) -> Unit,
    more: (PcApp) -> Unit,
    front: (OpenWindow) -> Unit,
    panels: Panels,
    goTo: (String) -> Unit,
): List<Pair<String, List<Hit>>> {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val context = LocalContext.current
    val guarded = rememberGuard()
    val board by slate.store.board.collectAsStateWithLifecycle()
    val leave = { then: () -> Unit ->
        then()
        panels.close()
    }
    val launch = { app: PcApp -> Hit(app.name, AppGroup.entries.firstOrNull { it.id == app.group && it >= AppGroup.SYSTEM }?.title.orEmpty(), { PcAppIcon(app, 32.dp) }, { more(app) }) { start(app) } }
    val (games, programs) = apps.partition { it.group == "game" }
    return listOf(
        "Open now" to windows.sought(query) { "${it.title} ${it.app}" }.map { (rank, window) ->
            rank to Hit(window.subject(), window.app.takeIf { it != window.title }.orEmpty(), { AppIcon("program", window.app, Modifier.size(32.dp), board.preferences.colour) }, { sheets.open(WindowSheet(window.id, window.app)) }) { front(window) }
        },
        "Apps" to programs.sortedBy { it.group == "extra" }.sought(query, PcApp::name).map { (rank, app) -> rank to launch(app) },
        "Games" to games.sought(query, PcApp::name).map { (rank, app) -> rank to launch(app) },
        "Pages" to board.pages.sought(query) { tr(it.name) }.map { (rank, page) -> rank to Hit(page.name, "", { Mark(board.glyph(page)) }) { leave { goTo(page.id) } } },
        "Actions" to offeredKeys(600_000).sought(query) { tr(it.label) }.map { (rank, ready) ->
            val run = { leave { slate.run(ready.action, goTo) } }
            val careful = ready.careful && board.preferences.confirmRisky
            rank to Hit(ready.label, ready.group, { Mark(ready.icon) }, run.takeIf { careful }) { if (careful) slate.notify("Hold “${ready.label}” to run it") else run() }
        },
        "Settings" to ((listOf(tr(HIDDEN)).sought(query) { it } + hidden.sought(query, PcApp::name)).take(1).map { (rank, _) -> rank to Hit(HIDDEN, amount(hidden.size), { Mark("eye") }) { sheets.open(HiddenAppsSheet(hidden)) } } +
            settings.filter { context.offers(it) && it.matters(board.preferences) }.sought(query) { tr(it.title) }.map { (rank, setting) -> rank to Hit(setting.title, setting.part.title, { Mark("settings") }) { leave { guarded { sheets.open(SettingsSheet(setting.part.section)) } } } }).sortedBy { it.first },
    ).filter { it.second.isNotEmpty() }.sortedBy { (_, hits) -> hits.first().first }.map { (title, hits) -> title to hits.map { it.second } }
}

private class PcAppSheet(private val app: PcApp, private val start: () -> Unit) : Sheet(app.name) {
    override val topics = listOf("windows")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val preferences = slate.store.board.collectAsStateWithLifecycle().value.preferences
        val open by slate.link.topics.openWindows.value.collectAsStateWithLifecycle()
        val favourite = app.id in preferences.topApps
        PcAppIcon(app, 72.dp)
        TextButton(if (app.game) "Play" else "Open", Modifier.fillMaxWidth(), if (app.game) "play" else "forward", strong = true) {
            sheets.close()
            start()
        }
        open?.windows.orEmpty().filter { it.entry == app.id }.forEach { window ->
            WindowRow(window, window.about(open?.monitors ?: 1), { sheets.open(WindowSheet(window.id, window.app)) }) { Glyph("more", tint = LocalPalette.current.faint) }
        }
        TextButton(if (favourite) "Remove from favourites" else "Add to favourites", Modifier.fillMaxWidth(), "star") { slate.prefer { copy(topApps = if (favourite) topApps - app.id else topApps + app.id) } }
        if (app.game) TextButton("About game", Modifier.fillMaxWidth(), "info") { sheets.open(GameSheet(app.id, app.name)) }
        TextButton("Hide from panel", Modifier.fillMaxWidth(), "eye") {
            sheets.close()
            if (slate.prefer { copy(topApps = topApps - app.id, hiddenApps = hiddenApps - app.id + app.id) }) slate.notify("${app.name} is hidden. Find it under Hidden apps", true)
        }
    }
}

private class HiddenAppsSheet(private val known: List<PcApp>) : Sheet(HIDDEN) {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val hidden = slate.store.board.collectAsStateWithLifecycle().value.preferences.hiddenApps
        val apps = known.filter { it.id in hidden }
        if (apps.isEmpty()) Text("Nothing is hidden. Hold an app to hide it.", color = LocalPalette.current.muted)
        apps.forEach { app ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
                PcAppIcon(app, 32.dp)
                Line(app.name, Modifier.weight(1f))
                TextButton("Show again") { slate.prefer { copy(hiddenApps = hiddenApps - app.id) } }
            }
        }
    }
}
