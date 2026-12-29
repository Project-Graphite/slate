package com.projectgraphite.slate.ui

import androidx.compose.animation.core.animate
import androidx.compose.foundation.MutatePriority
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.pager.PagerState
import androidx.compose.ui.geometry.Offset
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.projectgraphite.slate.board.AodPicture
import com.projectgraphite.slate.tools.Area
import com.projectgraphite.slate.tools.clearOf
import kotlinx.coroutines.awaitCancellation
import com.projectgraphite.slate.widgets.WebEvents
import com.projectgraphite.slate.board.decides
import com.projectgraphite.slate.board.following
import com.projectgraphite.slate.board.sooner
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.ScrollableDefaults
import androidx.compose.foundation.gestures.scrollable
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
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Power
import android.os.SystemClock
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.runtime.rememberUpdatedState
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Connection
import com.projectgraphite.slate.board.Motion
import com.projectgraphite.slate.board.columnsFor
import com.projectgraphite.slate.board.controlPage
import com.projectgraphite.slate.board.rowHeight
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.ui.unit.DpSize
import com.projectgraphite.slate.board.Side
import com.projectgraphite.slate.board.Theme
import com.projectgraphite.slate.board.homeIndex
import com.projectgraphite.slate.board.nearestTo
import com.projectgraphite.slate.board.over
import com.projectgraphite.slate.board.turnTo
import kotlin.math.abs
import kotlin.math.sign
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.LongText
import com.projectgraphite.slate.board.Moment
import com.projectgraphite.slate.board.OPEN_EXTRA_SCREEN
import com.projectgraphite.slate.board.Sign
import com.projectgraphite.slate.board.offers
import com.projectgraphite.slate.board.Pace
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Section
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.always
import com.projectgraphite.slate.board.centre
import com.projectgraphite.slate.board.arrange
import com.projectgraphite.slate.board.glance
import com.projectgraphite.slate.board.plan
import com.projectgraphite.slate.board.signals
import com.projectgraphite.slate.board.signs
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.library.Extra
import com.projectgraphite.slate.widgets.FullExtraScreen
import com.projectgraphite.slate.widgets.PowerBubble
import com.projectgraphite.slate.widgets.Widget
import com.projectgraphite.slate.widgets.allBatteries
import com.projectgraphite.slate.link.isLow
import com.projectgraphite.slate.widgets.glyph
import com.projectgraphite.slate.widgets.run
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

val GAP @Composable get() = LocalGap.current
private val onTablet = setOf(
    Kind.CLOCK, Kind.CALENDAR, Kind.AGENDA, Kind.TIMER, Kind.FOCUS, Kind.NOTE, Kind.BATTERIES, Kind.PRAYER,
    Kind.PET, Kind.TITLE, Kind.STACK, Kind.PAGES,
)
private val faded = Modifier.graphicsLayer {
    alpha = 0.4f
    compositingStrategy = CompositingStrategy.ModulateAlpha
}
private val warmed = Modifier.drawWithContent {
    drawContent()
    drawRect(Color(0xFFFFC084), blendMode = BlendMode.Multiply)
}
private val drift = listOf(0 to 0, 1 to 0, 1 to 1, 0 to 1, -1 to 1, -1 to 0, -1 to -1, 0 to -1)
private const val CENTRE = 50_000
private const val DOCK_PEEK = 8_000L
private const val WARM_UP = 1_500L
private const val SLOW_LINK = 1_000L
private const val LONG_TEXT_REST = 60_000L
val FLOATING_DOCK = 56.dp
private val NOTICE_EDGE = 16.dp
private val BESIDE_A_SHEET = 332.dp

private val Board.origin get() = if (preferences.loop && pages.size > 1) CENTRE else 0

