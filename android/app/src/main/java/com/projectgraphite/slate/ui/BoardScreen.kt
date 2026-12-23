package com.projectgraphite.slate.ui

import com.projectgraphite.slate.widgets.WebEvents
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Power
import android.os.SystemClock
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.runtime.rememberUpdatedState
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Buzz
import com.projectgraphite.slate.board.Connection
import com.projectgraphite.slate.board.Motion
import com.projectgraphite.slate.board.columnsFor
import com.projectgraphite.slate.board.rowHeight
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import com.projectgraphite.slate.board.Side
import com.projectgraphite.slate.board.Theme
import com.projectgraphite.slate.board.Tone
import com.projectgraphite.slate.board.homeIndex
import com.projectgraphite.slate.board.over
import com.projectgraphite.slate.board.turnTo
import kotlin.math.abs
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
    Kind.FOCUS, Kind.WATER, Kind.COUNTER, Kind.HABITS, Kind.BREATHE, Kind.QUOTE, Kind.PET, Kind.TITLE, Kind.STACK, Kind.PAGES, Kind.TABLET_APPS, Kind.COMPUTERS,
)
private val drift = listOf(0 to 0, 1 to 0, 1 to 1, 0 to 1, -1 to 1, -1 to 0, -1 to -1, 0 to -1)
private const val ROUNDS = 200
private const val DOCK_PEEK = 8_000L

@Composable
fun Root(board: Board, power: Power, dimmed: Boolean, night: Boolean, onRest: () -> Unit) {
    val state by LocalSlate.current.link.state.collectAsStateWithLifecycle()
    val adding by LocalSlate.current.link.adding.collectAsStateWithLifecycle()
    Box(Modifier.fillMaxSize().background(LocalPalette.current.background).windowInsetsPadding(WindowInsets.systemBars.union(WindowInsets.displayCutout))) {
        if (state is LinkState.Unpaired || adding) PairScreen() else BoardScreen(board, state, power, dimmed, night, onRest)
        if (!night) Column {
            ReminderBanner()
            if (board.preferences.agentBanner) AgentBanner()
        }
    }
}

