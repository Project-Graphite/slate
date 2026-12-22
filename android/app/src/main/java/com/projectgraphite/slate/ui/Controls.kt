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
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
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
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventTimeoutCancellationException
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

val CardShape = RoundedCornerShape(16.dp)
val ControlShape = RoundedCornerShape(12.dp)
private const val HOLD_MILLIS = 650
private val GRIP = 26.dp

@Composable
fun Glyph(name: String, modifier: Modifier = Modifier, tint: Color = LocalContentColor.current, size: Dp = 22.dp, description: String? = null) =
    Icon(Icons[name], description, modifier.size(size), tint)

@Composable
fun Line(text: String, modifier: Modifier = Modifier, style: TextStyle = Type.body, color: Color = LocalPalette.current.ink) =
    Text(text, modifier, color = color, style = style, maxLines = 1, overflow = TextOverflow.Ellipsis)

@Composable
fun Card(modifier: Modifier = Modifier, title: String? = null, padding: Dp = 16.dp, content: @Composable BoxScope.() -> Unit) = Column(
    modifier.fillMaxSize().clip(CardShape).background(LocalPalette.current.surface).padding(padding),
    verticalArrangement = Arrangement.spacedBy(10.dp),
) {
    if (title != null) Line(title, style = Type.label, color = LocalPalette.current.muted)
    Box(Modifier.weight(1f).fillMaxSize(), content = content)
}

@Composable
fun Hint(text: String, modifier: Modifier = Modifier) = Box(modifier.fillMaxSize(), Alignment.Center) {
    Text(text, color = LocalPalette.current.muted, style = Type.small, textAlign = TextAlign.Center)
}

@Composable
fun GlyphButton(icon: String, description: String, modifier: Modifier = Modifier, size: Dp = 48.dp, glyph: Dp = 22.dp, enabled: Boolean = true, active: Boolean = false, onClick: () -> Unit) {
    val palette = LocalPalette.current
    val press = rememberPress(onClick)
    val back by animateColorAsState(if (active) palette.ink else palette.ink.copy(alpha = 0f), tween(150))
    val tint by animateColorAsState(if (active) palette.onInk else if (enabled) palette.ink else palette.faint, tween(150))
    Box(
        modifier.size(size).clip(ControlShape)
            .background(back)
            .clickable(enabled = enabled, role = Role.Button, onClickLabel = description, onClick = press),
        Alignment.Center,
    ) {
        Glyph(icon, tint = tint, size = glyph, description = description)
    }
}

