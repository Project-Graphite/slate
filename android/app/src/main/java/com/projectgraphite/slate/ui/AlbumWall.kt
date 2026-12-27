package com.projectgraphite.slate.ui

import android.os.SystemClock
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.Entry
import com.projectgraphite.slate.link.Media
import com.projectgraphite.slate.widgets.RemoteCover
import com.projectgraphite.slate.widgets.livePosition
import kotlinx.coroutines.delay
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

private const val STEP = 100L
private const val ACROSS = 97_000f
private const val DOWN = 71_000f
private const val CHANGE = 1_200
private const val MOST_NEXT = 3
private const val QUIET = 0.72f
private val ROW = 52.dp
private val REACH = 12.dp

data class Drift(val across: Float, val down: Float)

fun driftAt(millis: Long) = Drift(sin(millis % ACROSS.toLong() / ACROSS * 2 * PI.toFloat()), cos(millis % DOWN.toLong() / DOWN * 2 * PI.toFloat()))

fun nextRows(room: Dp, songs: Int): Int = ((room / ROW).toInt()).coerceIn(0, minOf(MOST_NEXT, songs))

private fun grey(light: Float) = ColorFilter.colorMatrix(ColorMatrix().apply {
    setToSaturation(0f)
    timesAssign(ColorMatrix().apply { setToScale(light, light, light, 1f) })
})

class WallCover(val sharp: ImageBitmap, val soft: ImageBitmap)

@Composable
fun AlbumWall(media: Media, cover: WallCover, next: List<Entry>, colour: Boolean, moves: Boolean, shift: Pair<Int, Int>, bars: @Composable () -> Unit, about: @Composable () -> Unit) {
    val drift by produceState(Drift(shift.first / REACH.value, shift.second / REACH.value), moves, shift) {
        if (!moves) value = Drift(shift.first / REACH.value, shift.second / REACH.value)
        while (moves) {
            value = driftAt(SystemClock.uptimeMillis())
            delay(STEP)
        }
    }
    val palette = LocalPalette.current
    Crossfade(cover.soft, animationSpec = tween(CHANGE), label = "background") { soft ->
        Image(
            soft, null,
            Modifier.fillMaxSize().graphicsLayer {
                scaleX = 1.25f
                scaleY = 1.25f
                translationX = -drift.across * size.width * 0.06f
                translationY = -drift.down * size.height * 0.06f
            },
            contentScale = ContentScale.Crop,
            colorFilter = remember(soft, colour) { maxOf(veilOver(soft.colours(), palette.ink), 0.5f).let { if (colour) shaded(Color.Black, it) else grey(1 - it) } },
        )
    }
    bars()
    BoxWithConstraints(Modifier.fillMaxSize().graphicsLayer {
        translationX = drift.across * REACH.toPx()
        translationY = drift.down * REACH.toPx()
    }) {
        val wide = maxWidth > maxHeight
        val side = if (wide) minOf(maxHeight * 0.72f, maxWidth * 0.44f) else minOf(maxWidth - 64.dp, maxHeight * 0.48f)
        val sharp = @Composable {
            Crossfade(cover.sharp, animationSpec = tween(CHANGE), label = "cover") {
                Image(it, null, Modifier.size(side).clip(CardShape), contentScale = ContentScale.Crop, colorFilter = pictureFilter(colour), filterQuality = FilterQuality.High)
            }
        }
        if (wide) Row(Modifier.fillMaxSize(), Arrangement.spacedBy(side * 0.1f, Alignment.CenterHorizontally), Alignment.CenterVertically) {
            sharp()
            Column(Modifier.width(minOf(this@BoxWithConstraints.maxWidth - side * 1.1f - 48.dp, side * 1.05f)).height(side), if (next.isEmpty()) Arrangement.spacedBy(side * 0.08f, Alignment.CenterVertically) else Arrangement.SpaceBetween) {
                about()
                Playing(media, side)
                Next(next.take(nextRows(side * 0.34f, next.size)), colour)
            }
        } else Column(Modifier.fillMaxSize(), Arrangement.spacedBy(28.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
            Box(Modifier.width(side)) { about() }
            sharp()
            Column(Modifier.width(side), Arrangement.spacedBy(28.dp)) {
                Playing(media, side)
                Next(next.take(nextRows((this@BoxWithConstraints.maxHeight - side - 330.dp).coerceAtLeast(0.dp), next.size)), colour)
            }
        }
    }
}

@Composable
private fun Playing(media: Media, side: Dp) = Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp)) {
    val palette = LocalPalette.current
    val large = with(LocalDensity.current) { (side * 0.078f).coerceIn(24.dp, 46.dp).toSp() }
    Text(media.title, style = Type.title.copy(fontSize = large, lineHeight = large * 1.15f, letterSpacing = Type.figure.letterSpacing / 2), maxLines = 2, overflow = TextOverflow.Ellipsis)
    if (media.artist.isNotEmpty()) Line(media.artist, style = Type.title.copy(fontWeight = FontWeight.Normal), color = palette.ink.copy(alpha = QUIET))
    if (media.duration > 0) Progress(media)
}

@Composable
private fun Progress(media: Media) {
    val ink = LocalPalette.current.ink
    rememberTick(1_000)
    val done = livePosition(media, LocalSlate.current.link.pcNow()).toFloat() / media.duration
    Spacer(Modifier.padding(top = 18.dp).fillMaxWidth().height(3.dp).drawBehind {
        val round = CornerRadius(size.height / 2)
        drawRoundRect(ink.copy(alpha = 0.22f), cornerRadius = round)
        drawRoundRect(ink.copy(alpha = 0.9f), size = Size(size.width * done, size.height), cornerRadius = round)
    })
}

@Composable
private fun Next(songs: List<Entry>, colour: Boolean) {
    if (songs.isEmpty()) return
    val quiet = LocalPalette.current.ink.copy(alpha = QUIET)
    Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        Line("Next", style = Type.label, color = quiet)
        songs.forEach { song ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
                RemoteCover(song.cover, colour, Modifier.size(44.dp))
                Column(Modifier.weight(1f)) {
                    Line(song.title, style = Type.strong)
                    if (song.sub.isNotEmpty()) Line(song.sub, style = Type.small, color = quiet)
                }
            }
        }
    }
}
