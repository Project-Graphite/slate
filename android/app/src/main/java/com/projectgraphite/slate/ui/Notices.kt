package com.projectgraphite.slate.ui

import android.os.SystemClock
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerId
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.platform.LocalAccessibilityManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.dismiss
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.R
import com.projectgraphite.slate.board.CardPlace
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Theme
import com.projectgraphite.slate.tools.Area
import com.projectgraphite.slate.tools.CardEvent
import com.projectgraphite.slate.tools.CardTone
import com.projectgraphite.slate.tools.Lifted
import com.projectgraphite.slate.tools.NoticeCard
import com.projectgraphite.slate.tools.Popped
import com.projectgraphite.slate.tools.at
import com.projectgraphite.slate.tools.lifts
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlin.math.abs

private const val FADE = 0.16f
private const val LONGEST_FRAME = 0.03f
private const val STILL = 600L
private const val HOVER = 2_000L
private const val TICK = 100L
private const val LONGEST_REPLY = 2_000
private const val RESULT_SECONDS = 4
private val SLIDE = 16.dp
private val BETWEEN = 8.dp
private val WIDEST = 396.dp
private val ROW = 34.dp
private val keyShape = RoundedCornerShape(8.dp)
private val pcCard = Palette(
    background = Color(0xFF1A1A1E), surface = Color(0xFF24242A), raised = Color(0xFF33333A), outline = Color(0xFF45454E),
    ink = Color(0xFFD0D0D6), muted = Color(0xFFA6A6B0),
)

@Stable
class Fingers {
    private val down = mutableStateMapOf<PointerId, Offset>()

    val any get() = down.isNotEmpty()

    fun on(area: Area) = down.values.any { area.holds(it.x, it.y) }

    suspend fun follow(id: PointerId, at: Offset, pressed: Boolean) {
        down[id] = at
        if (pressed) return
        delay(STILL)
        down.remove(id)
    }
}

fun Modifier.followed(by: Fingers) = pointerInput(by) {
    coroutineScope {
        awaitPointerEventScope {
            while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { launch { by.follow(it.id, it.position, it.pressed) } }
        }
    }
}

@Stable
private class Seat(popped: Popped) {
    val id = popped.id
    var popped by mutableStateOf(popped)
    var wide by mutableIntStateOf(0)
    var tall by mutableIntStateOf(0)
    var goal by mutableStateOf<Float?>(null)
    var lift by mutableFloatStateOf(0f)
    var seen by mutableFloatStateOf(0f)
    var aside by mutableFloatStateOf(0f)
    var leaves by mutableStateOf(false)
    var replies by mutableStateOf<Int?>(null)
    var stillSince = 0L

    fun area(room: Area, place: CardPlace, lift: Float) = room.at(place, wide.toFloat(), tall.toFloat(), lift)
}

private data class Aim(val seat: Seat, val lift: Float, val seen: Float)

private fun List<Seat>.aims(room: Area, place: CardPlace, gap: Float, fingers: Fingers, shows: (NoticeCard) -> Boolean): List<Aim> {
    val order = if (filterNot(Seat::leaves).sumOf { it.tall.toDouble() + gap } - gap > room.high) sortedBy { !it.popped.card.urgent } else this
    val touched = order.any { it.seen > 0f && !it.leaves && fingers.on(it.area(room, place, it.lift)) }
    return order.zip(lifts(order.map { Lifted(it.tall.toFloat(), it.goal, it.leaves) }, gap, touched)) { seat, lift ->
        val fits = lift == 0f || lift + seat.tall <= room.high
        val free = seat.seen > 0f || !fingers.on(seat.area(room, place, lift))
        Aim(seat, lift, if (!seat.leaves && seat.tall > 0 && shows(seat.popped.card) && fits && free) 1f else 0f)
    }
}