@Composable
private fun BoardScreen(board: Board, state: LinkState, power: Power, dimmed: Boolean, night: Boolean, onRest: () -> Unit) {
    val slate = LocalSlate.current
    val scope = rememberCoroutineScope()
    val preferences = board.preferences
    val size = board.pages.size
    val looping = preferences.loop && size > 1
    var here by rememberSaveable { mutableStateOf(board.homeIndex()) }
    val pager = rememberPagerState(if (looping) size * ROUNDS + here else here) { if (preferences.loop && slate.store.board.value.pages.size > 1) slate.store.board.value.pages.size * ROUNDS * 2 else slate.store.board.value.pages.size }
    val current = (pager.currentPage % size).coerceAtMost(size - 1)
    var editing by rememberSaveable { mutableStateOf(false) }
    var peek by remember { mutableStateOf(false) }
    val sheets = slate.sheets
    val sharing by slate.link.sharing.collectAsStateWithLifecycle()
    val desk = remember { Desk() }
    val aod = dimmed && preferences.aod && sheets.stack.isEmpty() && !editing && !sharing
    val slow = dimmed || when (preferences.pace) {
        Pace.AUTO -> !power.plugged
        Pace.FAST -> false
        Pace.SAVER -> true
    }
    val watched by remember(board.pages, board.tools, preferences.artTint, preferences.toneApproval, preferences.buzz, slow, aod, night) {
        derivedStateOf {
            val listening = mapOf(slate.link.topics.pad.timers.key to 1_000) + if (preferences.toneApproval != Tone.OFF || preferences.buzz != Buzz.OFF) mapOf(slate.link.topics.agents.key to 5_000, slate.link.topics.approvals.key to 5_000) else emptyMap()
            listening + when {
                night -> mapOf(slate.link.topics.pc.key to 10_000, slate.link.topics.agents.key to 10_000)
                aod -> slate.link.topics.glance() + (slate.link.topics.approvals.key to 3_000)
                else -> {
                    val pages = slate.store.board.value.pages
                    val shown = setOf(pager.currentPage % pages.size, pager.targetPage % pages.size).mapNotNull(pages::getOrNull).flatMap { it.tiles }
                    val tint = if (preferences.artTint && preferences.wallpaper.isEmpty()) mapOf(slate.link.topics.art.key to 3_000, slate.link.topics.media.key to 3_000) else emptyMap()
                    tint + slate.link.topics.plan(shown, slow, sheets.stack.flatMap(Sheet::topics)) + slate.link.topics.always()
                }
            }
        }
    }
    LaunchedEffect(watched) { slate.link.watch(watched) }
    val turnTo: suspend (Int) -> Unit = { index ->
        val pages = slate.store.board.value.pages
        val target = if (preferences.loop && pages.size > 1) pager.currentPage - pager.currentPage % pages.size + index else index
        if (editing || preferences.motion == Motion.NONE || preferences.theme == Theme.EINK) pager.scrollToPage(target) else pager.animateScrollToPage(target, animationSpec = tween(200))
    }
    val goTo = { id: String ->
        val index = slate.store.board.value.pages.indexOfFirst { it.id == id }
        if (index >= 0) scope.launch {
            snapshotFlow { pager.pageCount }.first { it > index }
            turnTo(index)
        }
        Unit
    }
    LaunchedEffect(looping) { pager.scrollToPage(if (looping) size * ROUNDS + here.coerceAtMost(size - 1) else here.coerceAtMost(size - 1)) }
    LaunchedEffect(pager, size) { snapshotFlow { pager.settledPage }.collect { here = it % size } }
    val turning by rememberUpdatedState(turnTo)
    LaunchedEffect(Unit) {
        slate.turns.collect { step ->
            val pages = slate.store.board.value.pages.size
            val next = slate.store.board.value.preferences.let { if (it.loop) Math.floorMod(pager.currentPage % pages + step, pages) else (pager.currentPage % pages + step).coerceIn(0, pages - 1) }
            turning(next)
        }
    }
    val returns = preferences.homeAfter > 0 || board.pages.any { (it.look["homeAfter"]?.toIntOrNull() ?: 0) > 0 }
    LaunchedEffect(returns, preferences.turnEvery, editing, night, aod) {
        if (!returns && preferences.turnEvery == 0 || editing || night || aod) return@LaunchedEffect
        var turned = SystemClock.uptimeMillis()
        while (true) {
            delay(1_000)
            if (sheets.stack.isNotEmpty()) continue
            val now = SystemClock.uptimeMillis()
            slate.store.board.value.turnTo(pager.currentPage % slate.store.board.value.pages.size, now - slate.touchedAt, now - maxOf(turned, slate.touchedAt))?.let {
                turned = now
                turning(it)
            }
        }
    }
    LaunchedEffect(preferences.locked) { if (preferences.locked) editing = false }
    LaunchedEffect(peek, slate.touchedAt) {
        if (!peek) return@LaunchedEffect
        delay(DOCK_PEEK)
        peek = false
    }
    val step = drift[(rememberTick(60_000) / 60_000 % drift.size).toInt()]
    val shift = step.first * preferences.shift to step.second * preferences.shift

    DeskShare(desk, board, board.pages[current].id)
    WebEvents(board.pages, board.pages[current].id, goTo)
    if (night) return NightClock(preferences, shift)
    if (aod) return Looked(preferences.copy(theme = Theme.DARK, black = true)) { AlwaysOnDisplay(preferences, state is LinkState.Connected, power, shift) }
    val turns = if (preferences.theme == Theme.EINK) 0 else when (preferences.longText) {
        LongText.SCROLL -> if (slow) 1 else Int.MAX_VALUE
        LongText.ONCE -> 1
        LongText.CUT -> 0
    }
    CompositionLocalProvider(LocalSheets provides sheets, LocalGoTo provides goTo) {
        RuleDriver(board, board.pages[current].id, editing, goTo)
        Backdrop(preferences.over(board.pages[current].look))
        val dock: @Composable (Boolean) -> Unit = { upright ->
            if (editing) EditBar(board, current, goTo, upright) { editing = false }
            else DockBar(board, pager.targetPage % size, goTo, upright) { DockTools(board, state, power, upright, goTo, onRest) { editing = true } }
        }
        val pages: @Composable (Modifier) -> Unit = { modifier ->
            Column(modifier) {
                SoundSigns()
                Box(Modifier.weight(1f).then(desk.tracked)) {
                    if (editing) Looked(preferences.over(board.pages[current].look)) { PageEditor(board.pages[current]) }
                    else HorizontalPager(
                        pager,
                        Modifier.fillMaxSize(),
                        pageSpacing = 12.dp,
                        beyondViewportPageCount = 1,
                        userScrollEnabled = preferences.swipes,
                        key = { index -> slate.store.board.value.pages.let { all -> "${index / all.size}:${all.getOrNull(index % all.size)?.id}" } },
                    ) { index ->
                        val page = board.pages.getOrNull(index % size) ?: return@HorizontalPager
                        val own = preferences.over(page.look)
                        CompositionLocalProvider(LocalTurns provides if (index == pager.settledPage && sheets.stack.isEmpty()) turns else 0, LocalShown provides (index == pager.settledPage && sheets.stack.isEmpty())) {
                            Looked(own) {
                                Box(Modifier.fillMaxSize().turning(preferences.motion) { pager.currentPage - index + pager.currentPageOffsetFraction }.padding(start = own.margin.dp, end = own.margin.dp, top = own.margin.dp)) {
                                    PageView(page, own, power, state is LinkState.Away)
                                }
                            }
                        }
                    }
                }
            }
        }
        Box(Modifier.fillMaxSize().offset(shift.first.dp, shift.second.dp)) {
            when (preferences.side) {
                Side.BOTTOM -> Column {
                    pages(Modifier.weight(1f))
                    dock(false)
                }
                Side.TOP -> Column {
                    dock(false)
                    pages(Modifier.weight(1f).padding(bottom = preferences.margin.dp))
                }
                Side.LEFT -> Row {
                    dock(true)
                    pages(Modifier.weight(1f).padding(bottom = preferences.margin.dp))
                }
                Side.RIGHT -> Row {
                    pages(Modifier.weight(1f).padding(bottom = preferences.margin.dp))
                    dock(true)
                }
                Side.HIDDEN -> {
                    pages(Modifier.fillMaxSize().padding(bottom = preferences.margin.dp))
                    if (peek || editing) Box(Modifier.align(Alignment.BottomCenter)) { dock(false) }
                    else GlyphButton("more", "Show the dock", Modifier.align(Alignment.BottomEnd)) { peek = true }
                }
            }
        }
        CompositionLocalProvider(LocalTurns provides turns) { SheetStack() }
        Notice(preferences)
        RuleDim()
    }
}

