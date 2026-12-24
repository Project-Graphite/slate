package com.projectgraphite.slate.widgets

import androidx.compose.runtime.key
import com.projectgraphite.slate.board.get
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.CircleShape
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.graphics.drawable.toBitmap
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.APP_CONFIRM
import com.projectgraphite.slate.board.APP_NAMES
import com.projectgraphite.slate.board.PAGE_LABELS
import com.projectgraphite.slate.board.PAGE_ONLY
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.STACK_DOTS
import com.projectgraphite.slate.board.STACK_ORDER
import com.projectgraphite.slate.board.STACK_TURN
import com.projectgraphite.slate.board.TITLE_ALIGN
import com.projectgraphite.slate.board.TITLE_SIZE
import com.projectgraphite.slate.board.TITLE_WORDS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.shownInStacks
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.board.visible
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.tools.StackSignals
import com.projectgraphite.slate.ui.clocks
import com.projectgraphite.slate.tools.mattering
import com.projectgraphite.slate.ui.AppsSheet
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ComputersSheet
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalGoTo
import com.projectgraphite.slate.ui.VisitSheet
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalShown
import com.projectgraphite.slate.ui.LocalTile
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.glyph
import com.projectgraphite.slate.ui.pictureFilter
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import java.util.concurrent.ConcurrentHashMap

@Composable
fun TitleWidget(tile: Tile) {
    CompositionLocalProvider(LocalTile provides tile.copy(name = "")) {
        Card(padding = 8.dp) {
            val align = tile[TITLE_ALIGN]
            Box(Modifier.fillMaxSize(), if (align == "center") Alignment.Center else if (align == "end") Alignment.CenterEnd else Alignment.CenterStart) {
                Line(tile[TITLE_WORDS].ifEmpty { tile.name.ifEmpty { "Title" } }, style = Type.title.copy(fontSize = tile[TITLE_SIZE].toInt().sp, lineHeight = (tile[TITLE_SIZE].toInt() + 6).sp))
            }
        }
    }
}

@Composable
private fun stackSignals(tile: Tile): StackSignals {
    if (tile[STACK_ORDER] != "important") return StackSignals()
    val slate = LocalSlate.current
    val board by slate.store.board.collectAsStateWithLifecycle()
    val agents by slate.link.topics.agents.value.collectAsStateWithLifecycle()
    val media by slate.link.topics.media.value.collectAsStateWithLifecycle()
    val github by slate.link.topics.github.value.collectAsStateWithLifecycle()
    val batteries by slate.link.topics.batteries.value.collectAsStateWithLifecycle()
    val events = rememberAgenda()
    val now = rememberNowAt(30_000)
    return StackSignals(
        waiting = agents?.let { known -> known.requests.isNotEmpty() || known.sessions.any { it.state.startsWith("needs_") } } == true,
        eventSoon = events.any { !it.task && !it.allDay && it.starts < now.plusMinutes(15) && it.ends > now },
        timing = clocks()?.timing == true,
        playing = media?.playing == true,
        failing = github?.mine?.any { it.checks == "failing" } == true,
        batteryLow = batteries?.any { !it.hidden && !it.away && it.level <= (it.warn ?: board.preferences.lowBattery) && it.charging != true } == true,
    )
}

