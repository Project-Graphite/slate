package com.projectgraphite.slate.ui

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.runtime.MutableState
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector1D
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.MarqueeSpacing
import androidx.compose.foundation.background
import androidx.compose.foundation.basicMarquee
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.positionChangeIgnoreConsumed
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Edges
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.drawscope.DrawStyle
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.pointer.PointerEventTimeoutCancellationException
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.text.style.TextOverflow
import com.projectgraphite.slate.board.HEADING
import com.projectgraphite.slate.board.LOOK
import com.projectgraphite.slate.board.MARK_PICTURE
import com.projectgraphite.slate.board.MARK_TEXT
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.offset
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.currentStateAsState
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.sign

val CardShape @Composable get() = RoundedCornerShape(LocalCorners.current)
val ControlShape @Composable get() = RoundedCornerShape(LocalCorners.current * 0.75f)
val LocalRound = compositionLocalOf { 0 }
val LocalShown = compositionLocalOf { true }
val LocalInView = compositionLocalOf { false }
val LocalScrolls = compositionLocalOf { emptySet<Orientation>() }
val LocalSettle = compositionLocalOf { {} }

@Composable
fun onScreen(): Boolean {
    val state by LocalLifecycleOwner.current.lifecycle.currentStateAsState()
    return LocalShown.current && state.isAtLeast(Lifecycle.State.RESUMED)
}
val LocalTile = staticCompositionLocalOf<Tile?> { null }
private const val HOLD_MILLIS = 650
const val SOUND_RISES = 60
const val SOUND_FALLS = 320
private const val ROLL_AFTER = 2_500
private val ROLL_GAP = 48.dp
private val ROLL_SPEED = 40.dp
private val FADE = 28.dp
private val SHORT_CARD = 96.dp
private const val AT_REST = 60_000L
private const val MARK_SIDE = 384
private val CAP = 28.dp
val HANDLE_REACH = 28.dp
private const val ECHO = 300L
private const val ANSWER = 2_000L

@Composable
fun Glyph(name: String, modifier: Modifier = Modifier, tint: Color = LocalContentColor.current, size: Dp = 22.dp, description: String? = null) {
    val own = name.removePrefix(MARK_PICTURE).takeIf { it != name }
    val letters = name.removePrefix(MARK_TEXT).takeIf { it != name }
    if (letters != null) Box(modifier.size(size), Alignment.Center) {
        val height = with(LocalDensity.current) { (size * if (letters.codePointCount(0, letters.length) > 1) 0.62f else 0.82f).toSp() }
        Text(letters, color = tint, style = Type.strong.copy(fontSize = height, lineHeight = height), maxLines = 1, softWrap = false)
    } else if (own != null) {
        val picture = rememberPicture(own, side = MARK_SIDE)
        if (picture == null) Icon(Icons["image"], description, modifier.size(size), tint)
        else Image(picture, description, modifier.size(size).clip(RoundedCornerShape(size / 5)))
    } else Icon(Icons[name], description, modifier.size(size), tint)
}

@Composable
fun Line(text: String, modifier: Modifier = Modifier, style: TextStyle = Type.body, color: Color = LocalPalette.current.ink) {
    var cut by remember(text) { mutableStateOf(false) }
    val round = if (cut) LocalRound.current else 0
    key(round) {
        var rolls by remember(text) { mutableStateOf(round != 0) }
        var length by remember(text) { mutableIntStateOf(0) }
        if (rolls && length > 0) {
            val rolling = with(LocalDensity.current) { ROLL_AFTER + ((length.toDp() + ROLL_GAP) / ROLL_SPEED * 1_000).toLong() }
            LaunchedEffect(text) {
                delay(rolling)
                rolls = false
            }
        }
        Text(
            text,
            if (rolls) modifier.fadesAtTheEnd { length }.basicMarquee(1, initialDelayMillis = ROLL_AFTER, spacing = MarqueeSpacing(ROLL_GAP), velocity = ROLL_SPEED) else modifier,
            color = color,
            style = style,
            maxLines = 1,
            overflow = if (rolls) TextOverflow.Clip else TextOverflow.Ellipsis,
            onTextLayout = { if (rolls) length = it.size.width else cut = it.hasVisualOverflow },
        )
    }
}

