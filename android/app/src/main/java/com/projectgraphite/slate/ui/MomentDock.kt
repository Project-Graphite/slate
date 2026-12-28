package com.projectgraphite.slate.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.Around
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.GameView
import com.projectgraphite.slate.board.MOST_MOMENTS
import com.projectgraphite.slate.board.Moment
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Side
import com.projectgraphite.slate.board.arrivals
import com.projectgraphite.slate.board.following
import com.projectgraphite.slate.board.justPlugged
import com.projectgraphite.slate.board.moments
import com.projectgraphite.slate.board.needs
import com.projectgraphite.slate.board.requests
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.tools.CardButton
import com.projectgraphite.slate.tools.CardEvent
import com.projectgraphite.slate.tools.NoticeCard
import com.projectgraphite.slate.widgets.leaveFace
import com.projectgraphite.slate.widgets.muteMicrophone
import com.projectgraphite.slate.widgets.playFace
import com.projectgraphite.slate.widgets.rememberNowAt
import com.projectgraphite.slate.widgets.title
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.serialization.json.put

private const val SETTLES = 700L
private const val COMES = 260
private val NEXT = 8.dp
private val LIFT = 6.dp

fun Slate.keepAway(moment: Moment) {
    val quiet = { on: Boolean -> store.change { it.copy(preferences = it.preferences.run { copy(quietMoments = if (on) quietMoments - moment.name + moment.name else quietMoments - moment.name) }) } }
    if (quiet(true)) cards.say(NoticeCard("${moment.title} will no longer appear automatically", "Restore it in Settings under “Dock and pages”.", tag = "moment:${moment.name}", buttons = listOf(CardButton("Undo")))) { event ->
        if (event is CardEvent.Pressed) quiet(false)
        true
    }
}

@Composable
private fun <T> rememberSettled(wanted: List<T>, still: () -> Boolean): List<T> {
    var kept by remember { mutableStateOf(emptyList<T>()) }
    LaunchedEffect(wanted) {
        delay(SETTLES)
        snapshotFlow(still).first { it }
        kept = wanted
    }
    return kept
}

@Composable
fun rememberFollowing(preferences: Preferences, slow: Boolean): Map<String, Int> {
    val topics = LocalSlate.current.link.topics
    val look = { topics.following(preferences.moments, preferences.gamePage, slow) }
    val following by remember(preferences.moments, preferences.gamePage, slow) {
        with(topics) { combine(listOf(off, games, front, privacy, discord).map { it.value }) {} }.map { look() }.distinctUntilChanged()
    }.collectAsStateWithLifecycle(remember { look() })
    return following
}

@Composable
fun rememberMoments(board: Board, state: LinkState, page: GameView, still: () -> Boolean): List<Moment> {
    val slate = LocalSlate.current
    val topics = slate.link.topics
    val now = rememberNowAt(60_000)
    val aside by slate.putAside.collectAsStateWithLifecycle()
    val quiet = board.preferences.quietMoments
    val look = {
        if (!board.preferences.moments || state !is LinkState.Connected) emptyList()
        else topics.moments(topics.needs(board, emptyList(), 0, Around(now, aside = aside)), page, slate.opened).filter { it.name !in quiet }.take(MOST_MOMENTS)
    }
    val wanted by remember(board.preferences, state, page, now, aside, slate.opened) {
        with(topics) { combine(listOf(off, asking, games, front, privacy, discord, downloads, plugged, capture, calls.going, film).map { it.value }) {} }.map { look() }.distinctUntilChanged()
    }.collectAsStateWithLifecycle(remember { look() })
    return rememberSettled(wanted, still)
}

fun besideDock(side: Side, along: Dp, dock: Dp, count: Int): Dp? {
    val one = if (side == Side.FLOATING) 40.dp else 52.dp
    return ((along - dock) / 2 - NEXT).takeIf { side != Side.HIDDEN && dock > 0.dp && it >= one * count + 6.dp + NEXT }
}