@Composable
fun TextButton(text: String, modifier: Modifier = Modifier, icon: String? = null, strong: Boolean = false, enabled: Boolean = true, onClick: () -> Unit) {
    val palette = LocalPalette.current
    val ink = if (!enabled) palette.faint else if (strong) palette.onInk else palette.ink
    Row(
        modifier.defaultMinSize(minHeight = 48.dp).clip(ControlShape)
            .background(if (strong && enabled) palette.ink else palette.raised)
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
fun HoldButton(text: String, modifier: Modifier = Modifier, icon: String? = null, onHeld: () -> Unit) {
    val palette = LocalPalette.current
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    val progress = remember { Animatable(0f) }
    val held by rememberUpdatedState(onHeld)
    Row(
        modifier.defaultMinSize(minHeight = 48.dp).clip(ControlShape).background(palette.raised)
            .drawBehind { drawRect(palette.ink.copy(alpha = 0.28f), size = Size(size.width * progress.value, size.height)) }
            .semantics(mergeDescendants = true) {
                role = Role.Button
                onClick("Hold to confirm") { held(); true }
            }
            .pointerInput(Unit) {
                awaitEachGesture {
                    val down = awaitFirstDown()
                    val filling = scope.launch { progress.animateTo(1f, tween(HOLD_MILLIS, easing = LinearEasing)) }
                    val finished = try {
                        withTimeout(HOLD_MILLIS.toLong()) {
                            while (true) {
                                val change = awaitPointerEvent().changes.first { it.id == down.id }
                                if (!change.pressed || change.isConsumed || change.position.minus(down.position).getDistance() > viewConfiguration.touchSlop * 2) break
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
        if (icon != null) Glyph(icon, size = 20.dp)
        Text(text, style = Type.strong)
    }
}

@Composable
fun Fader(value: Int, muted: Boolean, name: String, modifier: Modifier = Modifier, peak: () -> Int = { 0 }, onChange: (Int) -> Unit) {
    val palette = LocalPalette.current
    val send by rememberUpdatedState(onChange)
    val latest by rememberUpdatedState(value)
    val loudness by rememberUpdatedState(peak)
    var held by remember { mutableStateOf(false) }
    var moved by remember { mutableStateOf(false) }
    var level by remember { mutableFloatStateOf(value.toFloat()) }
    val loud = remember { Animatable(0f) }
    val grip by animateFloatAsState(if (held) 1f else 0f, spring(stiffness = Spring.StiffnessMedium))
    val ink by animateColorAsState(if (muted) palette.faint else palette.ink, tween(150))
    LaunchedEffect(value, held) {
        if (held) return@LaunchedEffect
        if (moved) delay(700)
        moved = false
        animate(level, value.toFloat(), animationSpec = spring(stiffness = Spring.StiffnessMediumLow)) { now, _ -> level = now }
    }
    LaunchedEffect(Unit) {
        snapshotFlow { if (held) level.roundToInt() else null }.collect { wanted ->
            if (wanted != null && wanted != latest) {
                send(wanted)
                delay(30)
            }
        }
    }
    LaunchedEffect(Unit) { snapshotFlow { loudness() }.collectLatest { loud.animateTo(it.toFloat(), tween(80, easing = LinearEasing)) } }
    Column(modifier, Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
        Box(
            Modifier.weight(1f).fillMaxWidth()
                .semantics {
                    contentDescription = name
                    progressBarRangeInfo = ProgressBarRangeInfo(value.toFloat(), 0f..100f)
                    setProgress { send(it.roundToInt().coerceIn(0, 100)); true }
                }
                .pointerInput(Unit) {
                    detectVerticalDragGestures(
                        onDragStart = { held = true; moved = true },
                        onDragEnd = { send(level.roundToInt()); held = false },
                        onDragCancel = { held = false },
                    ) { change, amount ->
                        change.consume()
                        level = (level - amount * 100f / (size.height - GRIP.toPx())).coerceIn(0f, 100f)
                    }
                }
                .drawBehind {
                    val track = (4 + 4 * grip).dp.toPx()
                    val cap = Size(minOf(size.width, (52 + 8 * grip).dp.toPx()), GRIP.toPx())
                    val top = cap.height / 2
                    val length = size.height - cap.height
                    val x = size.width / 2
                    val y = top + length * (1 - level / 100f)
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
        Amount({ level }, if (muted) palette.muted else palette.ink)
    }
}

@Composable
private fun Amount(level: () -> Float, color: Color) = Line("${level().roundToInt()}", style = Type.strong, color = color)

@Composable
fun Bar(fraction: Float, modifier: Modifier = Modifier, color: Color = LocalPalette.current.ink) {
    val back = LocalPalette.current.outline
    Box(
        modifier.drawBehind {
            val round = CornerRadius(size.height / 2)
            drawRoundRect(back, cornerRadius = round)
            if (fraction > 0f) drawRoundRect(color, size = Size(maxOf(size.width * fraction.coerceAtMost(1f), size.height), size.height), cornerRadius = round)
        },
    )
}

@Composable
fun Choice(text: String, selected: Boolean, modifier: Modifier = Modifier, detail: String? = null, onClick: () -> Unit) {
    val palette = LocalPalette.current
    Row(
        modifier.defaultMinSize(minHeight = 48.dp).clip(ControlShape)
            .background(if (selected) palette.ink else palette.raised)
            .clickable(role = Role.RadioButton, onClick = rememberPress(onClick))
            .padding(horizontal = 14.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f, fill = false)) {
            Text(text, color = if (selected) palette.onInk else palette.ink, style = Type.label, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (detail != null) Text(detail, color = if (selected) palette.onInk else palette.muted, style = Type.small, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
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
    val now by produceState(System.currentTimeMillis(), step) {
        while (true) {
            value = System.currentTimeMillis()
            delay(step - value % step)
        }
    }
    return now
}
