package com.projectgraphite.slate.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Base64
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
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
    BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black), Alignment.Center) {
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
