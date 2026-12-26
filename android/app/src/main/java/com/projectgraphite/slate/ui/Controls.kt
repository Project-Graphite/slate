package com.projectgraphite.slate.ui

import android.view.HapticFeedbackConstants
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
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
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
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
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Edges
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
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
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

val CardShape @Composable get() = RoundedCornerShape(LocalCorners.current)
val ControlShape @Composable get() = RoundedCornerShape(LocalCorners.current * 0.75f)
val LocalRound = compositionLocalOf { 0 }
val LocalShown = compositionLocalOf { true }
val LocalInView = compositionLocalOf { false }
val LocalTile = staticCompositionLocalOf<Tile?> { null }
private const val HOLD_MILLIS = 650
private const val ROLL_AFTER = 2_500
private val ROLL_GAP = 48.dp
private val ROLL_SPEED = 40.dp
private const val AT_REST = 60_000L
private const val MARK_SIDE = 384
private val GRIP = 26.dp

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
            if (rolls) modifier.graphicsLayer().basicMarquee(1, initialDelayMillis = ROLL_AFTER, spacing = MarqueeSpacing(ROLL_GAP), velocity = ROLL_SPEED) else modifier,
            color = color,
            style = style,
            maxLines = 1,
            overflow = if (rolls) TextOverflow.Clip else TextOverflow.Ellipsis,
            onTextLayout = { if (rolls) length = it.size.width else cut = it.hasVisualOverflow },
        )
    }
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
    val heading = tile?.name?.ifEmpty { null } ?: title
    val look = tile?.get(LOOK)
    Column(
        modifier.fillMaxSize()
            .then(if (look == "none") Modifier.clip(CardShape) else Modifier.cardSurface(filled = look != "outline", bordered = look == "outline"))
            .then(if (detail == null) Modifier else Modifier.clickable(onClickLabel = "More", onClick = rememberPress { sheets.open(detail) }))
            .padding(padding),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        val titled = heading?.takeIf { tile?.shows(HEADING) != false }
        if (titled != null || cornerStays && corner != null) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp, Alignment.End), Alignment.CenterVertically) {
            if (titled != null) Line(titled, Modifier.weight(1f), Type.label, palette.muted)
            corner?.invoke()
            if (titled != null && detail != null) Glyph("more", tint = palette.faint, size = 16.dp)
        }
        Box(Modifier.weight(1f).fillMaxSize(), content = content)
    }
}

