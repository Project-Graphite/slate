package com.projectgraphite.slate.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Pace
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.arrange
import com.projectgraphite.slate.board.glance
import com.projectgraphite.slate.board.plan
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.widgets.Widget
import com.projectgraphite.slate.widgets.allBatteries
import com.projectgraphite.slate.link.isLow
import com.projectgraphite.slate.link.title
import com.projectgraphite.slate.widgets.glyph
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

val GAP = 10.dp
private val onTablet = setOf(Kind.CLOCK, Kind.WORLD_CLOCK, Kind.CALENDAR, Kind.AGENDA, Kind.TIMER, Kind.NOTE, Kind.BATTERIES)
val drift = listOf(0 to 0, 2 to 0, 2 to 2, 0 to 2, -2 to 2, -2 to 0, -2 to -2, 0 to -2)

@Composable
fun Root(board: Board, power: Power, dimmed: Boolean, onRest: () -> Unit) {
    val state by LocalSlate.current.link.state.collectAsStateWithLifecycle()
    Box(Modifier.fillMaxSize().background(LocalPalette.current.background).windowInsetsPadding(WindowInsets.displayCutout)) {
        if (state is LinkState.Unpaired) PairScreen() else BoardScreen(board, state, power, dimmed, onRest)
        ReminderBanner()
    }
}

@Composable
private fun BoardScreen(board: Board, state: LinkState, power: Power, dimmed: Boolean, onRest: () -> Unit) {
    val slate = LocalSlate.current
    val scope = rememberCoroutineScope()
    val pager = rememberPagerState { board.pages.size }
    var editing by rememberSaveable { mutableStateOf(false) }
    var sheet by remember { mutableStateOf<Sheet?>(null) }
    val aod = dimmed && board.preferences.aod && sheet == null && !editing
    val slow = dimmed || when (board.preferences.pace) {
        Pace.AUTO -> !power.plugged
        Pace.FAST -> false
        Pace.SAVER -> true
    }
    val watched by remember(board.pages, slow, aod) {
        derivedStateOf {
            if (aod) slate.link.topics.glance()
            else setOf(pager.currentPage, pager.targetPage).mapNotNull(board.pages::getOrNull).flatMap { it.tiles }.let { slate.link.topics.plan(it, slow) }
        }
    }
    LaunchedEffect(watched) { slate.link.watch(mapOf(slate.link.topics.calendar.key to 300_000) + watched) }
    val goTo = { id: String ->
        val index = slate.store.board.value.pages.indexOfFirst { it.id == id }
        if (index >= 0) scope.launch {
            snapshotFlow { pager.pageCount }.first { it > index }
            if (editing) pager.scrollToPage(index) else pager.animateScrollToPage(index, animationSpec = tween(200))
        }
        Unit
    }
    val shift = drift[(rememberTick(60_000) / 60_000 % drift.size).toInt()]

    if (aod) return AlwaysOnDisplay(board.preferences, state is LinkState.Connected, power, shift)
    CompositionLocalProvider(LocalOpenSheet provides { sheet = it }) {
        Column(Modifier.fillMaxSize().offset(shift.first.dp, shift.second.dp).padding(start = 14.dp, end = 14.dp, top = 14.dp, bottom = 4.dp)) {
            Box(Modifier.weight(1f)) {
                val page = board.pages[pager.currentPage.coerceAtMost(board.pages.lastIndex)]
                if (editing) PageEditor(page)
                else HorizontalPager(pager, Modifier.fillMaxSize(), pageSpacing = 28.dp, beyondViewportPageCount = 1, key = { board.pages.getOrNull(it)?.id ?: it }) { index ->
                    board.pages.getOrNull(index)?.let { PageView(it, board.preferences, power, state is LinkState.Away, goTo) }
                }
            }
            if (editing) EditBar(board, pager.currentPage, goTo) { editing = false }
            else BottomBar(board, pager.targetPage, state, power, goTo, onRest) { editing = true }
        }
        sheet?.let { SheetContent(it, board, pager.currentPage, goTo) { sheet = null } }
        Notice(Modifier.fillMaxSize())
    }
}

