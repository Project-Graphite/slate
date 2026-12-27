package com.projectgraphite.slate.widgets

import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateOf
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.layout.heightIn
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.expecting
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.OUTPUTS_WHICH
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.VOICE_DEVICE
import com.projectgraphite.slate.board.VOICE_LOOK
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.link.Endpoint
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Heading
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.LevelRow
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.SoundDeviceSheet
import com.projectgraphite.slate.ui.SoundDevicesSheet
import com.projectgraphite.slate.ui.Type
import kotlinx.serialization.json.put

@Composable
fun OutputsWidget(tile: Tile) {
    val slate = LocalSlate.current
    val devices by slate.link.topics.studio.devices.value.collectAsStateWithLifecycle()
    val peaks = slate.link.topics.studio.devicePeaks.value.collectAsStateWithLifecycle()
    val (silent, expect) = expecting((devices?.silenced ?: 0) > 0)
    Card(
        title = "Sound devices",
        detail = SoundDevicesSheet(),
        corner = { GlyphButton("volumeMute", "Mute everything", active = silent) { expect(true) { slate.perform("device.panic") } } },
        cornerStays = true,
    ) {
        val known = devices ?: return@Card Hint("Waiting for the PC")
        val which = tile[OUTPUTS_WHICH]
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val low = maxHeight < 110.dp
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
                if (which != "inputs") {
                    if (which != "outputs" && !low) Heading("Outputs")
                    known.outputs.forEach { key(it.id) { DeviceRow(it, false, low) { peaks.value?.let { all -> all[it.id] ?: 0 } } } }
                }
                if (which != "outputs") {
                    if (which != "inputs" && !low) Heading("Microphones")
                    known.inputs.forEach { key(it.id) { DeviceRow(it, true, low) { peaks.value?.let { all -> all[it.id] ?: 0 } } } }
                }
            }
        }
    }
}

@Composable
private fun DeviceRow(device: Endpoint, microphone: Boolean, low: Boolean, peak: () -> Int?) {
    val sheets = LocalSheets.current
    Column(Modifier.fillMaxWidth()) {
        Line(
            if (device.default) "${device.name} (default)" else device.name,
            Modifier.fillMaxWidth().clip(ControlShape).clickable(onClickLabel = "Open ${device.name}") { sheets.open(SoundDeviceSheet(device.id, device.name)) }.heightIn(min = if (low) 32.dp else 48.dp).wrapContentHeight(),
            Type.label,
        )
        LevelRow(device, microphone, peak)
    }
}

@Composable
fun VoiceWidget(tile: Tile) {
    val slate = LocalSlate.current
    val devices by slate.link.topics.studio.devices.value.collectAsStateWithLifecycle()
    val peaks = slate.link.topics.studio.devicePeaks.value.collectAsStateWithLifecycle()
    val wanted = tile[VOICE_DEVICE]
    Card(padding = 10.dp) {
        val known = devices ?: return@Card Hint("Waiting for the PC")
        val microphone = known.microphone(wanted) ?: return@Card Hint(if (wanted.isBlank()) "This PC has no microphone" else "No microphone is called $wanted")
        val (muted, expect) = expecting(microphone.muted, microphone.id)
        val mute = rememberPress { expect(!muted) { slate.perform("device.mute") { put("id", microphone.id) } } }
        if (tile[VOICE_LOOK] == "mute") return@Card MuteKey(muted, Modifier.fillMaxSize(), mute)
        BoxWithConstraints(Modifier.fillMaxSize()) {
            if (maxHeight < 110.dp) {
                Row(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
                    MuteKey(muted, Modifier.weight(1f).fillMaxSize(), mute)
                    TalkKey(microphone, Modifier.weight(1f).fillMaxSize())
                }
            } else {
                Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
                    Line(microphone.name, style = Type.label)
                    LevelRow(microphone.copy(muted = muted), true) { peaks.value?.let { it[microphone.id] ?: 0 } }
                    TalkKey(microphone, Modifier.weight(1f).fillMaxWidth())
                }
            }
        }
    }
}

@Composable
private fun MuteKey(muted: Boolean, modifier: Modifier, mute: () -> Unit) {
    val palette = LocalPalette.current
    Box(
        modifier.clip(ControlShape).background(if (muted) palette.accent else palette.raised)
            .clickable(onClickLabel = if (muted) "Unmute" else "Mute", onClick = mute),
        Alignment.Center,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Glyph(if (muted) "micOff" else "mic", tint = if (muted) palette.onInk else palette.ink, size = 28.dp)
            Line(if (muted) "Muted" else "On", style = Type.small, color = if (muted) palette.onInk else palette.muted)
        }
    }
}

@Composable
private fun TalkKey(microphone: Endpoint, modifier: Modifier) {
    val palette = LocalPalette.current
    var down by remember { mutableStateOf(false) }
    Box(modifier.clip(ControlShape).background(if (down) palette.accent else palette.raised).holdToTalk(talking(true, microphone.id), talking(false, microphone.id)) { down = it }, Alignment.Center) {
        Line("Hold to talk", style = Type.label, color = if (down) palette.onInk else palette.ink)
    }
}
