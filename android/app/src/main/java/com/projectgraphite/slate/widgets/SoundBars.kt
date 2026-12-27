package com.projectgraphite.slate.widgets

import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.layout.Spacer
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalShown
import com.projectgraphite.slate.ui.Palette
import com.projectgraphite.slate.ui.SOUND_FALLS
import com.projectgraphite.slate.ui.SOUND_RISES
import com.projectgraphite.slate.ui.livesWith
import com.projectgraphite.slate.ui.readable
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.exp

private const val HALF = 48
private const val STILL = 0.004f
private const val LONGEST_FRAME = 50f
private const val GREY = 0.12f
private val EACH = 9.dp

fun gathered(bands: List<Int>, count: Int) = FloatArray(count) { bar ->
    if (bands.isEmpty()) 0f
    else {
        val from = bar * bands.size / count
        bands.subList(from, maxOf((bar + 1) * bands.size / count, from + 1)).max() / 100f
    }
}

fun softened(heard: FloatArray) = FloatArray(heard.size) { (heard[maxOf(it - 1, 0)] + heard[it] * 2 + heard[minOf(it + 1, heard.lastIndex)]) / 4 }

fun follow(shown: FloatArray, heard: FloatArray, millis: Float): Boolean {
    var moves = false
    shown.indices.forEach {
        val left = heard[it] - shown[it]
        shown[it] = if (abs(left) < STILL) heard[it] else shown[it] + left * (1 - exp(-millis / if (left > 0) SOUND_RISES else SOUND_FALLS))
        moves = moves || shown[it] != heard[it]
    }
    return moves
}

fun soundColour(cover: Color?, palette: Palette): Color {
    val hsv = FloatArray(3).also { android.graphics.Color.colorToHSV((cover ?: return palette.accent).toArgb(), it) }
    if (hsv[1] < GREY) return palette.accent
    return readable(Color.hsv(hsv[0], (hsv[1] * 1.4f).coerceAtMost(0.8f), maxOf(hsv[2], 0.75f)), palette.background, palette.ink)
}

@Composable
fun coverColour(art: String, colour: Boolean): Color {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val cover by slate.cover.collectAsStateWithLifecycle()
    return remember(cover, art, colour, palette) { soundColour(cover?.takeIf { colour && it.key == art }?.colour, palette) }
}

@Composable
fun SoundBars(colour: Color, strength: Float, modifier: Modifier = Modifier, still: List<Int>? = null) {
    val spectrum = LocalSlate.current.link.topics.studio.spectrum.value
    val shown = remember { FloatArray(HALF) }
    val life = remember { Animatable(0f) }
    var drawn by remember { mutableLongStateOf(0L) }
    val visible = LocalShown.current
    LaunchedEffect(visible, still) {
        if (still != null) {
            follow(shown, gathered(still, HALF), Float.MAX_VALUE)
            life.snapTo(1f)
            drawn++
            return@LaunchedEffect
        }
        if (!visible) return@LaunchedEffect
        launch { life.livesWith(spectrum.map { heard -> heard?.b.orEmpty().any { it > 0 } }) }
        spectrum.collectLatest { heard ->
            val wanted = softened(gathered(heard?.b.orEmpty(), HALF))
            var last = drawn
            do {
                val now = withFrameNanos { it }
                val moves = follow(shown, wanted, ((now - last) / 1e6f).coerceIn(0f, LONGEST_FRAME))
                last = now
                drawn = now
            } while (moves)
        }
    }
    Spacer(modifier.graphicsLayer { alpha = life.value }.drawBehind {
        if (drawn == 0L) return@drawBehind
        val half = (size.width / EACH.toPx() / 2).toInt().coerceIn(8, HALF)
        val step = size.width / (half * 2)
        val width = step * 0.62f
        val brush = Brush.verticalGradient(listOf(colour.copy(alpha = strength / 5), colour.copy(alpha = strength)))
        for (bar in 0 until half) {
            val loud = (bar * HALF / half until maxOf((bar + 1) * HALF / half, bar * HALF / half + 1)).maxOf { shown[it] }
            val height = loud * size.height
            if (height < 1f) continue
            val round = CornerRadius(minOf(width, height) / 2)
            for (left in listOf(size.width / 2 + bar * step, size.width / 2 - (bar + 1) * step)) {
                drawRoundRect(brush, Offset(left + (step - width) / 2, size.height - height), Size(width, height), round)
            }
        }
    })
}