private fun Aim.approach(passed: Float, shown: Boolean): Boolean {
    val before = seat.seen to seat.lift
    val more = passed / FADE
    seat.goal = lift
    if (before.first == 0f) seat.lift = lift
    seat.seen = if (!shown && !seat.leaves) 0f else seat.seen + (seen - seat.seen).coerceIn(-more, more)
    seat.lift += (lift - seat.lift) * (more * 3).coerceAtMost(1f)
    if (abs(lift - seat.lift) < 0.5f) seat.lift = lift
    if (before.first == 0f && seat.seen > 0f || before.first > 0f && before.second != seat.lift) seat.stillSince = SystemClock.uptimeMillis()
    return seat.seen != seen || seat.lift != lift
}

@Composable
fun NoticeCards(preferences: Preferences, room: Area, fingers: Fingers, shows: (NoticeCard) -> Boolean) {
    val slate = LocalSlate.current
    val stack by slate.cards.stack.collectAsStateWithLifecycle()
    val seats = remember { mutableStateListOf<Seat>() }
    LaunchedEffect(stack.shown) {
        seats.forEach { seat ->
            val now = stack.shown.firstOrNull { it.id == seat.id }
            if (now == null) seat.leaves = true
            else {
                if (now.card.buttons != seat.popped.card.buttons) seat.stillSince = SystemClock.uptimeMillis()
                if (seat.replies?.let { now.card.buttons.getOrNull(it)?.replies } != true) seat.replies = null
                seat.popped = now
            }
        }
        seats += stack.shown.filter { shown -> seats.none { it.id == shown.id } }.map(::Seat)
    }
    if (seats.isEmpty()) return
    val place = preferences.noticePlace
    val palette = if (preferences.theme == Theme.EINK || preferences.theme == Theme.CONTRAST) LocalPalette.current else pcCard
    val visible by rememberUpdatedState(shows)
    val density = LocalDensity.current
    CompositionLocalProvider(LocalDensity provides remember(density) { Density(density.density * density.fontScale) }, LocalPalette provides palette) {
        val gap = with(LocalDensity.current) { BETWEEN.toPx() }
        LaunchedEffect(room, place, gap, preferences.theme) {
            val pace = if (preferences.theme == Theme.EINK) 0f else currentCoroutineContext()[MotionDurationScale]?.scaleFactor ?: 1f
            while (true) {
                var aims = seats.aims(room, place, gap, fingers, visible)
                var before = withFrameNanos { it }
                do {
                    val moves = withFrameNanos { now ->
                        val passed = if (pace == 0f) FADE else ((now - before) / 1e9f).coerceAtMost(LONGEST_FRAME) / pace
                        before = now
                        aims = seats.aims(room, place, gap, fingers, visible)
                        aims.map { it.approach(passed, visible(it.seat.popped.card)) }.any { it }
                    }
                    seats.removeAll { it.leaves && it.seen == 0f }
                } while (moves)
                snapshotFlow { seats.aims(room, place, gap, fingers, visible) }.first { it != aims }
            }
        }
        Layout({ seats.forEach { seat -> key(seat.id) { SeatedCard(seat) { fingers.on(seat.area(room, place, seat.lift)) } } } }, Modifier.fillMaxSize()) { cards, constraints ->
            val within = Constraints(maxWidth = minOf(WIDEST.roundToPx(), room.wide.toInt().coerceAtLeast(0)), maxHeight = room.high.toInt().coerceAtLeast(0))
            val laid = cards.map { card ->
                val seat = card.layoutId as Seat
                seat to card.measure(within).also {
                    seat.wide = it.width
                    seat.tall = it.height
                }
            }
            layout(constraints.maxWidth, constraints.maxHeight) {
                laid.forEach { (seat, card) ->
                    if (seat.seen == 0f) return@forEach
                    val hidden = (1f - seat.seen).let { it * it * it }
                    val at = room.at(place, card.width.toFloat(), card.height.toFloat(), seat.lift)
                    val across = hidden * SLIDE.toPx() * place.across + seat.aside
                    val down = if (place.across != 0) 0f else hidden * SLIDE.toPx() * if (place.above) -1 else 1
                    card.placeWithLayer((at.left + across).toInt(), (at.top + down).toInt()) { alpha = (1f - hidden) * (1f - abs(seat.aside) / card.width).coerceIn(0f, 1f) }
                }
            }
        }
    }
}