private fun Modifier.fadesAtTheEnd(length: () -> Int) = graphicsLayer { compositingStrategy = if (length() > size.width) CompositingStrategy.Offscreen else CompositingStrategy.Auto }.drawWithContent {
    drawContent()
    if (length() > size.width) drawRect(Brush.horizontalGradient(listOf(Color.Black, Color.Transparent), size.width - minOf(FADE.toPx(), size.width / 4), size.width), blendMode = BlendMode.DstIn)
}

@Composable
fun Modifier.cardSurface(back: Color = LocalPalette.current.surface, filled: Boolean = true, bordered: Boolean = false): Modifier {
    val palette = LocalPalette.current
    val style = LocalStyle.current
    val shape = CardShape
    return this
        .then(if (filled && style.edges == Edges.SHADOW) Modifier.shadow(6.dp, shape) else Modifier.clip(shape))
        .then(if (filled) Modifier.background(back.copy(alpha = back.alpha * style.opacity)) else Modifier)
        .then(if (bordered || style.edges == Edges.BORDER) Modifier.border(1.dp, palette.outline, shape) else Modifier)
}

@Composable
fun Card(
    modifier: Modifier = Modifier,
    title: String? = null,
    padding: Dp = LocalStyle.current.inner,
    detail: Sheet? = null,
    corner: @Composable (() -> Unit)? = null,
    cornerStays: Boolean = false,
    content: @Composable BoxScope.() -> Unit,
) {
    val palette = LocalPalette.current
    val sheets = LocalSheets.current
    val tile = LocalTile.current
    val setUp = LocalSetUp.current
    val heading = tile?.name?.ifEmpty { null } ?: title
    val look = tile?.get(LOOK)
    val titled = heading?.takeIf { it.isNotEmpty() && tile?.shows(HEADING) != false }
    Layout(
        {
            if (titled != null || cornerStays && corner != null) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp, Alignment.End), Alignment.CenterVertically) {
                if (titled != null) Line(titled, Modifier.weight(1f), Type.label, palette.muted)
                corner?.invoke()
                if (titled != null && detail != null) Glyph("more", tint = palette.faint, size = 16.dp)
            }
            Box(content = content)
        },
        modifier.fillMaxSize()
            .then(if (look == "none") Modifier.clip(CardShape) else Modifier.cardSurface(filled = look != "outline", bordered = look == "outline"))
            .then(if (detail == null) Modifier else Modifier.clickable(onClickLabel = "More", onClick = rememberPress { if (detail is TileSheet) tile?.let { setUp?.invoke(it, null) } else sheets.open(detail) })),
    ) { measurables, constraints ->
        val short = constraints.maxHeight < SHORT_CARD.roundToPx()
        val side = padding.roundToPx()
        val edge = if (short) minOf(padding, 8.dp).roundToPx() else side
        val inside = constraints.offset(-2 * side, -2 * edge)
        val top = measurables.dropLast(1).firstOrNull()?.measure(inside.copy(minHeight = 0))
        val from = if (top == null) 0 else top.height + (if (short) 4.dp else 10.dp).roundToPx()
        val body = measurables.last().measure(inside.offset(0, -from))
        layout(body.width + 2 * side, body.height + from + 2 * edge) {
            top?.place(side, edge)
            body.place(side, edge + from)
        }
    }
}

@Composable
fun Hint(text: String, modifier: Modifier = Modifier) = Box(modifier.fillMaxSize(), Alignment.Center) {
    Fitted(text, color = LocalPalette.current.muted, style = Type.small, textAlign = TextAlign.Center, maxLines = Int.MAX_VALUE)
}