@Composable
fun Hint(text: String, modifier: Modifier = Modifier) = Box(modifier.fillMaxSize(), Alignment.Center) {
    Text(text, color = LocalPalette.current.muted, style = Type.small, textAlign = TextAlign.Center)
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
        Text(text, color = ink, style = Type.strong)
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
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    val progress = remember { Animatable(0f) }
    val held by rememberUpdatedState(onHeld)
    val tapped by rememberUpdatedState(onTapped)
    val ink = if (!enabled) palette.faint else if (strong) palette.onInk else if (danger) palette.danger else palette.ink
    Row(
        modifier.defaultMinSize(minHeight = 48.dp).clip(ControlShape)
            .background(if (!strong || !enabled) palette.raised else if (danger) palette.danger else palette.accent)
            .drawBehind { drawRect(ink.copy(alpha = 0.28f), size = Size(size.width * progress.value, size.height)) }
            .semantics(mergeDescendants = true) {
                role = Role.Button
                onClick("Hold to confirm") { held(); true }
                if (!enabled) disabled()
            }
            .pointerInput(enabled) {
                if (enabled) awaitEachGesture {
                    val down = awaitFirstDown()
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
            .padding(horizontal = 18.dp, vertical = 10.dp),
        Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
        Alignment.CenterVertically,
    ) {
        if (icon != null) Glyph(icon, tint = ink, size = 20.dp)
        Text(text, color = ink, style = Type.strong)
    }
}

private class Level(value: Int) {
    var now by mutableFloatStateOf(value.toFloat())
    var held by mutableStateOf(false)
    var moved = false

    fun drag(by: Float) {
        now = (now + by).coerceIn(0f, 100f)
    }

    fun grab() {
        held = true
        moved = true
    }
}

@Composable
private fun rememberLevel(value: Int, onChange: (Int) -> Unit): Level {
    val send by rememberUpdatedState(onChange)
    val latest by rememberUpdatedState(value)
    val level = remember { Level(value) }
    LaunchedEffect(value, level.held) {
        if (level.held) return@LaunchedEffect
        if (level.moved) delay(700)
        level.moved = false
        animate(level.now, value.toFloat(), animationSpec = spring(stiffness = Spring.StiffnessMediumLow)) { now, _ -> level.now = now }
    }
    LaunchedEffect(Unit) {
        snapshotFlow { if (level.held) level.now.roundToInt() else null }.collect { wanted ->
            if (wanted != null && wanted != latest) {
                send(wanted)
                delay(30)
            }
        }
    }
    return level
}

private fun Modifier.adjusts(value: Int, name: String, onChange: (Int) -> Unit) = semantics {
    contentDescription = name
    progressBarRangeInfo = ProgressBarRangeInfo(value.toFloat(), 0f..100f)
    setProgress { onChange(it.roundToInt().coerceIn(0, 100)); true }
}

@Composable
fun Fader(value: Int, muted: Boolean, name: String, modifier: Modifier = Modifier, peak: () -> Int = { 0 }, onChange: (Int) -> Unit) {
    val palette = LocalPalette.current
    val send by rememberUpdatedState(onChange)
    val loudness by rememberUpdatedState(peak)
    val level = rememberLevel(value, onChange)
    val loud = remember { Animatable(0f) }
    val grip by animateFloatAsState(if (level.held) 1f else 0f, spring(stiffness = Spring.StiffnessMedium))
    val ink by animateColorAsState(if (muted) palette.faint else palette.accent, tween(150))
    LaunchedEffect(Unit) { snapshotFlow { loudness() }.collectLatest { loud.animateTo(it.toFloat(), tween(80, easing = LinearEasing)) } }
    Column(modifier, Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
        Box(
            Modifier.weight(1f).fillMaxWidth().adjusts(value, name, onChange)
                .pointerInput(Unit) {
                    detectVerticalDragGestures(
                        onDragStart = { level.grab() },
                        onDragEnd = { send(level.now.roundToInt()); level.held = false },
                        onDragCancel = { level.held = false },
                    ) { change, amount ->
                        change.consume()
                        level.drag(-amount * 100f / (size.height - GRIP.toPx()))
                    }
                }
                .graphicsLayer()
                .drawBehind {
                    val track = (4 + 4 * grip).dp.toPx()
                    val cap = Size(minOf(size.width, (52 + 8 * grip).dp.toPx()), GRIP.toPx())
                    val top = cap.height / 2
                    val length = size.height - cap.height
                    val x = size.width / 2
                    val y = top + length * (1 - level.now / 100f)
                    drawRoundRect(palette.outline, Offset(x - track / 2, top), Size(track, length), CornerRadius(track / 2))
                    drawRoundRect(ink, Offset(x - track / 2, y), Size(track, top + length - y), CornerRadius(track / 2))
                    if (loud.value > 0 && !muted) {
                        val height = length * loud.value / 100f
                        drawRoundRect(palette.muted, Offset(x + 14.dp.toPx(), top + length - height), Size(4.dp.toPx(), height), CornerRadius(2.dp.toPx()))
                    }
                    drawRoundRect(ink, Offset(x - cap.width / 2, y - cap.height / 2), cap, CornerRadius(8.dp.toPx()))
                    drawRoundRect(palette.surface, Offset(x - cap.width * 0.28f, y - 1.dp.toPx()), Size(cap.width * 0.56f, 2.dp.toPx()), CornerRadius(1.dp.toPx()))
                },
        )
        Amount({ level.now }, if (muted) palette.muted else palette.ink)
    }
}

@Composable
fun Slide(value: Int, muted: Boolean, name: String, modifier: Modifier = Modifier, onRelease: ((Int) -> Unit)? = null, onChange: (Int) -> Unit) {
    val palette = LocalPalette.current
    val send by rememberUpdatedState(onRelease ?: onChange)
    val level = rememberLevel(value, onChange)
    val grip by animateFloatAsState(if (level.held) 1f else 0f, spring(stiffness = Spring.StiffnessMedium))
    val ink by animateColorAsState(if (muted) palette.faint else palette.accent, tween(150))
    Box(
        modifier.fillMaxWidth().height(48.dp).adjusts(value, name, onRelease ?: onChange)
            .pointerInput(Unit) {
                detectHorizontalDragGestures(
                    onDragStart = { level.grab() },
                    onDragEnd = { send(level.now.roundToInt()); level.held = false },
                    onDragCancel = { level.held = false },
                ) { change, amount ->
                    change.consume()
                    level.drag(amount * 100f / size.width)
                }
            }
            .graphicsLayer()
            .drawBehind {
                val track = (6 + 10 * grip).dp.toPx()
                val knob = (8 + 3 * grip).dp.toPx()
                val y = size.height / 2
                val x = knob + (size.width - 2 * knob) * level.now / 100f
                drawRoundRect(palette.outline, Offset(0f, y - track / 2), Size(size.width, track), CornerRadius(track / 2))
                drawRoundRect(ink, Offset(0f, y - track / 2), Size(x, track), CornerRadius(track / 2))
                drawCircle(ink, knob, Offset(x, y))
            },
    )
}

@Composable
private fun Amount(level: () -> Float, color: Color) {
    val shown by remember { derivedStateOf { level().roundToInt() } }
    Line("$shown", style = Type.strong, color = color)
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
            Text(text, color = if (on) palette.onInk else palette.ink, style = Type.label, maxLines = 2, overflow = TextOverflow.Ellipsis)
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
            Text(unit, Modifier.alignByBaseline().padding(start = 4.dp), LocalPalette.current.muted, style = Type.figure.copy(fontSize = maxOf(size.value * 0.34f, 13f).sp), maxLines = 1, softWrap = false)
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
