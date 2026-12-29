package com.projectgraphite.slate.ui

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Shader
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.placed
import com.projectgraphite.slate.library.touched
import com.projectgraphite.slate.link.Entry
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.Media
import com.projectgraphite.slate.link.Watching
import com.projectgraphite.slate.tools.at
import com.projectgraphite.slate.widgets.clockFormat
import com.projectgraphite.slate.widgets.left
import com.projectgraphite.slate.widgets.run
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import kotlin.math.sin

private const val SIDE = 320
private val REACH = 110.dp

fun nearestOf(places: Map<String, Rect>, at: Offset, reach: Float): String? = places
    .mapValues { (_, area) -> Offset(maxOf(area.left - at.x, at.x - area.right, 0f), maxOf(area.top - at.y, at.y - area.bottom, 0f)).getDistance() }
    .filterValues { it <= reach }.minByOrNull { it.value }?.key

class RestParts {
    private val places = mutableMapOf<String, LayoutCoordinates>()
    var whole: LayoutCoordinates? = null

    fun placed(key: String) = Modifier.onGloballyPositioned { places[key] = it }

    fun at(point: Offset, reach: Float) = whole?.let { from -> nearestOf(places.filterValues { it.isAttached }.mapValues { from.localBoundingBoxOf(it.value, false) }, point, reach) }
}

class Example(val song: Media, val cover: WallCover, val next: List<Entry>, val bands: List<Int>, val sky: Pair<String, String>, val event: String, val low: Pair<String, String>, val parts: RestParts = RestParts())

private fun example(clock: DateTimeFormatter): Example {
    val picture = Bitmap.createBitmap(SIDE, SIDE, Bitmap.Config.ARGB_8888)
    val side = SIDE.toFloat()
    Canvas(picture).run {
        drawPaint(Paint().apply { shader = LinearGradient(0f, 0f, side, side, 0xFF23324A.toInt(), 0xFFB4653F.toInt(), Shader.TileMode.CLAMP) })
        drawCircle(side * 0.62f, side * 0.42f, side * 0.24f, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFF0C48A.toInt() })
        drawRect(0f, side * 0.62f, side, side, Paint().apply { color = 0xB31A2233.toInt() })
    }
    return Example(
        Media(title = "Name of the song", artist = "Artist", position = 90_000, duration = 240_000),
        WallCover(picture.asImageBitmap(), picture.asImageBitmap().softened()),
        listOf("The next song", "The one after it", "And one more").map { Entry(title = it, sub = "Artist") },
        List(48) { (52 + 34 * sin(it * 0.55f) - it * 0.7f).toInt() },
        "sun" to "18°",
        "${clock.format(LocalTime.of(18, 45))} Football",
        "headphones" to "Headphones 12%",
    )
}

@Composable
fun SampleRest(preferences: Preferences, onPart: (String) -> Unit) {
    if (!preferences.aod) return Box(Modifier.fillMaxSize()) {
        SamplePage(preferences)
        Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.78f - preferences.dimTo / 60f)))
    }
    Watching(1_000) { listOf(media, art) }
    val state by LocalSlate.current.link.state.collectAsStateWithLifecycle()
    val clock = clockFormat()
    val example = remember { example(clock) }
    val touched by rememberUpdatedState(onPart)
    Box(Modifier.fillMaxSize().background(Color.Black).graphicsLayer { alpha = 0.72f + preferences.dimTo / 90f }) {
        AlwaysOnDisplay(preferences, state is LinkState.Connected, Power(), 0 to 0, true, example)
    }
    Box(Modifier.fillMaxSize().onGloballyPositioned { example.parts.whole = it }.pointerInput(example) { detectTapGestures { at -> example.parts.at(at, REACH.toPx())?.let { touched(it) } } })
}