@Composable
fun GlyphButton(icon: String, description: String, modifier: Modifier = Modifier, size: Dp = 48.dp, glyph: Dp = 22.dp, enabled: Boolean = true, active: Boolean = false, onClick: () -> Unit) {
    val palette = LocalPalette.current
    val press = rememberPress(onClick)
    val spoken = tr(description)
    val back by animateColorAsState(if (active) palette.accent else palette.accent.copy(alpha = 0f), tween(150))
    val tint by animateColorAsState(if (active) palette.onInk else if (enabled) palette.ink else palette.faint, tween(150))
    Box(
        modifier.size(size).clip(ControlShape)
            .background(back)
            .clickable(enabled = enabled, role = Role.Button, onClickLabel = spoken, onClick = press),
        Alignment.Center,
    ) {
        Glyph(icon, tint = tint, size = glyph, description = spoken)
    }
}

@Composable
fun MuteButton(name: String, muted: Boolean, microphone: Boolean = false, enabled: Boolean = true, onClick: () -> Unit) = GlyphButton(
    if (microphone) (if (muted) "micOff" else "mic") else if (muted) "volumeMute" else "speaker",
    if (muted) "Unmute $name" else "Mute $name",
    enabled = enabled,
    active = muted && enabled,
    onClick = onClick,
)

@Composable
fun TextButton(text: String, modifier: Modifier = Modifier, icon: String? = null, strong: Boolean = false, enabled: Boolean = true, danger: Boolean = false, onClick: () -> Unit) {
    val palette = LocalPalette.current
    val ink = if (!enabled) palette.faint else if (strong) palette.onInk else if (danger) palette.danger else palette.ink
    Row(
        modifier.defaultMinSize(minHeight = 48.dp).clip(ControlShape)
            .background(if (!strong || !enabled) palette.raised else if (danger) palette.danger else palette.accent)
            .clickable(enabled = enabled, role = Role.Button, onClick = rememberPress(onClick))
            .padding(PaddingValues(horizontal = 18.dp, vertical = 10.dp)),
        Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
        Alignment.CenterVertically,
    ) {
        if (icon != null) Glyph(icon, tint = ink, size = 20.dp)
        Fitted(text, color = ink, style = Type.strong)
    }
}

@Composable
fun rememberPress(onClick: () -> Unit): () -> Unit {
    val view = LocalView.current
    val current by rememberUpdatedState(onClick)
    return remember(view) {
        {
            view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
            current()
        }
    }
}

@Composable
fun HoldButton(text: String, modifier: Modifier = Modifier, icon: String? = null, strong: Boolean = false, danger: Boolean = false, enabled: Boolean = true, onTapped: () -> Unit = {}, onHeld: () -> Unit) {
    val palette = LocalPalette.current
    val ink = if (!enabled) palette.faint else if (strong) palette.onInk else if (danger) palette.danger else palette.ink
    Row(
        modifier.defaultMinSize(minHeight = 48.dp).clip(ControlShape)
            .background(if (!strong || !enabled) palette.raised else if (danger) palette.danger else palette.accent)
            .heldDown(ink, enabled, onTapped, onHeld)
            .padding(horizontal = 18.dp, vertical = 10.dp),
        Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
        Alignment.CenterVertically,
    ) {
        if (icon != null) Glyph(icon, tint = ink, size = 20.dp)
        Fitted(text, color = ink, style = Type.strong)
    }
}

@Composable
fun Modifier.heldDown(ink: Color, enabled: Boolean = true, onTapped: () -> Unit = {}, onHeld: () -> Unit): Modifier {
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    val progress = remember { Animatable(0f) }
    val held by rememberUpdatedState(onHeld)
    val tapped by rememberUpdatedState(onTapped)
    return ownsHold().drawBehind { drawRect(ink.copy(alpha = 0.28f), size = Size(size.width * progress.value, size.height)) }
        .semantics(mergeDescendants = true) {
            role = Role.Button
            onClick("Hold to confirm") { held(); true }
            if (!enabled) disabled()
        }
        .pointerInput(enabled) {
            if (enabled) awaitEachGesture {
                val down = awaitFirstDown().also { it.consume() }
                val filling = scope.launch { progress.animateTo(1f, tween(HOLD_MILLIS, easing = LinearEasing)) }
                val finished = try {
                    withTimeout(HOLD_MILLIS.toLong()) {
                        while (true) {
                            val change = awaitPointerEvent().changes.first { it.id == down.id }
                            val moved = change.isConsumed || change.position.minus(down.position).getDistance() > viewConfiguration.touchSlop * 2
                            if (!change.pressed && !moved) tapped()
                            if (!change.pressed || moved) break
                        }
                    }
                    false
                } catch (_: PointerEventTimeoutCancellationException) {
                    true
                }
                filling.cancel()
                scope.launch { progress.snapTo(0f) }
                if (finished) {
                    view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                    held()
                }
            }
        }
}

