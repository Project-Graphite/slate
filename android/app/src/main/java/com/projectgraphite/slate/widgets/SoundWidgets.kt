package com.projectgraphite.slate.widgets

import android.util.Base64
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.Media
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.decodeImage
import com.projectgraphite.slate.ui.pictureFilter
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.put
import java.util.Locale

@Composable
fun MediaWidget(colour: Boolean) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val media by slate.link.topics.media.value.collectAsStateWithLifecycle()
    val playing = media?.takeIf { it.title.isNotEmpty() }
    Card {
        if (playing == null) return@Card Hint("Nothing is playing on the PC")
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val tall = maxHeight > 170.dp
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
                Row(Modifier.weight(1f).fillMaxWidth(), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
                    Cover(playing.art, colour, Modifier.fillMaxHeight().aspectRatio(1f, matchHeightConstraintsFirst = true))
                    Column(Modifier.weight(1f), Arrangement.spacedBy(4.dp)) {
                        Text(playing.title, style = Type.title, maxLines = if (tall) 4 else 2, overflow = TextOverflow.Ellipsis)
                        Line(playing.artist, color = palette.muted)
                        if (tall) Line(playing.app, Modifier.padding(top = 4.dp), Type.small, palette.muted)
                    }
                }
                if (tall && playing.duration > 0) Position(playing)
                Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                    GlyphButton("shuffle", "Shuffle", enabled = playing.shuffle != null, active = playing.shuffle == true) { slate.act("media.shuffle") { put("value", playing.shuffle != true) } }
                    GlyphButton("previous", "Previous", enabled = playing.canPrevious) { slate.act("media.previous") }
                    GlyphButton(if (playing.playing) "pause" else "play", if (playing.playing) "Pause" else "Play", size = 60.dp, glyph = 34.dp) { slate.act("media.toggle") }
                    GlyphButton("next", "Next", enabled = playing.canNext) { slate.act("media.next") }
                    GlyphButton(if (playing.repeat == "track") "repeatOne" else "repeat", "Repeat", enabled = playing.repeat != null, active = playing.repeat in listOf("track", "list")) {
                        slate.act("media.repeat") { put("value", when (playing.repeat) { "none" -> "list"; "list" -> "track"; else -> "none" }) }
                    }
                }
            }
        }
    }
}

@Composable
private fun Cover(key: String, colour: Boolean, modifier: Modifier) {
    val art by LocalSlate.current.link.topics.art.value.collectAsStateWithLifecycle()
    val image by produceState<ImageBitmap?>(null, art) {
        value = art?.image?.let { withContext(Dispatchers.Default) { decodeImage(Base64.decode(it, Base64.DEFAULT)) } }
    }
    Box(modifier.clip(ControlShape).background(LocalPalette.current.raised), Alignment.Center) {
        val shown = image
        if (shown != null && art?.key == key) Image(shown, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, colorFilter = pictureFilter(colour))
        else Glyph("music", tint = LocalPalette.current.muted, size = 32.dp)
    }
}

@Composable
private fun Position(media: Media) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    if (media.playing) rememberTick(1_000)
    val position = (media.position + if (media.playing) slate.link.pcNow() - media.updated else 0).coerceIn(0, media.duration)
    val length by rememberUpdatedState(media.duration)
    Column {
        Box(
            Modifier.fillMaxWidth().height(28.dp).pointerInput(media.canSeek) {
                if (media.canSeek) detectTapGestures { slate.act("media.seek") { put("value", (length * it.x / size.width).toLong()) } }
            },
            Alignment.Center,
        ) { Bar(position.toFloat() / media.duration, Modifier.fillMaxWidth().height(4.dp)) }
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            Line(duration(position), style = Type.small, color = palette.muted)
            Line(duration(media.duration), style = Type.small, color = palette.muted)
        }
    }
}

private fun duration(millis: Long) = "%d:%02d".format(Locale.ROOT, millis / 60_000, millis / 1_000 % 60)