private fun Modifier.turning(motion: Motion, offset: () -> Float): Modifier =
    if (motion != Motion.FADE && motion != Motion.ZOOM) this else graphicsLayer {
        val off = offset().coerceIn(-1f, 1f)
        translationX = off * size.width
        alpha = 1f - abs(off)
        if (motion == Motion.ZOOM) {
            scaleX = 1f - 0.15f * abs(off)
            scaleY = scaleX
        }
    }

@Composable
private fun PageView(page: Page, preferences: Preferences, power: Power, away: Boolean) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val columns = page.columnsFor(maxWidth.value, maxHeight.value)
    val arrangement = remember(page, columns) { page.arrange(columns) }
    val cellWidth = (maxWidth + GAP) / arrangement.columns
    val cellHeight = page.rowHeight(arrangement, maxHeight.value, GAP.value).dp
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
private fun DockTools(board: Board, state: LinkState, power: Power, upright: Boolean, goTo: (String) -> Unit, onRest: () -> Unit, onEdit: () -> Unit) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val sheets = LocalSheets.current
    val guarded = rememberGuard()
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
        is LinkState.Connected -> if (board.preferences.connection != Connection.HIDDEN) Bubble(
            state.route.title,
            state.route.icon,
            named = !upright && board.preferences.connection == Connection.NAMED && LocalConfiguration.current.screenWidthDp >= 600,
        ) { sheets.open(PcSheet()) }
        is LinkState.Connecting -> Bubble("Connecting", "wifi", named = true, tint = palette.muted) { sheets.open(PcSheet()) }
        else -> Unit
    }
    PowerBubble()
    Bubble("Always-on display", "moon", onClick = onRest)
    val darkening = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { slate.kiosk.darken() }
    Bubble("Screen off", "screenOff") { if (!slate.kiosk.darken()) darkening.launch(slate.kiosk.asking()) }
    if (!board.preferences.locked) Bubble("Edit this page", "edit") { guarded(onEdit) }
    Bubble("Settings", "settings") { guarded { sheets.open(SettingsSheet()) } }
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
