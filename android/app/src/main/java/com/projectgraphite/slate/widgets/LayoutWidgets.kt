package com.projectgraphite.slate.widgets

import androidx.compose.foundation.layout.offset
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.SideEffect
import com.projectgraphite.slate.ui.touches
import com.projectgraphite.slate.ui.LocalGap
import com.projectgraphite.slate.board.shownInUse
import com.projectgraphite.slate.board.seat
import com.projectgraphite.slate.board.inUse
import com.projectgraphite.slate.board.candidates
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.InUseRow
import com.projectgraphite.slate.board.get
import androidx.compose.runtime.key
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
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
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.board.Motion
import com.projectgraphite.slate.board.PAGE_LABELS
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.STACK_DOTS
import com.projectgraphite.slate.board.STACK_ORDER
import com.projectgraphite.slate.board.STACK_TURN
import com.projectgraphite.slate.board.TITLE_ALIGN
import com.projectgraphite.slate.board.Theme
import com.projectgraphite.slate.board.TITLE_SIZE
import com.projectgraphite.slate.board.TITLE_WORDS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.pagesOf
import com.projectgraphite.slate.board.turnTo
import com.projectgraphite.slate.board.turnToWhatMatters
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.board.visible
import com.projectgraphite.slate.tools.StackSignals
import com.projectgraphite.slate.ui.clocks
import com.projectgraphite.slate.tools.mattering
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.CardShape
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Fitted
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalGoTo
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalScrolls
import com.projectgraphite.slate.ui.LocalSettle
import com.projectgraphite.slate.ui.LocalShown
import com.projectgraphite.slate.ui.LocalTile
import com.projectgraphite.slate.ui.TileSheet
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.glyph
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.settleOn
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch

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
    val discord by slate.link.topics.discord.value.collectAsStateWithLifecycle()
    val media by slate.link.topics.media.value.collectAsStateWithLifecycle()
    val batteries by slate.link.topics.batteries.value.collectAsStateWithLifecycle()
    val events = rememberAgenda()
    val now = rememberNowAt(30_000)
    return StackSignals(
        eventSoon = events.any { !it.task && !it.allDay && it.starts < now.plusMinutes(15) && it.ends > now },
        timing = clocks()?.timing == true,
        calling = discord?.call != null,
        playing = media?.playing == true,
        batteryLow = batteries?.any { !it.hidden && !it.away && it.level <= (it.warn ?: board.preferences.lowBattery) && it.charging != true } == true,
    )
}

@Composable
fun StackWidget(tile: Tile, preferences: Preferences, tablet: Power) {
    if (tile.stack.isEmpty()) return Card(title = "Stack", detail = TileSheet(tile.id, tile.kind)) { Hint("Tap to add widgets") }
    val palette = LocalPalette.current
    val shown = LocalShown.current
    val child = tile.visible()
    val index = tile.stack.indexOfFirst { it.id == child.id }
    val step = { by: Int -> tile.turnTo(tile.stack[Math.floorMod(index + by, tile.stack.size)]) }
    val current by rememberUpdatedState(step)
    val important = mattering(tile.stack.map { it.kind }, stackSignals(tile))?.let(tile.stack::get)
    LaunchedEffect(important?.id) { tile.turnToWhatMatters(important) }
    val pager = rememberPagerState(index) { tile.stack.size }
    val turned by rememberUpdatedState { at: Int -> if (at != index) tile.stack.getOrNull(at)?.let(tile::turnTo) }
    LaunchedEffect(pager, index) {
        if (pager.targetPage == index) return@LaunchedEffect
        if (preferences.motion == Motion.NONE || preferences.theme == Theme.EINK) pager.scrollToPage(index) else pager.animateScrollToPage(index)
    }
    LaunchedEffect(pager) {
        snapshotFlow { pager.currentPage.takeUnless { pager.isScrollInProgress } }.drop(1).collect { it?.let(turned) }
    }
    val scope = rememberCoroutineScope()
    val whole = LocalSettle.current
    val scrolls = if (tile.stack.size > 1) LocalScrolls.current + Orientation.Horizontal else LocalScrolls.current
    val every = tile[STACK_TURN].toLong()
    LaunchedEffect(tile.id, child.id, every, shown, important?.id) {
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
        HorizontalPager(pager, Modifier.weight(1f).fillMaxWidth().clip(CardShape), pageSpacing = LocalGap.current, key = { tile.stack[it].id }) { at ->
            CompositionLocalProvider(LocalShown provides (shown && at == index), LocalScrolls provides scrolls, LocalSettle provides { whole(); scope.launch { pager.settleOn(at) } }) {
                Widget(tile.stack[at].copy(x = tile.x, y = tile.y, w = tile.w, h = tile.h), preferences, tablet)
            }
        }
        if (tile.shows(STACK_DOTS) && tile.stack.size > 1) Row(Modifier.padding(top = 4.dp), Arrangement.spacedBy(6.dp)) {
            repeat(tile.stack.size) { Box(Modifier.size(5.dp).background(if (it == index) palette.accent else palette.faint, CircleShape)) }
        }
    }
}

