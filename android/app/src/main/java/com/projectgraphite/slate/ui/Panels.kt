package com.projectgraphite.slate.ui

import android.app.Activity
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.input.pointer.util.addPointerInputChange
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.PcApp
import com.projectgraphite.slate.widgets.TabletApp
import com.projectgraphite.slate.widgets.TabletAppIcon
import com.projectgraphite.slate.widgets.installedApps
import com.projectgraphite.slate.widgets.run
import com.projectgraphite.slate.widgets.visit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.math.abs

val EDGE = 24.dp
private val CLOSING_BAND = 96.dp

enum class Panel(val way: Int) { PAGE(1), APPS(-1) }

class Panels(private val scope: CoroutineScope) {
    var shown by mutableStateOf<Panel?>(null)
        private set
    var pulled by mutableFloatStateOf(0f)
        private set
    var corner = Offset.Zero
    var dock = Rect.Zero
    var listAtTop = { true }
    var pcApps by mutableStateOf<List<PcApp>?>(null)
    var deviceApps by mutableStateOf<List<TabletApp>?>(null)
    private var moving: Job? = null

    fun open(panel: Panel) {
        shown = panel
        settle(true)
    }

    fun close() = settle(false)

    fun pull(panel: Panel, by: Float) {
        moving?.cancel()
        shown = panel
        pulled = (pulled + by).coerceIn(0f, 1f)
    }

    fun settle(open: Boolean, speed: Float = 0f) {
        moving?.cancel()
        if (shown == null) return
        moving = scope.launch {
            animate(pulled, if (open) 1f else 0f, speed, spring(stiffness = Spring.StiffnessMediumLow)) { value, _ -> pulled = value.coerceIn(0f, 1f) }
            if (!open) shown = null
        }
    }
}

fun Modifier.panelSwipes(panels: Panels, enabled: Boolean, top: Dp, onEdge: () -> Unit) = pointerInput(panels, enabled, top, onEdge) {
    val edge = EDGE.toPx()
    awaitEachGesture {
        val first = awaitFirstDown(requireUnconsumed = false, PointerEventPass.Initial)
        val from = first.position
        val open = panels.shown
        val panel = when {
            !enabled -> null
            open == Panel.PAGE -> open.takeIf { from.y > size.height - CLOSING_BAND.toPx() }
            open == Panel.APPS -> open.takeIf { from.y < CLOSING_BAND.toPx() || panels.listAtTop() }
            from.y < top.toPx() -> Panel.PAGE
            from.y > size.height - edge || panels.dock.contains(from + panels.corner) -> Panel.APPS
            else -> null
        }
        val atEdge = from.y < edge || from.y > size.height - edge
        val speed = VelocityTracker()
        var wanted = panel
        var claimed = false
        var hushed = false
        var last = from.y
        while (wanted != null || atEdge) {
            val change = awaitPointerEvent(PointerEventPass.Initial).changes.firstOrNull { it.id == first.id } ?: break
            val moved = change.position - from
            if (atEdge && !hushed && abs(moved.y) > 2 * edge) {
                hushed = true
                onEdge()
            }
            if (wanted != null && !claimed && moved.getDistance() > viewConfiguration.touchSlop) {
                claimed = abs(moved.y) > abs(moved.x) && (moved.y > 0) == (wanted.way > 0 == (open == null))
                if (!claimed) wanted = null
                last = change.position.y
            }
            if (claimed && wanted != null) {
                speed.addPointerInputChange(change)
                panels.pull(wanted, (change.position.y - last) / size.height * wanted.way)
                last = change.position.y
                change.consume()
            }
            if (!change.pressed) break
        }
        if (claimed && panel != null) {
            val pace = speed.calculateVelocity().y / size.height * panel.way
            panels.settle(if (abs(pace) > 0.6f) pace > 0 else panels.pulled > if (open == null) 0.25f else 0.75f, pace)
        }
        if (atEdge) onEdge()
    }
}

@Composable
fun PulledPanel(panels: Panels, panel: Panel, content: @Composable ColumnScope.() -> Unit) {
    BackHandler(onBack = panels::close)
    Box(Modifier.fillMaxSize().drawBehind { drawRect(Color.Black, alpha = 0.6f * panels.pulled) })
    Column(
        Modifier.fillMaxSize().graphicsLayer { translationY = (panels.pulled - 1f) * size.height * panel.way }.background(LocalPalette.current.background).pointerInput(Unit) {},
        content = content,
    )
}

