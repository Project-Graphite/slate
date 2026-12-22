package com.projectgraphite.slate.widgets

import androidx.compose.foundation.gestures.snapping.SnapPosition
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.SoundDevice
import com.projectgraphite.slate.ui.AppIcon
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Choice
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
import kotlinx.serialization.json.put
import kotlin.math.roundToInt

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