class Grip(value: Int) {
    var now by mutableFloatStateOf(value.toFloat())
        private set
    var held by mutableStateOf(false)
        private set
    var drags by mutableIntStateOf(0)
        private set
    private var told = value
    private var left: Int? = null

    fun take() {
        told = now.roundToInt()
        held = true
    }

    fun drag(by: Float): Boolean {
        val before = now
        now = (now + by).coerceIn(0f, 100f)
        return now != before && (now == 0f || now == 100f)
    }

    fun news(): Int? = now.roundToInt().takeIf { held && it != told }?.also { told = it }

    fun leave(): Int = now.roundToInt().also {
        left = it
        held = false
        drags++
    }

    fun patience(value: Int): Long = left?.let { if (abs(value - it) <= 3) ECHO else ANSWER } ?: 0

    fun settle(at: Float) {
        left = null
        if (!held) now = at
    }
}

fun follows(along: Float, across: Float, slop: Float, onHandle: Boolean): Boolean? = when {
    onHandle && maxOf(abs(along), abs(across)) >= slop -> abs(along) * 2 >= abs(across)
    abs(along) >= slop && abs(along) > abs(across) -> true
    else -> null
}

fun Modifier.touches(touched: MutableState<Boolean>) = pointerInput(touched) {
    awaitPointerEventScope {
        while (true) touched.value = awaitPointerEvent(PointerEventPass.Initial).changes.any { it.pressed }
    }
}

suspend fun AwaitPointerEventScope.claim(first: PointerInputChange, upright: Boolean, onHandle: Boolean, scrolls: Boolean): PointerInputChange? {
    if (scrolls && !onHandle) return null
    while (true) {
        val change = awaitPointerEvent().changes.firstOrNull { it.id == first.id }
        if (change == null || change.isConsumed && !(first.isConsumed && onHandle && !scrolls)) return null
        if (!change.pressed) {
            if (onHandle) change.consume()
            return null
        }
        val moved = change.position - first.position
        when (if (upright) follows(moved.y, moved.x, viewConfiguration.touchSlop, onHandle) else follows(moved.x, moved.y, viewConfiguration.touchSlop, onHandle)) {
            true -> return change.also { it.consume() }
            false -> return null
            null -> if (!onHandle && awaitPointerEvent(PointerEventPass.Final).changes.any { it.id == first.id && it.isConsumed }) return null
        }
    }
}

fun Modifier.picks(key: Any, done: () -> Unit, pick: PointerInputScope.(Float) -> Unit) = pointerInput(key) {
    detectTapGestures {
        pick(it.x)
        done()
    }
}.pointerInput(key) {
    awaitEachGesture {
        val taken = claim(awaitFirstDown(requireUnconsumed = false), upright = false, onHandle = false, scrolls = false) ?: return@awaitEachGesture
        pick(taken.position.x)
        drag(taken.id) {
            it.consume()
            pick(it.position.x)
        }
        done()
    }
}