@Composable
fun Root(board: Board, power: Power, dimmed: Boolean, night: Boolean, onRest: () -> Unit) {
    val state by LocalSlate.current.link.state.collectAsStateWithLifecycle()
    val adding by LocalSlate.current.link.adding.collectAsStateWithLifecycle()
    val fingers = remember { Fingers() }
    CompositionLocalProvider(LocalSheets provides LocalSlate.current.sheets) {
        Box(Modifier.fillMaxSize().then(if (board.preferences.warm) warmed else Modifier).background(LocalPalette.current.background).windowInsetsPadding(if (board.preferences.fullScreen) WindowInsets.displayCutout else WindowInsets.systemBars.union(WindowInsets.displayCutout)).followed(fingers)) {
            if (state is LinkState.Unpaired || adding) PairScreen() else BoardScreen(board, state, power, dimmed, night, fingers, onRest)
            NoticeLayer(board.preferences, state is LinkState.Connected && !adding, dimmed, night, fingers)
            Offers(board.preferences, power.plugged && state is LinkState.Connected && !adding && !dimmed && !night)
        }
    }
}

@Composable
private fun NoticeLayer(preferences: Preferences, connected: Boolean, dimmed: Boolean, night: Boolean, fingers: Fingers) {
    val slate = LocalSlate.current
    val sheets = slate.sheets
    val density = LocalDensity.current
    val owner = LocalLifecycleOwner.current
    var corner by remember { mutableStateOf(Offset.Zero) }
    var above by remember { mutableIntStateOf(0) }
    NoticeSources(connected)
    LaunchedEffect(owner, dimmed, night) {
        owner.repeatOnLifecycle(Lifecycle.State.STARTED) {
            slate.cards.seen = !dimmed && !night
            try {
                awaitCancellation()
            } finally {
                slate.cards.seen = false
            }
        }
    }
    BoxWithConstraints(Modifier.fillMaxSize().imePadding().onGloballyPositioned { corner = it.positionInWindow() }) {
        val clear = { side: Side -> if (preferences.side == side) 82.dp else 8.dp }
        Column(
            Modifier.fillMaxWidth().padding(clear(Side.LEFT), clear(Side.TOP), clear(Side.RIGHT)).onSizeChanged { above = it.height },
            Arrangement.spacedBy(8.dp),
            if (sheets.stack.isEmpty()) Alignment.CenterHorizontally else Alignment.Start,
        ) { VoicePanel() }
        val covered = sheets.stack.isNotEmpty() && sheets.edge - corner.x < with(density) { BESIDE_A_SHEET.toPx() }
        val room = with(density) {
            val edge = NOTICE_EDGE.toPx()
            val dock = slate.dock.translate(-corner)
            val whole = Area(edge, edge + if (above > 0) above.toFloat() else 0f, constraints.maxWidth - edge, constraints.maxHeight - edge)
                .clearOf(Area(dock.left, dock.top, dock.right, dock.bottom), preferences.side, preferences.noticePlace, 396.dp.toPx() * fontScale, 8.dp.toPx())
                .clearOf(slate.momentDock.translate(-corner).let { Area(it.left, it.top, it.right, it.bottom) }, Side.FLOATING, preferences.noticePlace, 396.dp.toPx() * fontScale, 8.dp.toPx())
            if (sheets.stack.isEmpty() || covered) whole else whole.copy(right = sheets.edge - corner.x - edge)
        }
        val drift = if (dimmed) rememberDrift(preferences.shift) else 0 to 0
        Box(Modifier.offset(drift.first.dp, drift.second.dp)) {
            NoticeCards(preferences, room, fingers) { card -> !night && (card.urgent || !dimmed && !(covered && card.lasts)) }
        }
    }
}

@Composable
private fun rememberDrift(reach: Int): Pair<Int, Int> = drift[(rememberTick(60_000) / 60_000 % drift.size).toInt()].let { (across, down) -> across * reach to down * reach }