@Composable
fun MomentDock(moments: List<Moment>, stage: GameStage, side: Side, dock: Dp, gone: () -> Float, moves: Boolean) {
    val slate = LocalSlate.current
    val there = moments.isNotEmpty()
    val come = remember { Animatable(if (there) 1f else 0f) }
    LaunchedEffect(there, moves) {
        val goal = if (there) 1f else 0f
        if (moves) come.animateTo(goal, tween(COMES, easing = FastOutSlowInEasing)) else come.snapTo(goal)
    }
    DisposableEffect(there) { onDispose { slate.momentDock = Rect.Zero } }
    val shown = lastly(moments.takeIf { there }).orEmpty()
    val seen by remember { derivedStateOf { come.value > 0f } }
    if (there || seen) BoxWithConstraints(Modifier.fillMaxSize()) {
        val upright = side == Side.LEFT || side == Side.RIGHT
        val free = besideDock(side, if (upright) maxHeight else maxWidth, dock, shown.size)
        val inBar = free != null && side != Side.FLOATING
        val place = if (free == null) Modifier.align(if (side == Side.LEFT) Alignment.BottomStart else if (side == Side.RIGHT) Alignment.BottomEnd else Alignment.BottomCenter).padding(
            start = if (side == Side.LEFT) BAR + NEXT else 0.dp,
            end = if (side == Side.RIGHT) BAR + NEXT else 0.dp,
            bottom = LIFT + if (side == Side.BOTTOM) BAR else if (side == Side.FLOATING) FLOATING_DOCK else 0.dp,
        ) else when (side) {
            Side.LEFT -> Modifier.align(Alignment.TopStart).size(BAR, free).wrapContentSize(Alignment.BottomCenter)
            Side.RIGHT -> Modifier.align(Alignment.TopEnd).size(BAR, free).wrapContentSize(Alignment.BottomCenter)
            Side.TOP -> Modifier.align(Alignment.TopStart).size(free, BAR).wrapContentSize(Alignment.CenterEnd)
            Side.BOTTOM -> Modifier.align(Alignment.BottomStart).size(free, BAR).wrapContentSize(Alignment.CenterEnd)
            else -> Modifier.align(Alignment.BottomStart).padding(bottom = LIFT).width(free).wrapContentWidth(Alignment.End)
        }
        Capsule(
            place.onGloballyPositioned { slate.momentDock = if (there && !inBar) it.boundsInWindow() else Rect.Zero }
                .leaving(if (inBar) side else Side.FLOATING) { maxOf(1f - come.value, gone()) }
                .graphicsLayer { alpha = minOf(come.value, 1f - gone()) * if (inBar) 1f else 0.9f },
            upright = upright && inBar,
        ) {
            Moment.entries.forEach { moment ->
                key(moment) {
                    AnimatedVisibility(
                        moment in shown,
                        enter = if (!moves) EnterTransition.None else fadeIn(tween(COMES)) + if (upright && inBar) expandVertically(tween(COMES)) else expandHorizontally(tween(COMES)),
                        exit = if (!moves) ExitTransition.None else fadeOut(tween(COMES / 2)) + if (upright && inBar) shrinkVertically(tween(COMES)) else shrinkHorizontally(tween(COMES)),
                    ) { MomentButton(moment, stage, !inBar) { slate.keepAway(moment) } }
                }
            }
        }
    }
}

@Composable
private fun MomentButton(moment: Moment, stage: GameStage, small: Boolean, onHold: () -> Unit) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val topics = slate.link.topics
    val button = @Composable { name: String, icon: String, active: Boolean, act: () -> Unit ->
        Bubble(name, icon, active = active, tint = if (moment == Moment.LEAVE) palette.danger else palette.ink, small = small, onHold = onHold, onClick = act)
    }
    when (moment) {
        Moment.ANSWER -> {
            pcData(topics.asking)
            val asked = topics.requests(slate.putAside.collectAsStateWithLifecycle().value, slate.link.pcNow()).firstOrNull()
            button(asked?.title ?: moment.title, asked?.icon?.ifEmpty { null } ?: moment.icon, false) { slate.putAside.update { it - asked?.name.orEmpty() } }
        }
        Moment.MUTE -> {
            val discord = pcData(topics.discord)?.takeIf { it.call != null }
            val (muted, expect) = expecting(discord?.mute ?: pcData(topics.sound)?.input?.muted ?: false)
            button(if (muted) "Unmute yourself" else "Mute yourself", if (muted) "micOff" else moment.icon, muted) {
                expect(!muted) { if (discord != null) slate.perform("discord.mute") else slate.muteMicrophone(!muted) }
            }
        }
        Moment.LEAVE -> {
            val discord = pcData(topics.discord)?.takeIf { it.call != null }
            val calls = pcData(topics.calls.going)
            button(moment.title, moment.icon, false) {
                if (discord != null) slate.act("discord.leave")
                else leaveFace(calls).let { face -> face.sheet?.let(sheets::open) ?: calls?.singleOrNull()?.let { call -> slate.act("call.leave") { put("call", call.id) } } }
            }
        }
        Moment.FILM -> {
            val (icon, name) = playFace(pcData(topics.film)?.playing)
            button(name, icon, false) { slate.act("film.press") { put("what", "play") } }
        }
        Moment.COUCH -> button(moment.title, moment.icon, false) { slate.couch.update { it.turned(true) } }
        Moment.CLIP -> button("Save the last ${pcData(topics.capture)?.seconds ?: 0} seconds", moment.icon, false) { slate.act("capture.clip") }
        Moment.DRIVE -> {
            pcData(topics.plugged)
            val drive = topics.justPlugged(slate.link.pcNow()).firstOrNull()
            button("Eject ${drive?.name.orEmpty()}", moment.icon, false) { slate.act("plugged.eject") { put("drive", drive?.id) } }
        }
        Moment.DOWNLOAD -> {
            pcData(topics.downloads)
            val landed = topics.arrivals.firstOrNull { it.opens && it.id !in slate.opened }
            button("${if (landed?.game == true) "Play" else "Open"} ${landed?.title.orEmpty()}", if (landed?.game == true) "play" else moment.icon, false) {
                if (landed != null) {
                    slate.opened += landed.id
                    slate.act("downloads.open") { put("id", landed.id) }
                }
            }
        }
        Moment.GAME_PAGE -> button(moment.title, moment.icon, false, stage::bring)
        Moment.GUIDE -> {
            val running = pcData(topics.games)?.running
            button("Guides for ${running?.name.orEmpty()}", moment.icon, false) { running?.id?.let { sheets.open(GuideSheet(it, running.name)) } }
        }
    }
}