@Composable
private fun PageView(page: Page, preferences: Preferences, power: Power, away: Boolean, goTo: (String) -> Unit) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val arrangement = remember(page, maxWidth > maxHeight) { page.arrange(maxHeight > maxWidth) }
    val cellWidth = (maxWidth + GAP) / arrangement.columns
    val cellHeight = maxOf((maxHeight + GAP) / arrangement.rows, 76.dp.takeIf { maxHeight > maxWidth } ?: 0.dp)
    Box(Modifier.fillMaxSize().then(if (cellHeight * arrangement.rows > maxHeight + GAP) Modifier.verticalScroll(rememberScrollState()) else Modifier)) {
        Box(Modifier.fillMaxWidth().height(cellHeight * arrangement.rows - GAP)) {
            arrangement.tiles.forEach { (tile, x, y, w, h) ->
                key(tile.id) {
                    Box(Modifier.cell(x, y, w, h, cellWidth, cellHeight).alpha(if (away && tile.kind !in onTablet) 0.4f else 1f)) { Widget(tile, preferences, power, goTo) }
                }
            }
        }
    }
}

fun Modifier.cell(x: Int, y: Int, w: Int, h: Int, cellWidth: Dp, cellHeight: Dp) =
    offset(cellWidth * x, cellHeight * y).size(cellWidth * w - GAP, cellHeight * h - GAP)

@Composable
private fun BottomBar(board: Board, current: Int, state: LinkState, power: Power, goTo: (String) -> Unit, onRest: () -> Unit, onEdit: () -> Unit) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val open = LocalOpenSheet.current
    val batteries by slate.link.topics.batteries.value.collectAsStateWithLifecycle()
    Row(Modifier.fillMaxWidth().height(52.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
        PageTabs(board, current, goTo, Modifier.weight(1f))
        allBatteries(batteries, power).filter { it.isLow(board.preferences.lowBattery) }.take(2).forEach {
            Row(
                Modifier.clip(ControlShape).clickable { board.pages.firstOrNull { page -> page.tiles.any { tile -> tile.kind == Kind.BATTERIES } }?.let { page -> goTo(page.id) } }.padding(10.dp),
                Arrangement.spacedBy(6.dp),
                Alignment.CenterVertically,
            ) {
                Glyph(it.glyph, tint = palette.danger, size = 18.dp, description = "${it.title} battery is low")
                Line("${it.level}%", style = Type.label, color = palette.danger)
            }
        }
        when (state) {
            is LinkState.Away -> TextButton("${state.pc} is away. Try again", onClick = slate.link::retry)
            is LinkState.Connecting -> Line("Connecting to ${state.pc}", style = Type.label, color = palette.muted)
            else -> Unit
        }
        GlyphButton("moon", "Always-on display", onClick = onRest)
        GlyphButton("edit", "Edit this page", onClick = onEdit)
        GlyphButton("settings", "Settings") { open(Sheet.Settings) }
    }
}

@Composable
fun PageTabs(board: Board, current: Int, goTo: (String) -> Unit, modifier: Modifier) = Row(modifier.horizontalScroll(rememberScrollState())) {
    val palette = LocalPalette.current
    board.pages.forEachIndexed { index, page ->
        Box(Modifier.height(48.dp).clip(ControlShape).clickable(role = Role.Tab) { goTo(page.id) }.padding(horizontal = 14.dp), Alignment.Center) {
            Line(page.name, style = Type.label, color = if (index == current) palette.ink else palette.muted)
        }
    }
}

@Composable
private fun Notice(modifier: Modifier) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val notice by slate.notice.collectAsStateWithLifecycle()
    var last by remember { mutableStateOf("") }
    LaunchedEffect(notice) {
        last = notice ?: return@LaunchedEffect
        delay(3_500)
        slate.notify(null)
    }
    Box(modifier.padding(bottom = 72.dp), Alignment.BottomCenter) {
        AnimatedVisibility(notice != null, enter = fadeIn(tween(150)), exit = fadeOut(tween(150))) {
            Box(Modifier.clip(ControlShape).background(palette.ink).padding(horizontal = 20.dp, vertical = 12.dp)) { Line(notice ?: last, style = Type.strong, color = palette.onInk) }
        }
    }
}
