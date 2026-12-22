package com.projectgraphite.slate.ui

import com.projectgraphite.slate.widgets.WebEvents
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.LongText
import com.projectgraphite.slate.board.Results
import com.projectgraphite.slate.board.Pace
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.always
import com.projectgraphite.slate.board.arrange
import com.projectgraphite.slate.board.glance
import com.projectgraphite.slate.board.plan
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.widgets.PowerBubble
import com.projectgraphite.slate.widgets.Widget
import com.projectgraphite.slate.widgets.allBatteries
import com.projectgraphite.slate.link.isLow
import com.projectgraphite.slate.widgets.glyph
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

val GAP @Composable get() = LocalGap.current
private val onTablet = setOf(
    Kind.CLOCK, Kind.WORLD_CLOCK, Kind.CALENDAR, Kind.AGENDA, Kind.TIMER, Kind.NOTE, Kind.BATTERIES, Kind.DIAL, Kind.WORDS, Kind.PROGRESS, Kind.NEXT_UP, Kind.PRAYER, Kind.MOON,
    Kind.FOCUS, Kind.WATER, Kind.COUNTER, Kind.BREATHE, Kind.QUOTE, Kind.PET, Kind.TITLE, Kind.STACK, Kind.PAGES, Kind.TABLET_APPS, Kind.COMPUTERS,
)
val drift = listOf(0 to 0, 2 to 0, 2 to 2, 0 to 2, -2 to 2, -2 to 0, -2 to -2, 0 to -2)

@Composable
fun Root(board: Board, power: Power, dimmed: Boolean, onRest: () -> Unit) {
    val state by LocalSlate.current.link.state.collectAsStateWithLifecycle()
    val adding by LocalSlate.current.link.adding.collectAsStateWithLifecycle()
    Box(Modifier.fillMaxSize().background(LocalPalette.current.background).windowInsetsPadding(WindowInsets.displayCutout)) {
        if (state is LinkState.Unpaired || adding) PairScreen() else BoardScreen(board, state, power, dimmed, onRest)
        ReminderBanner()
    }
}