@Composable
private fun BoardScreen(whole: Board, state: LinkState, power: Power, dimmed: Boolean, night: Boolean, fingers: Fingers, onRest: () -> Unit) {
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
    var dockLong by remember(preferences.side) { mutableStateOf(0.dp) }
    val density = LocalDensity.current
    val sheets = slate.sheets
    val sharing by slate.link.sharing.collectAsStateWithLifecycle()
    val wide by slate.extraScreen.full.collectAsStateWithLifecycle()
    val desk = remember { Desk() }
    val ringing by slate.rings.collectAsStateWithLifecycle()
    val couch by slate.couch.collectAsStateWithLifecycle()
    val aod = dimmed && preferences.aod && ringing.isEmpty() && !editing && !sharing && !couch.open
    val saves = when (preferences.pace) {
        Pace.AUTO -> !power.plugged
        Pace.FAST -> false
        Pace.SAVER -> true
    }
    val slow = dimmed || saves
    val lively = !saves && preferences.theme != Theme.EINK
    val playing by remember { slate.link.topics.media.value.map { it?.playing == true }.distinctUntilChanged() }.collectAsStateWithLifecycle(false)
    val inSight by slate.extraScreen.inSight.collectAsStateWithLifecycle()
    val stage = rememberGameStage(preferences, state, fingers, dimmed) { editing || sheets.stack.isNotEmpty() || panels.shown != null || inSight }
    val moments = rememberMoments(board, state, stage.view) { !fingers.any }.takeUnless { editing || inSight || peek }.orEmpty()
    val signs by remember(board.pages) { slate.signs(board.pages) }.collectAsStateWithLifecycle(emptyMap())
    val seen by remember { derivedStateOf { pager.layoutInfo.visiblePagesInfo.map { it.index } } }
    var warm by remember(night || aod) { mutableStateOf(false) }
    val mods by slate.link.topics.mods.value.collectAsStateWithLifecycle()
    val following = rememberFollowing(preferences, slow)
    val watched = remember(whole.pages, drop, mods, board.tools, preferences.artTint, preferences.wallpaper, preferences.aodPicture, preferences.restBars, preferences.gamePage, preferences.couchOpens, slow, playing, aod, night, following) {
        derivedStateOf {
            val listening = mapOf(slate.link.topics.pad.timers.key to 1_000, slate.link.topics.routines.rules.key to 1_000, slate.link.topics.asking.key to 2_000) +
                if (preferences.couchOpens) mapOf(slate.link.topics.film.key to 2_000) else emptyMap()
            listening + when {
                night -> mapOf(slate.link.topics.pc.key to 10_000)
                aod -> slate.link.topics.glance(preferences.aodPicture == AodPicture.COVER, preferences.restBars && lively) + slate.link.topics.following(false, preferences.gamePage, slow)
                else -> {
                    val pages = slate.store.board.value.turning.pages
                    val pulled = !warm || panels.shown == Panel.PAGE
                    val top = sheets.stack.lastOrNull()
                    val shown = (if (stage.game != null) emptyList() else seen + pager.currentPage + pager.targetPage).map(place).toSet().flatMap { pages[it].tiles } + if (pulled) whole.dropped?.tiles.orEmpty() else emptyList()
                    val opened = shown + top?.tiles.orEmpty()
                    val centre = if (pulled && whole.dropped == null) slate.link.topics.centre().map { it.key } else emptyList()
                    val tint = if (preferences.artTint && preferences.wallpaper.isEmpty()) mapOf(slate.link.topics.art.key to 3_000, slate.link.topics.media.key to 3_000) else emptyMap()
                    val told = slate.store.board.value.tiles.flatMap { slate.link.topics.signals(it.kind) }.mapNotNull { it.topic }.associateWith { if (slow) 15_000 else 5_000 }
                    (tint + slate.link.topics.decides(whole, opened, drop, slow) + told + slate.link.topics.plan(opened, slow || top is AddTileSheet, sheets.stack.flatMap(Sheet::topics) + centre) + slate.link.topics.always()).sooner(following)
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
            stage.leave()
            here = id
            scope.launch {
                snapshotFlow { pager.pageCount }.first { it > index }
                turnTo(index)
            }
        }
    }
    LaunchedEffect(pager) { snapshotFlow { pager.settledPage }.collect { here = slate.store.board.value.turning.pages[place(it)].id } }
    val turning by rememberUpdatedState(turnTo)
    val returns = preferences.homeAfter > 0 || board.pages.any { (it.look["homeAfter"]?.toIntOrNull() ?: 0) > 0 }
    LaunchedEffect(returns, editing, night, aod) {
        if (!returns || editing || night || aod) return@LaunchedEffect
        var played = 0L
        while (true) {
            delay(1_000)
            if (stage.game != null) {
                played = SystemClock.uptimeMillis()
                continue
            }
            if (sheets.stack.isNotEmpty() || panels.shown != null || slate.extraScreen.inSight.value) continue
            slate.store.board.value.turning.turnTo(place(pager.currentPage), SystemClock.uptimeMillis() - maxOf(slate.touchedAt, played))?.let { turning(it) }
        }
    }
    LaunchedEffect(preferences.locked, whole.dropped == null) { if (preferences.locked || panels.shown == Panel.PAGE && whole.dropped == null) editing = false }
    LaunchedEffect(preferences.locked) { if (preferences.locked && sheets.stack.any { it is TileSheet || it is AddTileSheet }) sheets.close() }
    LaunchedEffect(night || aod) {
        if (night || aod) return@LaunchedEffect panels.close()
        delay(WARM_UP)
        warm = true
    }
    LaunchedEffect(couch.open, wide) { if (couch.open || wide) panels.close() }
    var marked by remember { mutableStateOf<String?>(null) }
    val arranging = editing && panels.front != Panel.PAGE
    val moves = !slow && preferences.motion != Motion.NONE && preferences.theme != Theme.EINK
    val rest = rememberDockRest(if (preferences.side == Side.HIDDEN) 0 else preferences.dockAway, arranging, night || aod, moves)
    val docked = rest.there()
    var called by remember { mutableStateOf(emptyList<Moment>()) }
    LaunchedEffect(moments) {
        if (!called.containsAll(moments)) rest.call()
        called = moments
    }
    LaunchedEffect(peek, docked) {
        if (peek) snapshotFlow { rest.held to rest.lifts }.collectLatest { (held) ->
            if (held) return@collectLatest
            if (docked) delay(DOCK_PEEK)
            peek = false
        }
    }
    val shift = rememberDrift(preferences.shift)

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
    var room by remember { mutableStateOf(DpSize.Zero) }
    val measured = remember { { room } }
    val guard by rememberUpdatedState(rememberGuard())
    val setUp = remember { { tile: Tile, around: Tile? -> guard { sheets.open(TileSheet(tile.id, tile.kind, around)) } } }
    val move by rememberUpdatedState { id: String ->
        sheets.close()
        marked = id
        editing = true
        goTo(slate.store.board.value.run { pages.first { page -> page.tiles.any { it.id == id } } }.id)
    }
    val arrange = remember { { id: String -> move(id) } }
    val begin by rememberUpdatedState { id: String ->
        sheets.close()
        editing = true
        goTo(id)
    }
    val edit = remember { { id: String -> begin(id) } }
    CompositionLocalProvider(LocalGoTo provides goTo, LocalPage provides board.pages[current].id, LocalPower provides power, LocalRoom provides measured, LocalArrange provides arrange, LocalEdit provides edit, LocalSetUp provides setUp.takeUnless { preferences.locked }) {
        RuleDriver(board, board.pages[current].id, editing, goTo)
        SenseDriver(editing, goTo)
        VoiceDriver(goTo, onRest) { editing = true }
        if (night) NightClock(preferences, shift)
        else if (aod) Looked(preferences.copy(theme = Theme.DARK, black = true)) { AlwaysOnDisplay(preferences, state is LinkState.Connected, power, shift, lively) }
        else {
            val look = board.pages[current].look.let { remember(preferences, it) { preferences.over(it) } }
            Backdrop(look)
            val covers = animateFloatAsState(if (stage.game != null && !arranging) 1f else 0f, if (moves) tween(240) else snap())
            GameBackdrop(stage.game.takeUnless { arranging }, preferences, covers::value)
            val fling = PagerDefaults.flingBehavior(pager, snapPositionalThreshold = 0.2f)
            val bar: @Composable (Boolean, Boolean, @Composable () -> Unit) -> Unit = { upright, small, tools ->
                val along = if (upright) Orientation.Vertical else Orientation.Horizontal
                val turns = Modifier.scrollable(pager, along, preferences.swipes, ScrollableDefaults.reverseDirection(LocalLayoutDirection.current, along, false), fling)
                val measured = Modifier.onSizeChanged { dockLong = with(density) { (if (upright) it.height else it.width).toDp() } }
                DockBar(board, Math.floorMod(pager.targetPage - board.origin, size), goTo, upright, small, signs, moves, turns, measured, tools = tools)
            }
            val dock: @Composable (Boolean) -> Unit = { upright ->
                if (arranging) EditBar(board, current, goTo, upright) { editing = false }
                else bar(upright, false) { DockTools(board, state, power, upright, goTo, onRest) { editing = true } }
            }
            val pages: @Composable (Modifier) -> Unit = { modifier ->
                Box(modifier.onSizeChanged { room = with(density) { DpSize(it.width.toDp(), it.height.toDp()) } }.then(if (dropping) Modifier else desk.tracked)) {
                    if (arranging) Looked(look) { PageEditor(board.pages[current], look, power, marked) }
                    else HorizontalPager(
                        pager,
                        Modifier.fillMaxSize().graphicsLayer { alpha = 1f - covers.value }.then(if (stage.game == null) Modifier else Modifier.clearAndSetSemantics {}),
                        pageSpacing = 12.dp,
                        beyondViewportPageCount = 1,
                        flingBehavior = fling,
                        userScrollEnabled = preferences.swipes,
                        key = { index -> slate.store.board.value.turning.let { "${Math.floorDiv(index - it.origin, it.pages.size)}:${it.pages[place(index)].id}" } },
                    ) { index ->
                        val page = board.pages[Math.floorMod(index - board.origin, size)]
                        val own = remember(preferences, page.look) { preferences.over(page.look) }
                        val inView by remember(index) { derivedStateOf { index in seen } }
                        val shown = index == pager.settledPage && sheets.stack.isEmpty() && panels.front == null && stage.game == null
                        CompositionLocalProvider(LocalRound provides if (shown) round else 0, LocalShown provides shown, LocalInView provides (inView && sheets.stack.isEmpty() && stage.game == null), LocalScrolls provides (if (preferences.swipes) setOf(Orientation.Horizontal) else emptySet()), LocalSettle provides { scope.launch { pager.settleOn(index) } }) {
                            Looked(own) {
                                Box(Modifier.fillMaxSize().turning(preferences.motion) { pager.currentPage - index + pager.currentPageOffsetFraction }.padding(start = own.margin.dp, end = own.margin.dp, top = own.margin.dp)) {
                                    PageView(page, own, power, state is LinkState.Away, remember { index == pager.settledPage }, if (preferences.side == Side.FLOATING) FLOATING_DOCK else 0.dp) { inView || !pager.isScrollInProgress }
                                }
                            }
                        }
                    }
                    if (!arranging) CompositionLocalProvider(LocalShown provides (stage.game != null && sheets.stack.isEmpty() && panels.front == null)) { GameLayer(stage, preferences, moves) }
                }
            }
            remember(preferences.side, docked) {
                panels.dock = Rect.Zero
                slate.dock = Rect.Zero
            }
            val taken = Modifier.onGloballyPositioned { slate.dock = it.boundsInWindow() }
            val placed = taken.onGloballyPositioned { panels.dock = it.boundsInWindow() }
            val leaving = Modifier.leaving(preferences.side, rest.gone)
            val margined = Modifier.padding(bottom = preferences.margin.dp)
            val playing = board.pages[current].tiles.any { it.kind == Kind.EXTRA_SCREEN }
            val top = if (playing) minOf(EDGE, look.margin.dp) else EDGE
            Box(Modifier.fillMaxSize().offset(shift.first.dp, shift.second.dp).onGloballyPositioned { panels.corner = it.positionInWindow() }.then(remember(rest, preferences.side) { rest.noticing(preferences.side) { pager.isScrollInProgress } }).panelSwipes(panels, !editing, top)) {
                Box(Modifier.fillMaxSize().behind(panels, playing)) {
                    when (preferences.side) {
                        Side.BOTTOM -> Column {
                            pages(Modifier.weight(1f).then(if (docked) Modifier else margined))
                            if (docked) Box(placed) { Box(leaving) { dock(false) } }
                        }
                        Side.TOP -> Column {
                            if (docked) Box(placed) { Box(leaving) { dock(false) } }
                            pages(Modifier.weight(1f).then(margined))
                        }
                        Side.LEFT -> Row {
                            if (docked) Box(taken) { Box(leaving) { dock(true) } }
                            pages(Modifier.weight(1f).then(margined))
                        }
                        Side.RIGHT -> Row {
                            pages(Modifier.weight(1f).then(margined))
                            if (docked) Box(taken) { Box(leaving) { dock(true) } }
                        }
                        Side.FLOATING -> {
                            pages(Modifier.fillMaxSize().then(margined))
                            if (docked) AnimatedContent(peek || arranging, Modifier.align(Alignment.BottomCenter).then(placed).then(leaving), contentAlignment = Alignment.BottomCenter) { whole ->
                                if (whole) dock(false) else bar(false, true) {
                                    VoiceBubble(small = true)
                                    ExtraScreenBubble(state, small = true)
                                    Bubble("Show the dock", "more", small = true) { peek = true }
                                }
                            }
                        }
                        Side.HIDDEN -> {
                            pages(Modifier.fillMaxSize().then(margined))
                            if (peek || arranging) Box(Modifier.align(Alignment.BottomCenter).then(taken)) { dock(false) }
                            else GlyphButton("more", "Show the dock", Modifier.align(Alignment.BottomEnd).then(taken), active = signs.isNotEmpty()) { peek = true }
                        }
                    }
                    if (docked) MomentDock(if (preferences.side == Side.FLOATING || preferences.side == Side.HIDDEN) moments else moments - Moment.COUCH, stage, preferences.side, dockLong, rest.gone, moves)
                }
                if (warm || panels.shown == Panel.PAGE) PulledPanel(panels, Panel.PAGE) {
                    val own = remember(preferences, drop.look) { preferences.over(drop.look) }
                    val inFront = sheets.stack.isEmpty() && panels.front == Panel.PAGE
                    CompositionLocalProvider(LocalRound provides if (inFront) round else 0, LocalShown provides inFront, LocalInView provides inFront) {
                        if (whole.dropped == null) ControlCentre(drop.tiles.first { it.kind == Kind.KEYS }.keys, whole, state, power, moves, { panels.shown == Panel.PAGE }, panels::close)
                        else Looked(own) {
                            Box(Modifier.weight(1f).then(if (dropping) desk.tracked else Modifier)) {
                                if (editing && dropping) PageEditor(drop, own, power, marked)
                                else Box(Modifier.fillMaxSize().padding(start = own.margin.dp, end = own.margin.dp, top = own.margin.dp)) { PageView(drop, own, power, state is LinkState.Away, false, 0.dp) { true } }
                            }
                        }
                    }
                    if (whole.dropped != null) Capsule(Modifier.align(Alignment.CenterHorizontally).padding(top = 8.dp).widthIn(max = LocalConfiguration.current.screenWidthDp.dp - 32.dp)) {
                        Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(4.dp)) {
                            if (editing && dropping) EditTools(drop.id, !phone) { editing = false }
                            else {
                                DockTools(board, state, power, false, goTo, onRest) { editing = true }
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
        if (!night && !aod && couch.open) CouchPage(preferences)
        Looked(if (couch.open) preferences.copy(theme = Theme.DARK, black = true) else preferences) {
            CompositionLocalProvider(LocalRound provides round) { SheetStack(night || aod) }
        }
        if (!night && !aod) RuleDim()
    }
}

private suspend fun PagerState.settleOn(page: Int) = scroll(MutatePriority.PreventUserInput) {
    var gone = 0f
    animate(0f, (page - currentPage - currentPageOffsetFraction) * (layoutInfo.pageSize + layoutInfo.pageSpacing), animationSpec = tween(200)) { now, _ -> gone += scrollBy(now - gone) }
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
private fun PageView(page: Page, preferences: Preferences, power: Power, away: Boolean, whole: Boolean, dock: Dp, due: () -> Boolean) = BoxWithConstraints(Modifier.fillMaxSize()) {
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
    val scrolls = cellHeight * arrangement.rows > maxHeight + GAP
    Box(Modifier.fillMaxSize().then(if (scrolls) Modifier.verticalScroll(rememberScrollState()) else Modifier)) {
        Box(Modifier.fillMaxWidth().height(cellHeight * arrangement.rows - GAP + if (scrolls) dock else 0.dp)) {
            CompositionLocalProvider(LocalScrolls provides if (scrolls) LocalScrolls.current + Orientation.Vertical else LocalScrolls.current) {
                arrangement.tiles.take(ready).forEach { (tile, x, y, w, h) ->
                    key(tile.id) {
                        Box(Modifier.cell(x, y, w, h, cellWidth, cellHeight).then(if (away && tile.kind !in onTablet) faded else Modifier)) { Widget(tile, preferences, power) }
                    }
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
    ConnectionBubble(board, state, upright)
    PowerBubble()
    VoiceBubble()
    CouchBubble(state)
    ExtraScreenBubble(state)
    Bubble("Always-on display", "moon", onClick = onRest)
    Bubble("Screen off", "screenOff") { slate.run(KeyAction.Tool("dark"), goTo) }
    if (!board.preferences.locked) Bubble("Edit page", "edit") { guarded(onEdit) }
    Bubble("Settings", "settings") { guarded { sheets.open(SettingsSheet()) } }
}

@Composable
fun CouchBubble(state: LinkState) {
    val slate = LocalSlate.current
    val off by slate.link.topics.off.value.collectAsStateWithLifecycle()
    if (state is LinkState.Connected && off?.topics?.contains("film") != true) Bubble("Couch remote", "couch") { slate.run(KeyAction.Tool("couch")) {} }
}

@Composable
fun ExtraScreenBubble(state: LinkState, small: Boolean = false) {
    val slate = LocalSlate.current
    val off by slate.link.topics.off.value.collectAsStateWithLifecycle()
    val extra by slate.extraScreen.state.collectAsStateWithLifecycle()
    val mouse by slate.extraScreen.mouse.collectAsStateWithLifecycle()
    if (state is LinkState.Connected && slate.link.topics.offers(Kind.EXTRA_SCREEN, off) && (!small || extra is Extra.On)) Bubble("Extra screen", "monitor", small = small, sign = if (mouse) Sign.MOUSE else Sign.ON.takeIf { extra is Extra.On }) { slate.run(OPEN_EXTRA_SCREEN) {} }
}

@Composable
fun ConnectionBubble(board: Board, state: LinkState, upright: Boolean) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val sheets = LocalSheets.current
    when (state) {
        is LinkState.Away -> {
            Bubble("${state.pc} is disconnected", "refresh", named = true, tint = palette.danger) {
                slate.link.retry()
                sheets.open(SettingsSheet(Section.PC))
            }
            if (slate.link.trust.macs.isNotEmpty()) Bubble("Wake the PC", "power", onClick = slate.bridge::wakeThePc)
        }
        is LinkState.Connected -> if (board.preferences.connection != Connection.HIDDEN) Bubble(
            state.route.title,
            state.route.icon,
            named = !upright && board.preferences.connection == Connection.NAMED && LocalConfiguration.current.screenWidthDp >= 600,
        ) { sheets.open(SettingsSheet(Section.PC)) }
        is LinkState.Connecting -> {
            val late by produceState(false) {
                delay(SLOW_LINK)
                value = true
            }
            if (late) Bubble("Connecting", "wifi", named = true, tint = palette.muted) { sheets.open(SettingsSheet(Section.PC)) }
        }
        else -> Unit
    }
}
