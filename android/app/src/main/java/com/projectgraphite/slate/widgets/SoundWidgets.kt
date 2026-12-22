package com.projectgraphite.slate.widgets

import android.util.Base64
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.snapping.SnapPosition
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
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
import com.projectgraphite.slate.link.SoundDevice
import com.projectgraphite.slate.ui.AppIcon
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Choice
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Fader
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Heading
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Sheet
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.decodeImage
import com.projectgraphite.slate.ui.pictureFilter
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.put
import java.util.Locale
import kotlin.math.roundToInt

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

private class Strip(
    val key: String,
    val name: String,
    val volume: Int,
    val muted: Boolean,
    val detail: String? = null,
    val muteIcon: String = "volumeMute",
    val peak: () -> Int = { 0 },
    val onMute: () -> Unit,
    val onVolume: (Int) -> Unit,
    val icon: @Composable () -> Unit,
)

@Composable
private fun FaderColumn(strip: Strip, modifier: Modifier) = Column(modifier.fillMaxHeight(), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
    Box(Modifier.size(40.dp), Alignment.Center) { strip.icon() }
    Line(strip.name, style = Type.label)
    Fader(strip.volume, strip.muted, strip.name, Modifier.weight(1f), strip.peak, strip.onVolume)
    GlyphButton(strip.muteIcon, if (strip.muted) "Unmute ${strip.name}" else "Mute ${strip.name}", active = strip.muted, onClick = strip.onMute)
    if (strip.detail != null) Line(strip.detail, style = Type.small, color = LocalPalette.current.muted)
}

@Composable
private fun Faders(strips: List<Strip>) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val room = (maxWidth / 92.dp).toInt()
    val width = (maxWidth + 8.dp) / (if (strips.size > room) room - 0.5f else strips.size.toFloat()) - 8.dp
    val scroll = rememberLazyListState()
    Row(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
        FaderColumn(strips.first(), Modifier.width(width))
        LazyRow(Modifier.weight(1f).fillMaxHeight(), scroll, horizontalArrangement = Arrangement.spacedBy(8.dp), flingBehavior = rememberSnapFlingBehavior(scroll, SnapPosition.Start)) {
            items(strips.drop(1), Strip::key) { FaderColumn(it, Modifier.width(width).animateItem()) }
        }
    }
}

@Composable
fun MixerWidget(colour: Boolean) {
    val slate = LocalSlate.current
    val sound by slate.link.topics.sound.value.collectAsStateWithLifecycle()
    val peaks = slate.link.topics.peaks.value.collectAsStateWithLifecycle()
    val sheets = LocalSheets.current
    val known = sound ?: return Card { Hint("Waiting for the PC") }
    val sides = listOfNotNull(known.output?.let { "output" to it }, known.input?.let { "input" to it }).map { (side, level) ->
        Strip(
            key = "side $side",
            name = if (side == "output") "Volume" else "Microphone",
            volume = level.volume,
            muted = level.muted,
            muteIcon = if (side == "output") "volumeMute" else "mic",
            peak = { if (side == "output") peaks.value?.output ?: 0 else 0 },
            onMute = { slate.act("audio.mute") { put("side", side) } },
            onVolume = { slate.act("audio.volume") { put("side", side); put("value", it) } },
        ) {
            GlyphButton(if (side == "output") "speaker" else "mic", "Choose the $side device", size = 40.dp) { sheets.open(DevicesSheet(side)) }
        }
    }
    val apps = known.apps.map { app ->
        Strip(
            key = app.name,
            name = app.name,
            volume = app.volume,
            muted = app.muted,
            peak = { peaks.value?.apps?.get(app.name) ?: 0 },
            onMute = { slate.act("audio.mute") { put("app", app.name) } },
            onVolume = { slate.act("audio.volume") { put("app", app.name); put("value", it) } },
        ) {
            val plain = @Composable { Glyph("volumeUp") }
            if (app.icon) AppIcon("program", app.name, Modifier.size(28.dp), colour, plain) else plain()
        }
    }
    Card { if (sides.isEmpty() && apps.isEmpty()) Hint("The PC has no sound device") else Faders(sides + apps) }
}

private fun channelIcon(id: String) = when (id) {
    "game" -> "game"
    "chat" -> "message"
    "media" -> "music"
    "aux" -> "sparkle"
    "mic" -> "mic"
    else -> "speaker"
}

@Composable
fun SonarWidget() {
    val slate = LocalSlate.current
    val sonar by slate.link.topics.sonar.value.collectAsStateWithLifecycle()
    val known = sonar
    Card {
        if (known == null) return@Card Hint("Waiting for the PC")
        if (!known.running) return@Card Hint("Sonar is not running on the PC")
        Faders(known.channels.map { channel ->
            Strip(
                key = channel.id,
                name = channel.name,
                volume = channel.volume.roundToInt(),
                muted = channel.muted,
                detail = channel.preset.orEmpty(),
                muteIcon = if (channel.id == "mic") "mic" else "volumeMute",
                onMute = { slate.act("sonar.mute") { put("channel", channel.id) } },
                onVolume = { slate.act("sonar.volume") { put("channel", channel.id); put("value", it) } },
            ) { Glyph(channelIcon(channel.id)) }
        })
    }
}

@Composable
fun RoutingWidget() {
    val slate = LocalSlate.current
    val sonar by slate.link.topics.sonar.value.collectAsStateWithLifecycle()
    val known = sonar
    Card {
        if (known == null) return@Card Hint("Waiting for the PC")
        if (!known.running) return@Card Hint("Sonar is not running on the PC")
        val route = { channel: String, id: String -> slate.act("sonar.route") { put("channel", channel); put("id", id) } }
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
            Line("Output", style = Type.label, color = LocalPalette.current.muted)
            DeviceChoices(known.outputs, known.routes["game"]) { route("output", it) }
            Heading("Microphone")
            DeviceChoices(known.inputs, known.routes["mic"]) { route("mic", it) }
            val mic = known.channels.firstOrNull { it.id == "mic" }
            if (mic != null && mic.presets.isNotEmpty()) {
                Heading("Voice preset")
                mic.presets.filter { it.favorite || it.id == mic.presetId }.ifEmpty { mic.presets }.forEach { preset ->
                    Choice(preset.name, preset.id == mic.presetId, Modifier.fillMaxWidth()) { slate.act("sonar.preset") { put("id", preset.id) } }
                }
            }
        }
    }
}

@Composable
fun DeviceChoices(devices: List<SoundDevice>, current: String?, onChoose: (String) -> Unit) = devices.forEach {
    Choice(it.name, it.id == current, Modifier.fillMaxWidth()) { onChoose(it.id) }
}

class DevicesSheet(private val side: String) : Sheet(if (side == "output") "Output device" else "Input device") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sound by slate.link.topics.sound.value.collectAsStateWithLifecycle()
        val known = if (side == "output") sound?.output else sound?.input
        DeviceChoices(known?.devices.orEmpty(), known?.id) { slate.act("audio.device") { put("side", side); put("id", it) } }
    }
}