@Composable
fun PanelHandle(modifier: Modifier = Modifier) = Box(modifier.size(44.dp, 4.dp).background(LocalPalette.current.faint, CircleShape))

private class AppEntry(val id: String, val name: String, val open: () -> Unit, val icon: @Composable (Modifier) -> Unit)

@Composable
fun ColumnScope.AppsPanel(panels: Panels, goTo: (String) -> Unit) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val activity = LocalContext.current as Activity
    val preferences = slate.store.board.collectAsStateWithLifecycle().value.preferences
    val connected = slate.link.state.collectAsStateWithLifecycle().value is LinkState.Connected
    val grid = rememberLazyGridState()
    var query by remember { mutableStateOf("") }
    var failed by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) {
        panels.listAtTop = { !grid.canScrollBackward }
        panels.deviceApps = withContext(Dispatchers.IO) { activity.installedApps() }
    }
    LaunchedEffect(connected) {
        if (connected) try {
            panels.pcApps = slate.listed<PcApp>("apps")
            failed = null
        } catch (error: ActionFailed) {
            failed = error.message
        }
    }
    val pc = panels.pcApps.orEmpty().map { app ->
        AppEntry("pc:${app.id}", app.name, {
            slate.run(KeyAction.App(app.id), goTo)
            panels.close()
        }) { AppIcon("app", app.id, it, preferences.colour) { Glyph("windows", it, palette.muted) } }
    }
    val device = panels.deviceApps.orEmpty().map { app ->
        AppEntry("device:${app.id}", app.name, {
            slate.visit(activity, app)
            panels.close()
        }) { TabletAppIcon(app, preferences.colour, it) }
    }
    val matching = { all: List<AppEntry> -> all.filter { it.name.contains(query.trim(), ignoreCase = true) } }
    val top = if (query.isBlank()) preferences.topApps.mapNotNull { id -> (pc + device).firstOrNull { it.id == id } } else emptyList()
    val star = { app: AppEntry ->
        slate.store.change { known -> known.copy(preferences = known.preferences.run { copy(topApps = if (app.id in topApps) topApps - app.id else topApps + app.id) }) }
        Unit
    }
    PanelHandle(Modifier.align(Alignment.CenterHorizontally).padding(top = 10.dp))
    Row(Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 10.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        TextBox(query, "Search apps on the PC and on this device", Modifier.weight(1f), draft = false) { query = it }
        GlyphButton("close", "Close", onClick = panels::close)
    }
    LazyVerticalGrid(
        GridCells.Adaptive(112.dp), Modifier.weight(1f).fillMaxWidth().imePadding(), grid,
        PaddingValues(start = 24.dp, end = 24.dp, bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        section("Favourites", top, if (preferences.topApps.isEmpty() && query.isBlank()) "Hold an app to keep it here" else null, star)
        section("On the PC", matching(pc), failed ?: "Waiting for the PC".takeIf { panels.pcApps == null }, star)
        section("On this device", matching(device), null, star)
    }
}

private fun LazyGridScope.section(title: String, apps: List<AppEntry>, note: String?, star: (AppEntry) -> Unit) {
    if (apps.isEmpty() && note == null) return
    item(title, { GridItemSpan(maxLineSpan) }) {
        Column {
            Heading(title)
            if (note != null) Text(note, Modifier.padding(top = 6.dp), LocalPalette.current.muted)
        }
    }
    items(apps, { "$title ${it.id}" }) { app ->
        Column(
            Modifier.clip(ControlShape).combinedClickable(onClickLabel = tr("Open ${app.name}"), onLongClickLabel = tr("Favourite"), onLongClick = { star(app) }, onClick = rememberPress(app.open)).padding(8.dp).fillMaxWidth(),
            Arrangement.spacedBy(8.dp),
            Alignment.CenterHorizontally,
        ) {
            app.icon(Modifier.size(48.dp))
            Text(AnnotatedString(app.name), style = Type.small.copy(textAlign = TextAlign.Center), maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
    }
}
