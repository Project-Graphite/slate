package com.projectgraphite.slate.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Base64
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.widgets.decoded
import kotlinx.coroutines.delay
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.BiasAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.NightInk
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Theme
import com.projectgraphite.slate.widgets.clockFormat
import java.time.Instant
import java.time.ZoneId

private const val PHOTO_MILLIS = 300_000L
private const val LAMP_MILLIS = 300_000L

private fun place(name: String) = when (name) {
    "top" -> 0f to -1f
    "bottom" -> 0f to 1f
    "left" -> -1f to 0f
    "right" -> 1f to 0f
    else -> 0f to 0f
}

@Composable
fun Backdrop(preferences: Preferences) {
    if (preferences.theme == Theme.EINK || preferences.theme == Theme.CONTRAST) return
    if (preferences.wallpaperPhotos) {
        PcPhoto(preferences.wallpaperDim / 100f, LocalPalette.current.background)
        return
    }
    if (preferences.wallpaper.isEmpty()) {
        if (preferences.artTint) CoverTint()
        return
    }
    val picture = rememberPicture(preferences.wallpaper, preferences.wallpaperBlur) ?: return
    val (x, y) = place(preferences.wallpaperPlace)
    val zoom = preferences.wallpaperZoom / 100f
    Box(Modifier.fillMaxSize().clipToBounds()) {
        Image(
            picture,
            null,
            Modifier.fillMaxSize().graphicsLayer {
                scaleX = zoom
                scaleY = zoom
                transformOrigin = TransformOrigin((x + 1) / 2, (y + 1) / 2)
            },
            alignment = BiasAlignment(x, y),
            contentScale = ContentScale.Crop,
        )
        Box(Modifier.fillMaxSize().background(LocalPalette.current.background.copy(alpha = preferences.wallpaperDim / 100f)))
    }
}

@Composable
fun PcPhoto(dim: Float, shade: Color) {
    val slate = LocalSlate.current
    var picture by remember { mutableStateOf<ImageBitmap?>(null) }
    BoxWithConstraints(Modifier.fillMaxSize().clipToBounds()) {
        val width = constraints.maxWidth
        val height = constraints.maxHeight
        LaunchedEffect(width, height) {
            var told = false
            var waiting = emptyList<String>()
            while (true) {
                try {
                    if (waiting.isEmpty()) waiting = slate.link.act("photos.list").jsonObject["ids"]?.jsonArray.orEmpty().map { it.jsonPrimitive.content }.shuffled()
                    waiting.firstOrNull()?.let { id ->
                        waiting = waiting.drop(1)
                        picture = decoded(
                            slate.link.act("photos.picture") {
                                put("id", id)
                                put("width", width)
                                put("height", height)
                                put("fill", true)
                            }.jsonObject,
                        )
                    }
                    delay(PHOTO_MILLIS)
                } catch (error: ActionFailed) {
                    if (!told) slate.notify(error.message.orEmpty(), false)
                    told = true
                    delay(PHOTO_MILLIS)
                }
            }
        }
        picture?.let {
            Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
            Box(Modifier.fillMaxSize().background(shade.copy(alpha = dim)))
        }
    }
}

@Composable
private fun CoverTint() {
    val art by LocalSlate.current.link.topics.art.value.collectAsStateWithLifecycle()
    val colour = remember(art?.image) {
        art?.image?.let { Base64.decode(it, Base64.DEFAULT) }?.let { BitmapFactory.decodeByteArray(it, 0, it.size) }
            ?.let { Color(Bitmap.createScaledBitmap(it, 1, 1, true).getPixel(0, 0)) }
    } ?: return
    Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(colour.copy(alpha = 0.38f), colour.copy(alpha = 0.08f)))))
}

@Composable
fun NightClock(preferences: Preferences, shift: Pair<Int, Int>) {
    val now = Instant.ofEpochMilli(rememberTick(60_000)).atZone(ZoneId.systemDefault())
    val ink = if (preferences.nightInk == NightInk.RED) Color(0xFF7A1F1A) else Color(0xFF5A5A5A)
    val slate = LocalSlate.current
    DisposableEffect(slate) {
        onDispose {
            slate.lamp = false
            slate.lampButton = Rect.Zero
        }
    }
    if (slate.lamp) {
        LaunchedEffect(slate) {
            delay(LAMP_MILLIS)
            slate.lamp = false
        }
        return Box(Modifier.fillMaxSize().background(Color.White).clickable(onClickLabel = "Turn the light off") { slate.lamp = false })
    }
    BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black), Alignment.Center) {
        Box(
            Modifier.align(Alignment.BottomCenter).padding(bottom = 24.dp).size(72.dp)
                .onGloballyPositioned { slate.lampButton = it.boundsInWindow() }
                .clickable(onClickLabel = "Light the screen") { slate.lamp = true },
            Alignment.Center,
        ) { Glyph("sun", tint = ink, size = 28.dp) }
        val height = with(LocalDensity.current) { minOf(120.dp, maxWidth * 0.28f).toSp() }
        Text(
            clockFormat().format(now),
            Modifier.graphicsLayer {
                translationX = shift.first * 12.dp.toPx()
                translationY = shift.second * 12.dp.toPx()
            },
            color = ink,
            style = Type.figure.copy(fontSize = height, lineHeight = height),
            maxLines = 1,
            softWrap = false,
        )
    }
}