@Composable
private fun BoardScreen(board: Board, state: LinkState, power: Power, dimmed: Boolean, onRest: () -> Unit) {
    val slate = LocalSlate.current
    val scope = rememberCoroutineScope()
    val pager = rememberPagerState { board.pages.size }
    var editing by rememberSaveable { mutableStateOf(false) }
    val sheets = slate.sheets
    val sharing by slate.link.sharing.collectAsStateWithLifecycle()
    val desk = remember { Desk() }
    val aod = dimmed && board.preferences.aod && sheets.stack.isEmpty() && !editing && !sharing
    val slow = dimmed || when (board.preferences.pace) {
        Pace.AUTO -> !power.plugged
        Pace.FAST -> false
        Pace.SAVER -> true
    }
    val watched by remember(board.pages, board.tools.rules, slow, aod) {
        derivedStateOf {
            if (aod) slate.link.topics.glance() + (slate.link.topics.approvals.key to 3_000)
            else setOf(pager.currentPage, pager.targetPage).mapNotNull(board.pages::getOrNull).flatMap { it.tiles }.let { slate.link.topics.plan(it, slow, sheets.stack.flatMap(Sheet::topics)) + slate.link.topics.always(board.tools) }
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

    DeskShare(desk, board, board.pages[pager.currentPage.coerceAtMost(board.pages.lastIndex)].id, goTo)
    WebEvents(board.pages, board.pages[pager.currentPage.coerceAtMost(board.pages.lastIndex)].id, goTo)
    if (aod) return AlwaysOnDisplay(board.preferences, state is LinkState.Connected, power, shift)
    val turns = when (board.preferences.longText) {
        LongText.SCROLL -> if (slow) 1 else Int.MAX_VALUE
        LongText.ONCE -> 1
        LongText.CUT -> 0
    }
    CompositionLocalProvider(LocalSheets provides sheets, LocalGoTo provides goTo) {
        RuleDriver(board, board.pages[pager.currentPage.coerceAtMost(board.pages.lastIndex)].id, editing, goTo)
        Column(Modifier.fillMaxSize().offset(shift.first.dp, shift.second.dp).padding(start = 14.dp, end = 14.dp, top = 14.dp)) {
            SoundSigns()
            Box(Modifier.weight(1f).then(desk.tracked)) {
                val page = board.pages[pager.currentPage.coerceAtMost(board.pages.lastIndex)]
                if (editing) PageEditor(page)
                else HorizontalPager(
                    pager,
                    Modifier.fillMaxSize(),
                    pageSpacing = 28.dp,
                    beyondViewportPageCount = 1,
                    userScrollEnabled = board.preferences.swipes,
                    key = { board.pages.getOrNull(it)?.id ?: it },
                ) { index ->
                    CompositionLocalProvider(LocalTurns provides if (index == pager.settledPage && sheets.stack.isEmpty()) turns else 0, LocalShown provides (index == pager.settledPage && sheets.stack.isEmpty())) {
                        board.pages.getOrNull(index)?.let { PageView(it, board.preferences, power, state is LinkState.Away) }
                    }
                }
            }
            if (editing) EditBar(board, pager.currentPage, goTo) { editing = false }
            else DockBar(board, pager.targetPage, goTo) { DockTools(board, state, power, goTo, onRest) { editing = true } }
        }
        CompositionLocalProvider(LocalTurns provides turns) { SheetStack() }
        Notice(board.preferences)
        RuleDim()
    }
}

@Composable
private fun PageView(page: Page, preferences: Preferences, power: Power, away: Boolean) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val arrangement = remember(page, maxWidth > maxHeight) { page.arrange(maxHeight > maxWidth) }
    val cellWidth = (maxWidth + GAP) / arrangement.columns
    val cellHeight = maxOf((maxHeight + GAP) / arrangement.rows, 76.dp.takeIf { maxHeight > maxWidth } ?: 0.dp)
    Box(Modifier.fillMaxSize().then(if (cellHeight * arrangement.rows > maxHeight + GAP) Modifier.verticalScroll(rememberScrollState()) else Modifier)) {
        Box(Modifier.fillMaxWidth().height(cellHeight * arrangement.rows - GAP)) {
            arrangement.tiles.forEach { (tile, x, y, w, h) ->
                key(tile.id) {
                    Box(Modifier.cell(x, y, w, h, cellWidth, cellHeight).alpha(if (away && tile.kind !in onTablet) 0.4f else 1f)) { Widget(tile, preferences, power) }
                }
            }
        }
    }
}

@Composable
fun Modifier.cell(x: Int, y: Int, w: Int, h: Int, cellWidth: Dp, cellHeight: Dp) =
    offset(cellWidth * x, cellHeight * y).size(cellWidth * w - GAP, cellHeight * h - GAP)

@Composable
private fun DockTools(board: Board, state: LinkState, power: Power, goTo: (String) -> Unit, onRest: () -> Unit, onEdit: () -> Unit) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val sheets = LocalSheets.current
    val batteries by slate.link.topics.batteries.value.collectAsStateWithLifecycle()
    allBatteries(batteries, power).filter { it.isLow(board.preferences.lowBattery) }.take(2).forEach { battery ->
        Bubble("${battery.level}%", battery.glyph, named = true, tint = palette.danger) {
            board.pages.firstOrNull { page -> page.tiles.any { it.kind == Kind.BATTERIES } }?.let { goTo(it.id) }
        }
    }
    when (state) {
        is LinkState.Away -> {
            Bubble("${state.pc} is away", "refresh", named = true, tint = palette.danger, onClick = slate.link::retry)
            if (slate.link.trust.macs.isNotEmpty()) Bubble("Wake the PC", "power", onClick = slate.bridge::wakeThePc)
        }
        is LinkState.Connecting -> Bubble("Connecting", "wifi", named = true, tint = palette.muted) { sheets.open(PcSheet()) }
        else -> Unit
    }
    PowerBubble()
    Bubble("Always-on display", "moon", onClick = onRest)
    Bubble("Edit this page", "edit", onClick = onEdit)
    Bubble("Settings", "settings") { sheets.open(SettingsSheet()) }
}

@Composable
private fun Notice(preferences: Preferences) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val sheets = LocalSheets.current
    val notices by slate.notices.collectAsStateWithLifecycle()
    var shown by remember { mutableStateOf(notices.lastOrNull()) }
    var visible by remember { mutableStateOf(false) }
    LaunchedEffect(notices) {
        val latest = notices.lastOrNull().takeIf { it != shown } ?: return@LaunchedEffect
        if (latest.worked == true && preferences.results in listOf(Results.PC, Results.PROBLEMS)) return@LaunchedEffect
        shown = latest
        visible = true
        delay(preferences.resultSeconds * 1_000L)
        visible = false
    }
    Box(Modifier.fillMaxSize().padding(bottom = 78.dp), Alignment.BottomCenter) {
        AnimatedVisibility(visible, enter = slideInVertically(spring(stiffness = Spring.StiffnessMedium)) { it / 2 } + fadeIn(tween(150)), exit = slideOutVertically(tween(150)) { it / 2 } + fadeOut(tween(150))) {
            val notice = shown ?: return@AnimatedVisibility
            Row(
                Modifier.widthIn(max = 640.dp).clip(CircleShape).background(if (notice.worked == false) palette.danger else palette.accent)
                    .clickable { sheets.open(DoneSheet()) }.padding(horizontal = 20.dp, vertical = 12.dp),
                Arrangement.spacedBy(10.dp),
                Alignment.CenterVertically,
            ) {
                Glyph(noticeIcon(notice.worked), tint = palette.onInk, size = 20.dp)
                Text(notice.text, color = palette.onInk, style = Type.strong, maxLines = 2)
            }
        }
    }
}