@Composable
fun InUseWidget(tile: Tile, preferences: Preferences, tablet: Power) {
    val slate = LocalSlate.current
    val topics = slate.link.topics
    val board by slate.store.board.collectAsStateWithLifecycle()
    val found by remember(board) { topics.inUse(board) }.collectAsStateWithLifecycle(remember(board) { topics.candidates(board) })
    val touched = remember { mutableStateOf(false) }
    val kept = LocalShown.current || slate.sheets.stack.isNotEmpty()
    val row = remember { InUseRow() }
    val gap = LocalGap.current
    BoxWithConstraints(Modifier.fillMaxSize().touches(touched)) {
        val across = (maxWidth / 300.dp).toInt().coerceAtLeast(1)
        val room = across * (maxHeight / 180.dp).toInt().coerceAtLeast(1)
        val cards = remember(found, across, room, kept, touched.value) { row.show(found, across, room, kept, touched.value) }
        SideEffect { shownInUse[tile.id] = cards }
        if (cards.isEmpty()) return@BoxWithConstraints Card(title = Kind.IN_USE.title) { Hint("Nothing is in use") }
        val columns = minOf(across, cards.size)
        val width = (maxWidth + gap) / columns
        cards.forEachIndexed { at, card ->
            val (column, place, rows) = seat(at, cards.size, columns)
            val height = (maxHeight + gap) / rows
            key(card.id) { Box(Modifier.offset(width * column, height * place).size(width - gap, height - gap)) { Widget(card, preferences, tablet) } }
        }
    }
}

@Composable
fun PagesWidget(tile: Tile) {
    val board by LocalSlate.current.store.board.collectAsStateWithLifecycle()
    val palette = LocalPalette.current
    val goTo = LocalGoTo.current
    val here = board.pages.firstOrNull { page -> page.tiles.any { known -> known.withStacked.any { it.id == tile.id } } }?.id
    val pages = tile.pagesOf(board)
    val labels = tile[PAGE_LABELS]
    Card(padding = 6.dp) {
        if (pages.isEmpty()) return@Card Hint("No matching pages")
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val height = { columns: Int -> (maxHeight + 6.dp) / ((pages.size + columns - 1) / columns) - 6.dp }
            val wide = (maxWidth / 104.dp).toInt().coerceIn(1, pages.size)
            val pictured = labels == "icons" || labels != "names" && height(wide) < 30.dp
            val columns = if (!pictured) wide else (1..pages.size).maxBy { minOf((maxWidth + 6.dp) / it - 6.dp, height(it)) }
            val glyph = if (pictured) minOf((maxWidth + 6.dp) / columns - 6.dp, height(columns), 24.dp) * 0.84f else 20.dp
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(6.dp)) {
                pages.chunked(columns).forEach { row ->
                    Row(Modifier.fillMaxWidth().weight(1f), Arrangement.spacedBy(6.dp)) {
                        row.forEach { page ->
                            val lit = page.id == here
                            val ink = if (lit) palette.onInk else palette.ink
                            Row(
                                Modifier.weight(1f).fillMaxHeight().clip(ControlShape).background(if (lit) palette.accent else palette.raised)
                                    .clickable(onClickLabel = page.name, onClick = rememberPress { goTo(page.id) }).padding(horizontal = if (pictured) 0.dp else 6.dp),
                                Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
                                Alignment.CenterVertically,
                            ) {
                                if (labels != "names") Glyph(board.glyph(page), tint = ink, size = glyph, description = page.name)
                                if (!pictured) Fitted(page.name, color = ink, style = Type.label, textAlign = TextAlign.Center)
                            }
                        }
                        repeat(columns - row.size) { Box(Modifier.weight(1f)) }
                    }
                }
            }
        }
    }
}
