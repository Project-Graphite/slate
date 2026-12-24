package com.projectgraphite.slate.ui

import com.projectgraphite.slate.widgets.WebEvents
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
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
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.ScrollableDefaults
import androidx.compose.foundation.gestures.scrollable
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
import androidx.compose.foundation.pager.PagerDefaults
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Power
import android.os.SystemClock
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.runtime.rememberUpdatedState
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Buzz
import com.projectgraphite.slate.board.Connection
import com.projectgraphite.slate.board.Motion
import com.projectgraphite.slate.board.columnsFor
import com.projectgraphite.slate.board.controlPage
import com.projectgraphite.slate.board.rowHeight
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import com.projectgraphite.slate.board.Side
import com.projectgraphite.slate.board.Theme
import com.projectgraphite.slate.board.Tone
import com.projectgraphite.slate.board.homeIndex
import com.projectgraphite.slate.board.nearestTo
import com.projectgraphite.slate.board.over
import com.projectgraphite.slate.board.turnTo
import kotlin.math.abs
import kotlin.math.sign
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
import com.projectgraphite.slate.board.signals
import com.projectgraphite.slate.board.signs
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.widgets.FullExtraScreen
import com.projectgraphite.slate.widgets.PowerBubble
import com.projectgraphite.slate.widgets.Widget
import com.projectgraphite.slate.widgets.allBatteries
import com.projectgraphite.slate.link.isLow
import com.projectgraphite.slate.widgets.glyph
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

val GAP @Composable get() = LocalGap.current
private val onTablet = setOf(
    Kind.CLOCK, Kind.WORLD_CLOCK, Kind.CALENDAR, Kind.AGENDA, Kind.TIMER, Kind.NOTE, Kind.BATTERIES, Kind.DIAL, Kind.WORDS, Kind.PROGRESS, Kind.NEXT_UP, Kind.PRAYER, Kind.MOON,
    Kind.FOCUS, Kind.WATER, Kind.COUNTER, Kind.HABITS, Kind.BREATHE, Kind.QUOTE, Kind.PET, Kind.TITLE, Kind.STACK, Kind.PAGES, Kind.COMPUTERS,
)
private val faded = Modifier.graphicsLayer {
    alpha = 0.4f
    compositingStrategy = CompositingStrategy.ModulateAlpha
}
private val drift = listOf(0 to 0, 1 to 0, 1 to 1, 0 to 1, -1 to 1, -1 to 0, -1 to -1, 0 to -1)
private const val CENTRE = 50_000
private const val DOCK_PEEK = 8_000L
private const val WARM_UP = 1_500L
private const val SLOW_LINK = 1_000L
private const val LONG_TEXT_REST = 60_000L

private val Board.origin get() = if (preferences.loop && pages.size > 1) CENTRE else 0

@Composable
fun Root(board: Board, power: Power, dimmed: Boolean, night: Boolean, onRest: () -> Unit) {
    val state by LocalSlate.current.link.state.collectAsStateWithLifecycle()
    val adding by LocalSlate.current.link.adding.collectAsStateWithLifecycle()
    Box(Modifier.fillMaxSize().background(LocalPalette.current.background).windowInsetsPadding(if (board.preferences.fullScreen) WindowInsets.displayCutout else WindowInsets.systemBars.union(WindowInsets.displayCutout))) {
        if (state is LinkState.Unpaired || adding) PairScreen() else BoardScreen(board, state, power, dimmed, night, onRest)
        if (!night) Column {
            ReminderBanner()
            if (board.preferences.agentBanner) AgentBanner()
        }
    }
}

