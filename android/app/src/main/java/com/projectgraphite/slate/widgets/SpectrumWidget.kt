package com.projectgraphite.slate.widgets

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.SPECTRUM_BARS
import com.projectgraphite.slate.board.SPECTRUM_PEAKS
import com.projectgraphite.slate.board.SPECTRUM_SPEED
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.LocalPalette
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest

class Bars(val heights: FloatArray, val peaks: FloatArray)

fun gathered(bands: List<Int>, count: Int) = FloatArray(count) { bar ->
    if (bands.isEmpty()) 0f
    else {
        val from = bar * bands.size / count
        bands.subList(from, maxOf((bar + 1) * bands.size / count, from + 1)).max() / 100f
    }
}

fun fallen(before: Bars, heard: FloatArray, drop: Float) = Bars(
    FloatArray(heard.size) { maxOf(heard[it], (before.heights.getOrElse(it) { 0f }) - drop * 4) },
    FloatArray(heard.size) { maxOf(heard[it], (before.peaks.getOrElse(it) { 0f }) - drop) },
)

@Composable
fun SpectrumWidget(tile: Tile) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val count = tile[SPECTRUM_BARS].toInt()
    val drop = when (tile[SPECTRUM_SPEED]) {
        "slow" -> 0.008f
        "fast" -> 0.035f
        else -> 0.018f
    }
    val peaks = tile.shows(SPECTRUM_PEAKS)
    var bars by remember(count) { mutableStateOf(Bars(FloatArray(count), FloatArray(count))) }
    LaunchedEffect(count, drop) {
        slate.link.topics.studio.spectrum.value.collectLatest {
            val heard = gathered(it?.b.orEmpty(), count)
            do {
                bars = fallen(bars, heard, drop)
                delay(40)
            } while (!bars.peaks.contentEquals(heard))
        }
    }
    Card {
        Canvas(Modifier.fillMaxSize()) {
            val gap = 2.dp.toPx()
            val width = (size.width - gap * (count - 1)) / count
            val tip = 3.dp.toPx()
            for (index in 0 until count) {
                val left = index * (width + gap)
                val height = maxOf(bars.heights[index] * size.height, tip)
                drawRect(palette.accent, Offset(left, size.height - height), Size(width, height))
                if (peaks) drawRect(palette.ink, Offset(left, size.height - maxOf(bars.peaks[index] * size.height, tip)), Size(width, tip))
            }
        }
    }
}