@Composable
fun StackWidget(tile: Tile, preferences: Preferences, tablet: Power) {
    if (tile.stack.isEmpty()) return Card(title = "Stack") { Hint("Add widgets to this stack in edit mode") }
    val palette = LocalPalette.current
    val shown = LocalShown.current
    val child = tile.visible()
    val index = tile.stack.indexOfFirst { it.id == child.id }
    val step = { by: Int -> shownInStacks[tile.id] = tile.stack[Math.floorMod(index + by, tile.stack.size)].id }
    val current by rememberUpdatedState(step)
    val important = mattering(tile.stack.map { it.kind }, stackSignals(tile))?.let { tile.stack[it].id }
    LaunchedEffect(important) { if (important != null) shownInStacks[tile.id] = important }
    val every = tile[STACK_TURN].toLong()
    LaunchedEffect(tile.id, child.id, every, shown, important) {
        if (every == 0L || !shown || important != null || tile.stack.size < 2) return@LaunchedEffect
        delay(every * 1_000)
        current(1)
    }
    Column(
        Modifier.fillMaxSize().pointerInput(tile.id) {
            var dragged = 0f
            detectVerticalDragGestures(onDragStart = { dragged = 0f }, onDragEnd = { if (kotlin.math.abs(dragged) > 32.dp.toPx()) current(if (dragged < 0) 1 else -1) }) { change, amount ->
                change.consume()
                dragged += amount
            }
        },
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(Modifier.weight(1f).fillMaxWidth()) { key(child.id) { Widget(child.copy(x = tile.x, y = tile.y, w = tile.w, h = tile.h), preferences, tablet) } }
        if (tile.shows(STACK_DOTS) && tile.stack.size > 1) Row(Modifier.padding(top = 4.dp), Arrangement.spacedBy(6.dp)) {
            repeat(tile.stack.size) { Box(Modifier.size(5.dp).background(if (it == index) palette.accent else palette.faint, CircleShape)) }
        }
    }
}

@Composable
fun PagesWidget(tile: Tile) {
    val board by LocalSlate.current.store.board.collectAsStateWithLifecycle()
    val palette = LocalPalette.current
    val goTo = LocalGoTo.current
    val here = board.pages.firstOrNull { page -> page.tiles.any { known -> known.withStacked.any { it.id == tile.id } } }?.id
    val only = tile[PAGE_ONLY].split(',').map { it.trim().lowercase() }.filter(String::isNotEmpty)
    val pages = board.pages.filter { only.isEmpty() || it.name.lowercase() in only }
    val labels = tile[PAGE_LABELS]
    Card(padding = 6.dp) {
        if (pages.isEmpty()) return@Card Hint("No page has those names")
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val columns = (maxWidth / 104.dp).toInt().coerceIn(1, pages.size)
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(6.dp)) {
                pages.chunked(columns).forEach { row ->
                    Row(Modifier.fillMaxWidth().weight(1f), Arrangement.spacedBy(6.dp)) {
                        row.forEach { page ->
                            val lit = page.id == here
                            val ink = if (lit) palette.onInk else palette.ink
                            Row(
                                Modifier.weight(1f).fillMaxHeight().clip(ControlShape).background(if (lit) palette.accent else palette.raised)
                                    .clickable(onClickLabel = page.name, onClick = rememberPress { goTo(page.id) }).padding(horizontal = 6.dp),
                                Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
                                Alignment.CenterVertically,
                            ) {
                                if (labels != "names") Glyph(board.glyph(page), tint = ink, size = 20.dp, description = page.name)
                                if (labels != "icons") Text(page.name, color = ink, style = Type.label, maxLines = 2, textAlign = TextAlign.Center)
                            }
                        }
                        repeat(columns - row.size) { Box(Modifier.weight(1f)) }
                    }
                }
            }
        }
    }
}

const val FAVOURITES = "favourites"

data class TabletApp(val name: String, val id: String)

private val appPictures = ConcurrentHashMap<String, ImageBitmap>()

fun Context.installedApps(): List<TabletApp> = packageManager.queryIntentActivities(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), 0)
    .map { TabletApp(it.loadLabel(packageManager).toString(), it.activityInfo.packageName) }
    .filter { it.id != packageName }
    .distinctBy { it.id }
    .sortedBy { it.name.lowercase() }

fun Tile.favourites() = options[FAVOURITES].orEmpty().split(',').filter(String::isNotEmpty)

fun launchRefusal(locked: Boolean, app: String) = if (locked) "This device is locked to Slate. Turn off Lock to Slate in Settings to open $app" else null

fun Slate.openApp(context: Context, app: TabletApp) {
    launchRefusal(store.board.value.preferences.kiosk, app.name)?.let { return notify(it, false) }
    launch(context, app)
}