private fun Modifier.moves(grip: Grip, upright: Boolean, scrolls: Boolean, settle: () -> Unit, feel: () -> Unit, send: (Int) -> Unit) = pointerInput(scrolls) {
    val travel = { (if (upright) size.height else size.width) - CAP.toPx() }
    val along = { moved: Offset -> if (upright) -moved.y else moved.x }
    awaitEachGesture {
        val first = awaitFirstDown(requireUnconsumed = false)
        val start = if (upright) size.height - first.position.y else first.position.x
        val aside = if (upright) first.position.x - size.width / 2f else first.position.y - size.height / 2f
        val taken = claim(first, upright, abs(start - CAP.toPx() / 2 - travel() * grip.now / 100f) <= HANDLE_REACH.toPx() && abs(aside) <= 36.dp.toPx(), scrolls) ?: return@awaitEachGesture
        if (first.isConsumed) settle()
        val moved = along(taken.position - first.position)
        grip.take()
        grip.drag((abs(moved) - viewConfiguration.touchSlop).coerceAtLeast(0f) * moved.sign * 100f / travel())
        feel()
        try {
            while (true) {
                val change = awaitPointerEvent().changes.firstOrNull { it.id == first.id && it.pressed } ?: break
                if (grip.drag(along(change.positionChangeIgnoreConsumed()) * 100f / travel())) feel()
                change.consume()
            }
        } finally {
            send(grip.leave())
        }
    }
}

@Composable
private fun rememberGrip(value: Int, busy: Boolean, onChange: (Int) -> Unit): Grip {
    val send by rememberUpdatedState(onChange)
    val grip = remember { Grip(value) }
    LaunchedEffect(value, busy, grip.held, grip.drags) {
        if (grip.held || busy) return@LaunchedEffect
        delay(grip.patience(value))
        animate(grip.now, value.toFloat(), animationSpec = spring(stiffness = Spring.StiffnessMediumLow)) { now, _ -> grip.settle(now) }
    }
    LaunchedEffect(Unit) {
        snapshotFlow { grip.held to grip.now.roundToInt() }.collect {
            grip.news()?.let {
                send(it)
                delay(30)
            }
        }
    }
    return grip
}

class Pulse(sounding: Boolean) {
    val loud = Animatable(0f)
    val life = Animatable(if (sounding) 1f else 0f)
}

@Composable
fun rememberPulse(peak: () -> Int?): Pulse {
    val level by rememberUpdatedState(peak)
    val pulse = remember { Pulse(peak() != 0) }
    val shown = LocalShown.current
    LaunchedEffect(shown) {
        if (!shown) return@LaunchedEffect
        launch {
            snapshotFlow { level() ?: 0 }.collectLatest { pulse.loud.animateTo(it.toFloat(), tween(if (it > pulse.loud.value) SOUND_RISES else SOUND_FALLS, easing = LinearEasing)) }
        }
        pulse.life.livesWith(snapshotFlow { level() != 0 })
    }
    return pulse
}

suspend fun Animatable<Float, AnimationVector1D>.livesWith(sounding: Flow<Boolean>) = sounding.distinctUntilChanged().collectLatest {
    if (!it) delay(700)
    animateTo(if (it) 1f else 0f, tween(if (it) 150 else 900))
}

private fun Modifier.adjusts(value: Int, name: String, enabled: Boolean, onChange: (Int) -> Unit) = semantics {
    contentDescription = name
    if (!enabled) disabled()
    progressBarRangeInfo = ProgressBarRangeInfo(value.toFloat(), 0f..100f)
    if (enabled) setProgress { onChange(it.roundToInt().coerceIn(0, 100)); true }
}