@Composable
private fun BoardScreen(whole: Board, state: LinkState, power: Power, dimmed: Boolean, night: Boolean, onRest: () -> Unit) {
    val slate = LocalSlate.current
    val scope = rememberCoroutineScope()
    val board = whole.turning
    val preferences = board.preferences
    val panels = remember { Panels(scope) }
    val phone = LocalConfiguration.current.smallestScreenWidthDp < 600
    val drop = whole.dropped ?: remember(phone) { controlPage(phone) }
    val size = board.pages.size
    val order = remember(board.pages) { board.pages.map(Page::id) }
    var here by rememberSaveable { mutableStateOf(order[board.homeIndex()]) }
    val pager = rememberPagerState { slate.store.board.value.turning.let { if (it.origin > 0) CENTRE * 2 else it.pages.size } }
    val known = remember { mutableListOf<String>() }
    remember(board.origin, order) {
        val index = board.nearestTo(here, known)
        pager.requestScrollToPage(board.origin + index)
        here = order[index]
        known.clear()
        known += order
    }
    val place = { index: Int -> slate.store.board.value.turning.let { Math.floorMod(index - it.origin, it.pages.size) } }
    val current = Math.floorMod(pager.currentPage - board.origin, size)
    var editing by rememberSaveable { mutableStateOf(false) }
    var peek by remember { mutableStateOf(false) }
    val sheets = slate.sheets
    val sharing by slate.link.sharing.collectAsStateWithLifecycle()
    val wide by slate.extraScreen.full.collectAsStateWithLifecycle()
    val desk = remember { Desk() }
    val aod = dimmed && preferences.aod && sheets.stack.lastOrNull() !is RingSheet && !editing && !sharing
    val slow = dimmed || when (preferences.pace) {
        Pace.AUTO -> !power.plugged
        Pace.FAST -> false
        Pace.SAVER -> true
    }
    val signs by remember(board.pages) { slate.signs(board.pages) }.collectAsStateWithLifecycle(emptyMap())
    val seen by remember { derivedStateOf { pager.layoutInfo.visiblePagesInfo.map { it.index } } }
    var warm by remember(night || aod) { mutableStateOf(false) }
    val watched = remember(whole.pages, drop, board.tools, preferences.artTint, preferences.wallpaper, preferences.toneApproval, preferences.buzz, slow, aod, night) {
        derivedStateOf {
            val listening = mapOf(slate.link.topics.pad.timers.key to 1_000, slate.link.topics.routines.rules.key to 1_000) + if (preferences.toneApproval != Tone.OFF || preferences.buzz != Buzz.OFF) mapOf(slate.link.topics.agents.key to 5_000, slate.link.topics.approvals.key to 5_000) else emptyMap()
            listening + when {
                night -> mapOf(slate.link.topics.pc.key to 10_000, slate.link.topics.agents.key to 10_000, slate.link.topics.approvals.key to 10_000)
                aod -> slate.link.topics.glance() + (slate.link.topics.approvals.key to 3_000)
                else -> {
                    val pages = slate.store.board.value.turning.pages
                    val shown = (seen + pager.currentPage + pager.targetPage).map(place).toSet().flatMap { pages[it].tiles } + if (!warm || panels.shown == Panel.PAGE) drop.tiles else emptyList()
                    val tint = if (preferences.artTint && preferences.wallpaper.isEmpty()) mapOf(slate.link.topics.art.key to 3_000, slate.link.topics.media.key to 3_000) else emptyMap()
                    val told = slate.store.board.value.tiles.flatMap { slate.link.topics.signals(it.kind) }.mapNotNull { it.topic }.associateWith { if (slow) 15_000 else 5_000 }
                    tint + told + slate.link.topics.plan(shown, slow, sheets.stack.flatMap(Sheet::topics)) + slate.link.topics.always()
                }
            }
        }
    }
    LaunchedEffect(watched) { snapshotFlow { watched.value }.collect { slate.link.watch(it) } }
    val turnTo: suspend (Int) -> Unit = { index ->
        val now = slate.store.board.value.turning
        val step = index - place(pager.currentPage)
        val target = pager.currentPage + if (now.origin > 0 && abs(step) * 2 > now.pages.size) step - now.pages.size * step.sign else step
        if (night || aod || editing || preferences.motion == Motion.NONE || preferences.theme == Theme.EINK) pager.scrollToPage(target) else pager.animateScrollToPage(target, animationSpec = tween(200))
    }
    val goTo = { id: String ->
        val index = slate.store.board.value.turning.pages.indexOfFirst { it.id == id }
        if (index < 0 && id == slate.store.board.value.dropped?.id) panels.open(Panel.PAGE)
        if (index >= 0) {
            panels.close()
            here = id
            scope.launch {
                snapshotFlow { pager.pageCount }.first { it > index }
                turnTo(index)
            }
        }
    }
    LaunchedEffect(pager) { snapshotFlow { pager.settledPage }.collect { here = slate.store.board.value.turning.pages[place(it)].id } }
    val turning by rememberUpdatedState(turnTo)
    LaunchedEffect(Unit) {
        slate.turns.collect { step ->
            val pages = slate.store.board.value.turning.pages.size
            val next = place(pager.currentPage) + step
            turning(if (slate.store.board.value.preferences.loop) Math.floorMod(next, pages) else next.coerceIn(0, pages - 1))
        }
    }
    val returns = preferences.homeAfter > 0 || board.pages.any { (it.look["homeAfter"]?.toIntOrNull() ?: 0) > 0 }
    LaunchedEffect(returns, preferences.turnEvery, editing, night, aod) {
        if (!returns && preferences.turnEvery == 0 || editing || night || aod) return@LaunchedEffect
        var turned = SystemClock.uptimeMillis()
        while (true) {
            delay(1_000)
            if (sheets.stack.isNotEmpty() || panels.shown != null || slate.extraScreen.inSight.value) continue
            val now = SystemClock.uptimeMillis()
            slate.store.board.value.turning.turnTo(place(pager.currentPage), now - slate.touchedAt, now - maxOf(turned, slate.touchedAt))?.let {
                turned = now
                turning(it)
            }
        }
    }
    LaunchedEffect(preferences.locked, whole.dropped == null) { if (preferences.locked || panels.shown == Panel.PAGE && whole.dropped == null) editing = false }
    LaunchedEffect(night || aod) {
        if (night || aod) return@LaunchedEffect panels.close()
        delay(WARM_UP)
        warm = true
    }
    val arranging = editing && panels.front != Panel.PAGE
    val screenless = whole.tiles.none { it.kind == Kind.EXTRA_SCREEN }
    LaunchedEffect(screenless) { if (screenless) slate.extraScreen.stop() }
    LaunchedEffect(peek, slate.touchedAt) {
        if (!peek) return@LaunchedEffect
        delay(DOCK_PEEK)
        peek = false
    }
    val step = drift[(rememberTick(60_000) / 60_000 % drift.size).toInt()]
    val shift = step.first * preferences.shift to step.second * preferences.shift

    val dropping = panels.front == Panel.PAGE && whole.dropped != null
    DeskShare(desk, board, if (dropping) drop.id else board.pages[current].id)
    WebEvents(board.pages, board.pages[current].id, goTo)
    val repeats = preferences.longText == LongText.SCROLL && !slow
    var rounds by remember { mutableIntStateOf(1) }
    LaunchedEffect(repeats) {
        if (repeats) snapshotFlow { pager.settledPage }.collectLatest {
            while (true) {
                delay(LONG_TEXT_REST)
                rounds++
            }
        }
    }
    val round = if (preferences.theme == Theme.EINK || preferences.longText == LongText.CUT) 0 else rounds
    CompositionLocalProvider(LocalSheets provides sheets, LocalGoTo provides goTo) {
        RuleDriver(board, board.pages[current].id, editing, goTo)
        SenseDriver(editing, goTo)
        VoiceDriver(goTo)
        if (night) NightClock(preferences, shift)
        else if (aod) Looked(preferences.copy(theme = Theme.DARK, black = true)) { AlwaysOnDisplay(preferences, state is LinkState.Connected, power, shift) }
        else {
            val look = board.pages[current].look.let { remember(preferences, it) { preferences.over(it) } }
            Backdrop(look)
            val fling = PagerDefaults.flingBehavior(pager, snapPositionalThreshold = 0.2f)
            val moves = !slow && preferences.motion != Motion.NONE && preferences.theme != Theme.EINK
            val bar: @Composable (Boolean, Boolean, @Composable () -> Unit) -> Unit = { upright, small, tools ->
                val along = if (upright) Orientation.Vertical else Orientation.Horizontal
                val turns = Modifier.scrollable(pager, along, preferences.swipes, ScrollableDefaults.reverseDirection(LocalLayoutDirection.current, along, false), fling)
                DockBar(board, Math.floorMod(pager.targetPage - board.origin, size), goTo, upright, small, signs, moves, turns, tools)
            }
            val dock: @Composable (Boolean) -> Unit = { upright ->
                if (arranging) EditBar(board, current, goTo, upright) { editing = false }
                else bar(upright, false) { DockTools(board, state, power, upright, goTo, onRest) { editing = true } }
            }
            val pages: @Composable (Modifier) -> Unit = { modifier ->
                Column(modifier) {
                    SoundSigns()
                    Box(Modifier.weight(1f).then(if (dropping) Modifier else desk.tracked)) {
                        if (arranging) Looked(look) { PageEditor(board.pages[current]) }
                        else HorizontalPager(
                            pager,
                            Modifier.fillMaxSize(),
                            pageSpacing = 12.dp,
                            beyondViewportPageCount = 1,
                            flingBehavior = fling,
                            userScrollEnabled = preferences.swipes,
                            key = { index -> slate.store.board.value.turning.let { "${Math.floorDiv(index - it.origin, it.pages.size)}:${it.pages[place(index)].id}" } },
                        ) { index ->
                            val page = board.pages[Math.floorMod(index - board.origin, size)]
                            val own = remember(preferences, page.look) { preferences.over(page.look) }
                            val inView by remember(index) { derivedStateOf { index in seen } }
                            val shown = index == pager.settledPage && sheets.stack.isEmpty() && panels.front == null
                            CompositionLocalProvider(LocalRound provides if (shown) round else 0, LocalShown provides shown, LocalInView provides (inView && sheets.stack.isEmpty())) {
                                Looked(own) {
                                    Box(Modifier.fillMaxSize().turning(preferences.motion) { pager.currentPage - index + pager.currentPageOffsetFraction }.padding(start = own.margin.dp, end = own.margin.dp, top = own.margin.dp)) {
                                        PageView(page, own, power, state is LinkState.Away, remember { index == pager.settledPage }) { inView || !pager.isScrollInProgress }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            remember(preferences.side) { panels.dock = Rect.Zero }
            val placed = Modifier.onGloballyPositioned { panels.dock = it.boundsInWindow() }
            val playing = board.pages[current].tiles.any { it.kind == Kind.EXTRA_SCREEN }
            val top = if (playing) minOf(EDGE, look.margin.dp) else EDGE
            Box(Modifier.fillMaxSize().offset(shift.first.dp, shift.second.dp).onGloballyPositioned { panels.corner = it.positionInWindow() }.panelSwipes(panels, !editing, top)) {
                Box(Modifier.fillMaxSize().behind(panels, playing)) {
                    when (preferences.side) {
                        Side.BOTTOM -> Column {
                            pages(Modifier.weight(1f))
                            Box(placed) { dock(false) }
                        }
                        Side.TOP -> Column {
                            Box(placed) { dock(false) }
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
                        Side.FLOATING -> {
                            pages(Modifier.fillMaxSize().padding(bottom = preferences.margin.dp))
                            AnimatedContent(peek || arranging, Modifier.align(Alignment.BottomCenter).then(placed), contentAlignment = Alignment.BottomCenter) { whole ->
                                if (whole) dock(false) else bar(false, true) {
                                    VoiceBubble(small = true)
                                    Bubble("Show the dock", "more", small = true) { peek = true }
                                }
                            }
                        }
                        Side.HIDDEN -> {
                            pages(Modifier.fillMaxSize().padding(bottom = preferences.margin.dp))
                            if (peek || arranging) Box(Modifier.align(Alignment.BottomCenter)) { dock(false) }
                            else GlyphButton("more", "Show the dock", Modifier.align(Alignment.BottomEnd), active = signs.isNotEmpty()) { peek = true }
                        }
                    }
                }
                if (warm || panels.shown == Panel.PAGE) PulledPanel(panels, Panel.PAGE) {
                    val own = remember(preferences, drop.look) { preferences.over(drop.look) }
                    val inFront = sheets.stack.isEmpty() && panels.front == Panel.PAGE
                    CompositionLocalProvider(LocalRound provides if (inFront) round else 0, LocalShown provides inFront, LocalInView provides inFront) {
                        Looked(own) {
                            Box(Modifier.weight(1f).then(if (dropping) desk.tracked else Modifier)) {
                                if (editing && dropping) PageEditor(drop)
                                else Box(Modifier.fillMaxSize().padding(start = own.margin.dp, end = own.margin.dp, top = own.margin.dp)) { PageView(drop, own, power, state is LinkState.Away, false) { true } }
                            }
                        }
                    }
                    Capsule(Modifier.align(Alignment.CenterHorizontally).padding(top = 8.dp).widthIn(max = LocalConfiguration.current.screenWidthDp.dp - 32.dp)) {
                        Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(4.dp)) {
                            if (editing && dropping) EditTools(drop.id, !phone) { editing = false }
                            else {
                                DockTools(board, state, power, false, goTo, onRest) {
                                    editing = whole.dropped != null || slate.store.change { it.copy(pages = it.pages + drop, preferences = it.preferences.copy(dropPage = drop.id)) }
                                }
                                Bubble("Close", "arrowUp", onClick = panels::close)
                            }
                        }
                    }
                    PanelHandle(Modifier.align(Alignment.CenterHorizontally).padding(vertical = 8.dp))
                }
                if (warm || panels.shown == Panel.APPS) PulledPanel(panels, Panel.APPS) { AppsPanel(panels, goTo) }
            }
        }
        if (!night && !aod && wide) FullExtraScreen()
        CompositionLocalProvider(LocalRound provides round) { SheetStack(night || aod) }
        if (!night && !aod) {
            Notice(preferences)
            RuleDim()
        }
        VoicePanel()
    }
}

private fun Modifier.turning(motion: Motion, offset: () -> Float): Modifier =
    if (motion != Motion.FADE && motion != Motion.ZOOM) this else graphicsLayer {
        val off = offset().coerceIn(-1f, 1f)
        translationX = off * size.width
        alpha = 1f - abs(off)
        compositingStrategy = CompositingStrategy.ModulateAlpha
        if (motion == Motion.ZOOM) {
            scaleX = 1f - 0.15f * abs(off)
            scaleY = scaleX
        }
    }

@Composable
private fun PageView(page: Page, preferences: Preferences, power: Power, away: Boolean, whole: Boolean, due: () -> Boolean) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val columns = page.columnsFor(maxWidth.value, maxHeight.value)
    val arrangement = remember(page, columns) { page.arrange(columns) }
    var ready by remember { mutableIntStateOf(if (whole) Int.MAX_VALUE else 0) }
    LaunchedEffect(Unit) {
        while (ready < arrangement.tiles.size) {
            snapshotFlow(due).first { it }
            withFrameNanos {}
            ready++
        }
        ready = Int.MAX_VALUE
    }
    val cellWidth = (maxWidth + GAP) / arrangement.columns
    val cellHeight = page.rowHeight(arrangement, maxHeight.value, GAP.value).dp
    Box(Modifier.fillMaxSize().then(if (cellHeight * arrangement.rows > maxHeight + GAP) Modifier.verticalScroll(rememberScrollState()) else Modifier)) {
        Box(Modifier.fillMaxWidth().height(cellHeight * arrangement.rows - GAP)) {
            arrangement.tiles.take(ready).forEach { (tile, x, y, w, h) ->
                key(tile.id) {
                    Box(Modifier.cell(x, y, w, h, cellWidth, cellHeight).then(if (away && tile.kind !in onTablet) faded else Modifier)) { Widget(tile, preferences, power) }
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
            Bubble("${state.pc} is away", "refresh", named = true, tint = palette.danger) {
                slate.link.retry()
                sheets.open(PcSheet())
            }
            if (slate.link.trust.macs.isNotEmpty()) Bubble("Wake the PC", "power", onClick = slate.bridge::wakeThePc)
        }
        is LinkState.Connected -> if (board.preferences.connection != Connection.HIDDEN) Bubble(
            state.route.title,
            state.route.icon,
            named = !upright && board.preferences.connection == Connection.NAMED && LocalConfiguration.current.screenWidthDp >= 600,
        ) { sheets.open(PcSheet()) }
        is LinkState.Connecting -> {
            val late by produceState(false) {
                delay(SLOW_LINK)
                value = true
            }
            if (late) Bubble("Connecting", "wifi", named = true, tint = palette.muted) { sheets.open(PcSheet()) }
        }
        else -> Unit
    }
    PowerBubble()
    VoiceBubble()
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
    val latest = notices.lastOrNull { it.worked != true || preferences.results !in listOf(Results.PC, Results.PROBLEMS) }
    var shown by remember { mutableStateOf(latest) }
    var visible by remember { mutableStateOf(false) }
    LaunchedEffect(latest) {
        if (latest != null && latest != shown && latest.at >= (shown?.at ?: 0)) {
            shown = latest
            visible = true
            delay(preferences.resultSeconds * 1_000L)
        }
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