fun Slate.visit(activity: Activity, app: TabletApp) {
    if (store.board.value.preferences.kiosk && kiosk.hasPin) sheets.open(VisitSheet { leaveFor(activity, app) }) else leaveFor(activity, app)
}

private fun Slate.leaveFor(activity: Activity, app: TabletApp) {
    kiosk.leave(activity)
    if (!launch(activity, app)) kiosk.visiting = false
}

private fun Slate.launch(context: Context, app: TabletApp): Boolean {
    val problem = try {
        val start = context.packageManager.getLaunchIntentForPackage(app.id)
        if (start != null) context.startActivity(start.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        if (start == null) "${app.name} is not installed any more" else null
    } catch (_: ActivityNotFoundException) {
        "${app.name} could not be opened"
    } catch (_: SecurityException) {
        "Android does not let Slate open ${app.name}"
    }
    if (problem != null) notify(problem, false)
    return problem == null
}

@Composable
fun TabletAppIcon(app: TabletApp, colour: Boolean, modifier: Modifier) {
    val context = LocalContext.current
    val picture by produceState(appPictures[app.id], app.id) {
        if (value == null) value = withContext(Dispatchers.IO) {
            try {
                context.packageManager.getApplicationIcon(app.id).toBitmap(96, 96).asImageBitmap().also { appPictures[app.id] = it }
            } catch (_: android.content.pm.PackageManager.NameNotFoundException) {
                null
            }
        }
    }
    picture?.let { Image(it, null, modifier, colorFilter = pictureFilter(colour)) } ?: Glyph("phone", modifier)
}

@Composable
fun TabletAppsWidget(tile: Tile, colour: Boolean) {
    val slate = LocalSlate.current
    val context = LocalContext.current
    val board by slate.store.board.collectAsStateWithLifecycle()
    val minute = rememberTick(600_000)
    val apps by produceState<List<TabletApp>?>(null, minute) { value = withContext(Dispatchers.IO) { context.installedApps() } }
    var armed by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(armed) {
        delay(4_000)
        armed = null
    }
    Card(title = "Apps", detail = AppsSheet(tile.id, colour)) {
        if (board.preferences.kiosk) return@Card Hint("Locked to Slate. Other apps open after you turn that off in Settings")
        val all = apps ?: return@Card Hint("Reading the apps")
        val favourites = tile.favourites()
        val shown = if (favourites.isEmpty()) all else favourites.mapNotNull { id -> all.firstOrNull { it.id == id } }
        LazyVerticalGrid(GridCells.Adaptive(if (tile.shows(APP_NAMES)) 76.dp else 56.dp), Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            items(shown, { it.id }) { app ->
                Column(
                    Modifier.clip(ControlShape).clickable(onClickLabel = app.name, onClick = rememberPress {
                        if (tile[APP_CONFIRM] == "two" && armed != app.id) armed = app.id else slate.openApp(context, app)
                    }).padding(6.dp),
                    Arrangement.spacedBy(4.dp),
                    Alignment.CenterHorizontally,
                ) {
                    TabletAppIcon(app, colour, Modifier.size(40.dp))
                    if (tile.shows(APP_NAMES) || armed == app.id) Line(if (armed == app.id) "Tap again" else app.name, style = Type.small)
                }
            }
        }
    }
}

@Composable
fun ComputersWidget() {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val state by slate.link.state.collectAsStateWithLifecycle()
    val paired = remember(state) { slate.link.trust.paired() }
    Card(title = "Computers", detail = ComputersSheet()) {
        LazyVerticalGrid(GridCells.Adaptive(132.dp), Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            items(paired.all, { it.fingerprint }) { pc ->
                val active = pc.fingerprint == paired.current?.fingerprint
                TextButton(
                    pc.name,
                    Modifier.fillMaxWidth(),
                    if (!active) "monitor" else if (state is LinkState.Connected) "check" else "refresh",
                    strong = active,
                ) { if (!active) slate.link.switchTo(pc.fingerprint) }
            }
            if (paired.all.isEmpty()) item { Line("No PC is paired", color = palette.muted) }
        }
    }
}