@Composable
private fun Track(grip: Grip, pulse: Pulse, upright: Boolean, muted: Boolean, enabled: Boolean, modifier: Modifier, send: (Int) -> Unit) {
    val palette = LocalPalette.current
    val view = LocalView.current
    val round = LocalCorners.current * 0.75f
    val leave by rememberUpdatedState(send)
    val settle by rememberUpdatedState(LocalSettle.current)
    val lift by animateFloatAsState(if (grip.held) 1f else 0f, spring(stiffness = Spring.StiffnessMedium))
    val hollow by animateFloatAsState(if (muted || !enabled) 1f else 0f, tween(150))
    Box(
        modifier.ownsHold()
            .then(if (enabled) Modifier.moves(grip, upright, (if (upright) Orientation.Vertical else Orientation.Horizontal) in LocalScrolls.current, { settle() }, { view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK) }) { leave(it) } else Modifier)
            .graphicsLayer()
            .drawBehind {
                val (length, breadth) = if (upright) size.height to size.width else size.width to size.height
                val bar = { from: Float, to: Float, thick: Float, corner: Dp, color: Color, style: DrawStyle ->
                    drawRoundRect(
                        color,
                        if (upright) Offset((breadth - thick) / 2, length - to) else Offset(from, (breadth - thick) / 2),
                        if (upright) Size(thick, to - from) else Size(to - from, thick),
                        CornerRadius(minOf(corner.toPx(), thick / 2, (to - from) / 2)),
                        style,
                    )
                }
                val half = CAP.toPx() / 2
                val at = half + (length - 2 * half) * grip.now / 100f
                val cap = minOf(breadth - 4.dp.toPx(), 60.dp.toPx()) + 4.dp.toPx() * lift
                val track = minOf(breadth - 4.dp.toPx(), 60.dp.toPx()) * 0.66f
                val ink = lerp(palette.muted, palette.accent, pulse.life.value)
                bar(0f, length, track, round, palette.raised, Fill)
                bar(0f, at, track, round, ink.copy(alpha = (0.16f + 0.12f * pulse.life.value + 0.1f * lift) * (1 - 0.7f * hollow)), Fill)
                val inset = 6.dp.toPx()
                val sound = (at - half - 2 * inset) * pulse.loud.value / 100f * (1 - hollow)
                if (sound > 1f) bar(inset, inset + sound, track - 2 * inset, round - 6.dp, ink.copy(alpha = 0.8f), Fill)
                bar(at - half, at + half, cap, round, lerp(ink, palette.raised, hollow), Fill)
                if (hollow > 0f) bar(at - half + 1.dp.toPx(), at + half - 1.dp.toPx(), cap - 2.dp.toPx(), round, palette.faint.copy(alpha = hollow), Stroke(2.dp.toPx()))
                bar(at - 1.5.dp.toPx(), at + 1.5.dp.toPx(), cap * 0.5f, 2.dp, lerp(palette.onInk, palette.faint, hollow), Fill)
            },
    )
}

@Composable
fun Fader(value: Int, muted: Boolean, name: String, pulse: Pulse, modifier: Modifier = Modifier, enabled: Boolean = true, onChange: (Int) -> Unit) = key(name) {
    val palette = LocalPalette.current
    val grip = rememberGrip(value, false, onChange)
    Column(modifier, Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
        Track(grip, pulse, true, muted, enabled, Modifier.weight(1f).fillMaxWidth().adjusts(value, name, enabled, onChange), onChange)
        Amount(grip, Type.title, if (muted || !enabled) palette.faint else palette.ink)
    }
}

@Composable
fun Slide(
    value: Int,
    muted: Boolean,
    name: String,
    modifier: Modifier = Modifier,
    label: String? = null,
    reading: ((Int) -> String)? = null,
    peak: () -> Int? = { null },
    onRelease: ((Int) -> Unit)? = null,
    enabled: Boolean = true,
    busy: Boolean = false,
    onChange: (Int) -> Unit,
) = key(name) {
    val palette = LocalPalette.current
    val grip = rememberGrip(value, busy, onChange)
    val pulse = rememberPulse(peak)
    val track = @Composable { wide: Modifier -> Track(grip, pulse, false, muted, enabled, wide.height(48.dp).adjusts(value, name, enabled, onRelease ?: onChange), onRelease ?: onChange) }
    val ink = if (muted || !enabled) palette.muted else palette.ink
    if (label == null) Row(modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        track(Modifier.weight(1f))
        if (reading != null) Amount(grip, Type.strong, ink, Modifier.widthIn(min = 32.dp), reading)
    } else Column(modifier.fillMaxWidth()) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Line(label, Modifier.weight(1f), Type.small, palette.muted)
            if (reading != null) Amount(grip, Type.strong, ink, reading = reading)
        }
        track(Modifier.fillMaxWidth())
    }
}

@Composable
private fun Amount(grip: Grip, style: TextStyle, color: Color, modifier: Modifier = Modifier, reading: (Int) -> String = Int::toString) {
    val shown by remember(grip) { derivedStateOf { grip.now.roundToInt() } }
    Line(reading(shown), modifier, style, color)
}