@Composable
private fun SeatedCard(seat: Seat, touched: () -> Boolean) {
    val cards = LocalSlate.current.cards
    val popped = seat.popped
    val card = popped.card
    val stays = card.stays(RESULT_SECONDS)
    val slower = LocalAccessibilityManager.current
    val owner = LocalLifecycleOwner.current
    val tell = { event: CardEvent -> if (seat.popped.heard(event)) cards.close(seat.id) }
    LaunchedEffect(popped.said, stays) {
        var left = stays?.let { slower?.calculateRecommendedTimeoutMillis(it, true, true, card.acts) ?: it } ?: return@LaunchedEffect
        owner.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (left > 0) {
                delay(TICK)
                if (touched() || seat.replies != null) left = maxOf(left, HOVER) else if (seat.seen == 1f) left -= TICK
            }
            cards.close(seat.id)
        }
    }
    CardPicture(
        card,
        seat.replies,
        Modifier.layoutId(seat)
            .draggable(
                rememberDraggableState { seat.aside += it }, Orientation.Horizontal,
                onDragStopped = { speed -> if (abs(seat.aside) > seat.wide / 3f || abs(speed) > seat.wide * 3f) tell(CardEvent.Closed) else seat.aside = 0f },
            )
            .semantics {
                liveRegion = LiveRegionMode.Polite
                dismiss { tell(CardEvent.Closed); true }
            },
        { seat.replies = it },
    ) { event -> if (event == CardEvent.Closed || SystemClock.uptimeMillis() - seat.stillSince >= STILL) tell(event) }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun CardPicture(card: NoticeCard, replies: Int?, modifier: Modifier = Modifier, reply: (Int?) -> Unit = {}, tell: (CardEvent) -> Unit = {}) {
    val palette = LocalPalette.current
    val font = LocalFont.current
    val shape = RoundedCornerShape(12.dp)
    val style = { size: Float, high: Float, weight: FontWeight -> TextStyle(fontFamily = font, fontSize = size.sp, lineHeight = high.sp, fontWeight = weight, textDirection = TextDirection.Content) }
    val label = style(14f, 18.6f, FontWeight.Normal)
    BackHandler(replies != null) { reply(null) }
    Box(
        modifier.clip(shape).background(palette.surface).border(1.dp, palette.outline, shape)
            .clickable(remember { MutableInteractionSource() }, LocalIndication.current.takeIf { card.opens }, card.opens || !card.lasts, if (card.opens) "Open" else "Close") { tell(if (card.opens) CardEvent.Opened else CardEvent.Closed) },
    ) {
        Row(Modifier.verticalScroll(rememberScrollState()).padding(14.dp), Arrangement.spacedBy(12.dp)) {
            ToneSign(card.tone)
            Column(Modifier.weight(1f, fill = false).then(if (replies == null) Modifier else Modifier.fillMaxWidth())) {
                Column(Modifier.heightIn(min = 36.dp)) {
                    Row(Modifier.padding(end = if (card.acts) 30.dp else 0.dp, bottom = 2.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                        if (card.icon.isNotEmpty()) Glyph(card.icon, tint = palette.muted, size = 14.dp)
                        else Image(painterResource(R.drawable.ic_mark), null, Modifier.size(14.dp).requiredSize(36.dp), colorFilter = ColorFilter.tint(palette.muted))
                        Text(card.from, color = palette.muted, style = style(12.5f, 16.6f, FontWeight.Normal), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    if (card.title.isNotEmpty()) Text(card.title, color = palette.ink, style = style(15f, 20f, FontWeight.SemiBold), maxLines = if (card.whole) Int.MAX_VALUE else 2, overflow = TextOverflow.Ellipsis)
                    if (card.text.isNotEmpty()) Text(card.text, color = if (card.title.isEmpty()) palette.ink else palette.muted, style = label, maxLines = if (card.whole) Int.MAX_VALUE else 4, overflow = TextOverflow.Ellipsis)
                }
                if (replies != null) Replies(card, label) { tell(CardEvent.Pressed(replies, it)) }
                else if (card.buttons.isNotEmpty()) FlowRow(Modifier.padding(top = 10.dp), Arrangement.spacedBy(BETWEEN), Arrangement.spacedBy(BETWEEN)) {
                    card.buttons.forEachIndexed { index, button ->
                        CardKey(button.label, label, holds = button.holds) { if (button.replies) reply(index) else tell(CardEvent.Pressed(index)) }
                    }
                }
            }
        }
        if (card.acts) {
            val touch = remember { MutableInteractionSource() }
            val pressed by touch.collectIsPressedAsState()
            Box(
                Modifier.align(Alignment.TopEnd).padding(4.dp).size(30.dp).clip(keyShape).background(if (pressed) palette.outline else Color.Transparent)
                    .clickable(touch, null, role = Role.Button) { tell(CardEvent.Closed) }.semantics { contentDescription = "Close" },
                Alignment.Center,
            ) { Glyph("close", tint = palette.muted, size = 15.dp) }
        }
    }
}

@Composable
private fun ToneSign(tone: CardTone) {
    val palette = LocalPalette.current
    val (sign, hue) = when (tone) {
        CardTone.DONE -> "check" to palette.positive
        CardTone.PROBLEM -> "warning" to palette.warning
        CardTone.NEWS -> "bell" to palette.ink
        CardTone.ASKS -> "question" to palette.warning
    }
    Box(Modifier.size(36.dp).background(hue.copy(alpha = 0.16f), CircleShape), Alignment.Center) { Glyph(sign, tint = hue, size = 19.dp) }
}

@Composable
private fun CardKey(text: String, style: TextStyle, modifier: Modifier = Modifier, holds: Boolean = false, alone: Boolean = true, onClick: () -> Unit) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val touch = remember { MutableInteractionSource() }
    val pressed by touch.collectIsPressedAsState()
    Box(
        modifier.height(ROW).clip(keyShape).background(if (pressed) palette.outline else palette.raised)
            .then(if (holds) Modifier.heldDown(palette.ink, onTapped = { slate.notify("Hold it a little longer") }, onHeld = onClick) else Modifier.clickable(touch, null, role = Role.Button, onClick = rememberPress(onClick)))
            .border(1.dp, palette.outline, keyShape).padding(horizontal = if (alone) 14.dp else 12.dp),
        if (alone) Alignment.Center else Alignment.CenterStart,
    ) { Text(text, color = palette.ink, style = style, maxLines = 1, overflow = TextOverflow.Ellipsis) }
}

@Composable
private fun Replies(card: NoticeCard, style: TextStyle, send: (String) -> Unit) {
    val palette = LocalPalette.current
    val focus = remember { FocusRequester() }
    var said by remember { mutableStateOf("") }
    val finish: () -> Unit = { if (said.isBlank()) focus.requestFocus() else send(said.trim()) }
    LaunchedEffect(focus) { focus.requestFocus() }
    Column(Modifier.padding(top = 10.dp), Arrangement.spacedBy(BETWEEN)) {
        card.choices.forEach { one -> CardKey(one, style, Modifier.fillMaxWidth(), alone = false) { send(one) } }
        Row(horizontalArrangement = Arrangement.spacedBy(BETWEEN)) {
            BasicTextField(
                said,
                { said = it.take(LONGEST_REPLY) },
                Modifier.weight(1f).height(ROW).focusRequester(focus).background(palette.background, keyShape).border(1.dp, palette.outline, keyShape).padding(horizontal = 10.dp),
                singleLine = true,
                textStyle = style.copy(color = palette.ink),
                cursorBrush = SolidColor(palette.ink),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
                keyboardActions = KeyboardActions(onSend = { finish() }),
                decorationBox = { field -> Box(contentAlignment = Alignment.CenterStart) { field() } },
            )
            CardKey("Send", style, onClick = finish)
        }
    }
}
