package com.projectgraphite.slate.widgets

import android.graphics.BitmapFactory
import android.util.Base64
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Spacer
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Link
import com.projectgraphite.slate.link.Snapshot
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.ui.LocalPalette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.put

val LocalShown = compositionLocalOf { true }

@Composable
fun Sparkline(points: List<Double>, red: Boolean, modifier: Modifier = Modifier, base: Double? = null) {
    val palette = LocalPalette.current
    val color = if (red) palette.danger else palette.accent
    Spacer(
        modifier.drawBehind {
            if (points.size < 2) return@drawBehind
            val low = minOf(points.min(), base ?: points.min())
            val span = (maxOf(points.max(), base ?: points.max()) - low).takeIf { it > 0 } ?: 1.0
            val stroke = 1.5.dp.toPx()
            fun height(value: Double) = (stroke + (size.height - 2 * stroke) * (1 - (value - low) / span)).toFloat()
            if (base != null) drawLine(palette.outline, androidx.compose.ui.geometry.Offset(0f, height(base)), androidx.compose.ui.geometry.Offset(size.width, height(base)), 1.dp.toPx())
            val line = Path()
            points.forEachIndexed { index, value ->
                val x = size.width * index / (points.size - 1)
                if (index == 0) line.moveTo(x, height(value)) else line.lineTo(x, height(value))
            }
            drawPath(line, color, style = Stroke(stroke, cap = StrokeCap.Round, join = StrokeJoin.Round))
        },
    )
}

private val pictures = LruCache<String, ImageBitmap>(40)

fun decodeSnapshot(encoded: String): ImageBitmap? {
    val bytes = Base64.decode(encoded, Base64.DEFAULT)
    return BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()
}

private suspend fun newsPicture(link: Link, id: String): ImageBitmap? = pictures[id] ?: withContext(Dispatchers.Main) {
    try {
        val sent = link.act("news.picture") { put("id", id) }
        decodeSnapshot(wire.decodeFromJsonElement(Snapshot.serializer(), sent).jpeg)?.also { pictures.put(id, it) }
    } catch (_: ActionFailed) {
        null
    }
}

@Composable
fun NewsPicture(id: String, modifier: Modifier = Modifier, scale: ContentScale = ContentScale.Crop) {
    val link = LocalSlate.current.link
    val image by produceState(pictures[id], id) { value = newsPicture(link, id) }
    image?.let { Image(it, null, modifier, contentScale = scale) }
}