@Composable
fun Bar(fraction: Float, modifier: Modifier = Modifier, color: Color = LocalPalette.current.accent) = Bar({ fraction }, modifier, color)

@Composable
fun Bar(fraction: () -> Float, modifier: Modifier = Modifier, color: Color = LocalPalette.current.accent) {
    val back = LocalPalette.current.outline
    Box(
        modifier.graphicsLayer().drawBehind {
            val round = CornerRadius(size.height / 2)
            val filled = fraction().coerceAtMost(1f)
            drawRoundRect(back, cornerRadius = round)
            if (filled > 0f) drawRoundRect(color, size = Size(maxOf(size.width * filled, size.height), size.height), cornerRadius = round)
        },
    )
}

@Composable
fun Choice(text: String, selected: Boolean?, modifier: Modifier = Modifier, detail: String? = null, icon: String? = null, onClick: () -> Unit) {
    val palette = LocalPalette.current
    val press = rememberPress(onClick)
    val on = selected == true
    Row(
        modifier.defaultMinSize(minHeight = 48.dp).clip(ControlShape)
            .background(if (on) palette.accent else palette.raised)
            .then(if (selected == null) Modifier.clickable(role = Role.Button, onClick = press) else Modifier.selectable(selected, role = Role.RadioButton, onClick = press))
            .padding(horizontal = 14.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) Glyph(icon, Modifier.padding(end = 12.dp), if (on) palette.onInk else palette.ink, 20.dp)
        Column {
            Fitted(text, color = if (on) palette.onInk else palette.ink, style = Type.label)
            if (detail != null) Text(detail, color = if (on) palette.onInk else palette.muted, style = Type.small, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
fun SwitchRow(title: String, words: String, on: Boolean, modifier: Modifier = Modifier, trouble: Boolean = false, turn: (Boolean) -> Unit) {
    val palette = LocalPalette.current
    Row(
        modifier.heightIn(min = 56.dp).clip(ControlShape).background(palette.raised)
            .toggleable(on, role = Role.Switch, onValueChange = turn)
            .padding(horizontal = 14.dp, vertical = 8.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Line(title, style = Type.label)
            Text(words, color = if (trouble) palette.danger else palette.muted, style = Type.small)
        }
        Knob(on, palette.surface)
    }
}

@Composable
fun Knob(on: Boolean, off: Color = LocalPalette.current.raised) {
    val palette = LocalPalette.current
    Box(Modifier.size(40.dp, 24.dp).clip(CircleShape).background(if (on) palette.accent else off).padding(3.dp), if (on) Alignment.CenterEnd else Alignment.CenterStart) {
        Box(Modifier.size(18.dp).clip(CircleShape).background(if (on) palette.onInk else palette.muted))
    }
}

@Composable
fun Figure(text: String, modifier: Modifier = Modifier, unit: String = "", limit: Dp = 200.dp, color: Color = LocalPalette.current.ink) = BoxWithConstraints(modifier, Alignment.CenterStart) {
    val size = with(LocalDensity.current) { minOf(maxHeight * 0.82f, maxWidth / (text.length * 0.56f + unit.length * 0.3f), limit).toSp() }
    Row {
        Text(text, Modifier.alignByBaseline(), color, style = Type.figure.copy(fontSize = size, lineHeight = size), maxLines = 1, softWrap = false)
        if (unit.isNotEmpty()) {
            val small = minOf(maxOf(size.value * 0.34f, 13f), size.value).sp
            Text(unit, Modifier.alignByBaseline().padding(start = 4.dp), LocalPalette.current.muted, style = Type.figure.copy(fontSize = small, lineHeight = small), maxLines = 1, softWrap = false)
        }
    }
}

@Composable
fun rememberTick(step: Long): Long {
    val link = LocalSlate.current.link
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val pace = if (LocalShown.current || LocalInView.current) step else maxOf(step, AT_REST)
    val now by produceState(link.pcNow(), pace) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                value = link.pcNow()
                delay(pace - value % pace)
            }
        }
    }
    return now
}
