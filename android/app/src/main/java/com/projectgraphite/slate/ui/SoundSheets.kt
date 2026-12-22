package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.Sonar
import com.projectgraphite.slate.link.SonarChannel
import com.projectgraphite.slate.link.SonarPreset
import com.projectgraphite.slate.widgets.DeviceChoices
import com.projectgraphite.slate.widgets.channelIcon
import com.projectgraphite.slate.widgets.hiddenApps
import com.projectgraphite.slate.widgets.hiding
import com.projectgraphite.slate.widgets.refusal
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.put
import kotlin.math.roundToInt

private val ON_OFF = listOf(false, true)

private fun onOff(on: Boolean) = if (on) "On" else "Off"

@Composable
private fun VolumeRow(volume: Int, muted: Boolean, name: String, onMute: () -> Unit, onVolume: (Int) -> Unit) =
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Slide(volume, muted, name, Modifier.weight(1f), onChange = onVolume)
        Line("$volume", Modifier.width(36.dp), Type.strong)
        GlyphButton("volumeMute", if (muted) "Unmute $name" else "Mute $name", active = muted, onClick = onMute)
    }

@Composable
fun ChatMixSlide(balance: Double) {
    val slate = LocalSlate.current
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Glyph("game", size = 20.dp, description = "Towards game")
        Slide(((balance + 1) * 50).roundToInt(), false, "Chat mix", Modifier.weight(1f)) { slate.act("sonar.mix") { put("value", it * 2 - 100) } }
        Glyph("message", size = 20.dp, description = "Towards chat")
    }
}

@Composable
private fun WithSonar(content: @Composable (Sonar) -> Unit) {
    val sonar by LocalSlate.current.link.topics.sonar.value.collectAsStateWithLifecycle()
    val known = sonar
    if (known == null) Line("Waiting for the PC", color = LocalPalette.current.muted)
    else if (!known.running) Line("Sonar is not running on the PC", color = LocalPalette.current.muted)
    else content(known)
}

@Composable
private fun WithChannel(id: String, content: @Composable (Sonar, SonarChannel) -> Unit) =
    WithSonar { sonar -> sonar.channels.firstOrNull { it.id == id }?.let { content(sonar, it) } }

class SonarSheet : Sheet("Sonar") {
    override val topics = listOf("sonar")

    @Composable
    override fun ColumnScope.Content() = WithSonar { sonar ->
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val route = { channel: String, id: String, mix: String? ->
            slate.act("sonar.route") { put("channel", channel); put("id", id); if (mix != null) put("mix", mix) }
        }
        if (sonar.mix.enabled) {
            Heading("Chat mix")
            ChatMixSlide(sonar.mix.balance)
            TextButton("Centre", Modifier.fillMaxWidth(), enabled = sonar.mix.balance != 0.0) { slate.act("sonar.mix") { put("by", -sonar.mix.balance * 100) } }
        }
        sonar.solo?.let { solo -> TextButton("Bring the other channels back", Modifier.fillMaxWidth(), "volumeUp") { slate.act("sonar.solo") { put("channel", solo) } } }
        Heading("Channels")
        sonar.channels.forEach { channel ->
            Choice(channel.name, false, Modifier.fillMaxWidth(), listOfNotNull("${channel.volume.roundToInt()}%", "Muted".takeIf { channel.muted }, channel.preset).joinToString(", ")) {
                sheets.open(ChannelSheet(channel.id, channel.name))
            }
        }
        Heading("Output for every channel")
        DeviceChoices(sonar.outputs, sonar.routes["game"].takeIf { game -> listOf("chat", "media", "aux").all { sonar.routes[it] == game } }) { route("output", it, null) }
        Heading("Microphone")
        DeviceChoices(sonar.inputs, sonar.routes["mic"]) { route("mic", it, null) }
        Heading("Streamer mode")
        if (sonar.mode != "stream") {
            HoldButton("Hold to turn streamer mode on", Modifier.fillMaxWidth(), "record") { slate.act("sonar.mode") { put("id", "stream") } }
        } else {
            HoldButton("Hold to turn streamer mode off", Modifier.fillMaxWidth(), "close") { slate.act("sonar.mode") { put("id", "classic") } }
            Heading("Stream monitoring")
            Options(ON_OFF, sonar.monitoring == true, ::onOff) { slate.act("sonar.monitor") { put("on", it) } }
            listOf("streaming" to "Stream mix goes to", "monitoring" to "Monitor mix goes to").forEach { (mix, title) ->
                Heading(title)
                DeviceChoices(sonar.outputs, sonar.streams?.get(mix)) { route("output", it, mix) }
            }
        }
    }
}

class ChannelSheet(private val id: String, name: String) : Sheet(name) {
    override val topics = listOf("sonar", "audio")

    @Composable
    override fun ColumnScope.Content() = WithChannel(id) { sonar, channel ->
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val sound by slate.link.topics.sound.value.collectAsStateWithLifecycle()
        val mute = { mix: String? -> slate.act("sonar.mute") { put("channel", id); if (mix != null) put("mix", mix) } }
        val volume = { mix: String?, value: Int -> slate.act("sonar.volume") { put("channel", id); put("value", value); if (mix != null) put("mix", mix) } }
        val mixes = channel.mixes
        if (mixes == null) {
            VolumeRow(channel.volume.roundToInt(), channel.muted, channel.name, { mute(null) }) { volume(null, it) }
        } else {
            listOf("monitoring" to "You hear", "streaming" to "Your stream hears").forEach { (mix, title) ->
                val level = mixes[mix] ?: return@forEach
                Heading(title)
                VolumeRow(level.volume.roundToInt(), level.muted, "${channel.name}, $title", { mute(mix) }) { volume(mix, it) }
                if (level.on != null) Options(ON_OFF, level.on, { if (it) "In this mix" else "Left out" }) {
                    slate.act("sonar.stream") { put("channel", id); put("mix", mix); put("on", it) }
                }
            }
        }
        if (id in listOf("game", "chat", "media", "aux")) {
            Choice("Play only this channel", sonar.solo == id, Modifier.fillMaxWidth()) { slate.act("sonar.solo") { put("channel", id) } }
        }
        if (channel.effects != null) {
            Heading("Preset")
            channel.presets.forEach { preset ->
                Choice(preset.name, preset.id == channel.presetId, Modifier.fillMaxWidth()) { slate.act("sonar.preset") { put("id", preset.id) } }
            }
            TextButton("All presets", Modifier.fillMaxWidth(), "search") { sheets.open(PresetsSheet(id, channel.name)) }
            TextButton("Equaliser", Modifier.fillMaxWidth(), "sliders") { sheets.open(EqualiserSheet(id, channel.name)) }
            TextButton(if (id == "mic") "Microphone effects" else "Sound effects", Modifier.fillMaxWidth(), "sparkle") { sheets.open(EffectsSheet(id, channel.name)) }
        }
        if (id != "master") {
            Heading(if (id == "mic") "Microphone" else "Output device")
            DeviceChoices(if (id == "mic") sonar.inputs else sonar.outputs, sonar.routes[id]) { slate.act("sonar.route") { put("channel", id); put("id", it) } }
        }
        if (channel.takesApps) {
            Heading("Apps")
            if (channel.apps.isEmpty()) Line("No app plays here", color = LocalPalette.current.muted)
            channel.apps.forEach { app ->
                val level = sound?.apps?.firstOrNull { it.name == app.name }
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    AppIcon("program", app.name, Modifier.size(28.dp), false) { Glyph("volumeUp", size = 28.dp) }
                    TextButton(app.name, Modifier.weight(1f)) { sheets.open(AppSheet(app.name)) }
                    if (level != null) GlyphButton("volumeMute", if (level.muted) "Unmute ${app.name}" else "Mute ${app.name}", active = level.muted) {
                        slate.act("audio.mute") { put("app", app.name) }
                    }
                }
            }
        }
        if (id == "media" || id == "aux") {
            val on = channel.takesApps
            HoldButton("Hold to turn ${channel.name} ${if (on) "off" else "on"}", Modifier.fillMaxWidth(), "power") { slate.act("sonar.enable") { put("channel", id); put("on", !on) } }
        }
    }
}

class PresetsSheet(private val id: String, name: String) : Sheet("$name presets", scrolls = false) {
    override val topics = listOf("sonar")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val scope = rememberCoroutineScope()
        val sonar by slate.link.topics.sonar.value.collectAsStateWithLifecycle()
        val current = sonar?.channels?.firstOrNull { it.id == id }?.presetId
        var query by remember { mutableStateOf("") }
        var starred by remember { mutableIntStateOf(0) }
        val found by produceState<List<SonarPreset>?>(null, query, starred) {
            delay(250)
            value = slate.ask("sonar.presets") { put("channel", id); put("query", query.trim()) }
        }
        TextBox(query, "Search presets") { query = it }
        val shown = found ?: return Line("Reading the presets", color = LocalPalette.current.muted)
        if (shown.isEmpty()) Line("No preset has that name", color = LocalPalette.current.muted)
        LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            items(shown, SonarPreset::id) { preset ->
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    Choice(preset.name, preset.id == current, Modifier.weight(1f)) { slate.act("sonar.preset") { put("id", preset.id) } }
                    GlyphButton("star", if (preset.favorite) "Remove ${preset.name} from favourites" else "Add ${preset.name} to favourites", active = preset.favorite) {
                        scope.launch {
                            slate.perform("sonar.favorite") { put("id", preset.id) }
                            starred++
                        }
                    }
                }
            }
        }
    }
}

class AppSheet(private val app: String, private val tile: String? = null) : Sheet(app) {
    override val topics = listOf("audio", "peaks", "sonar")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val sound by slate.link.topics.sound.value.collectAsStateWithLifecycle()
        val sonar by slate.link.topics.sonar.value.collectAsStateWithLifecycle()
        val peaks by slate.link.topics.peaks.value.collectAsStateWithLifecycle()
        val known = sound?.apps?.firstOrNull { it.name == app }
        if (known == null) return Line("$app makes no sound now", color = palette.muted)
        VolumeRow(known.volume, known.muted, app, { slate.act("audio.mute") { put("app", app) } }) { slate.act("audio.volume") { put("app", app); put("value", it) } }
        peaks?.let { Bar((it.apps[app] ?: 0) / 100f, Modifier.fillMaxWidth().height(6.dp)) }
        Choice("Play only this app", sound?.solo == app, Modifier.fillMaxWidth()) { slate.act("audio.solo") { put("app", app) } }
        val channels = sonar?.channels.orEmpty()
        val on = channels.firstOrNull { channel -> channel.apps.any { it.name == app } }
        if (on != null) {
            Heading("Sonar channel")
            channels.filter { it.id !in listOf("master", "mic") }.forEach { channel ->
                Choice(channel.name, channel.id == on.id, Modifier.fillMaxWidth(), "Turned off".takeIf { !channel.takesApps }) {
                    if (channel.takesApps) slate.act("sonar.move") { put("id", app); put("channel", channel.id) }
                    else slate.notify(refusal(channel))
                }
            }
        }
        if (known.moves) {
            Heading("Output device")
            val route = { id: String -> slate.act("audio.route") { put("app", app); put("id", id) } }
            Choice("Default", known.output == null, Modifier.fillMaxWidth()) { route("") }
            DeviceChoices(sound?.output?.devices.orEmpty(), known.output, route)
        }
        if (tile != null) TextButton("Hide from this mixer", Modifier.fillMaxWidth(), "close") {
            slate.store.changeTile(tile) { it.hiding(it.hiddenApps + app) }
            sheets.back()
        }
    }
}

class DeviceSheet(private val side: String) : Sheet(if (side == "output") "Output device" else "Input device") {
    override val topics = listOf("audio", "peaks")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sound by slate.link.topics.sound.value.collectAsStateWithLifecycle()
        val peaks by slate.link.topics.peaks.value.collectAsStateWithLifecycle()
        val known = (if (side == "output") sound?.output else sound?.input) ?: return Line("The PC has no such device", color = LocalPalette.current.muted)
        VolumeRow(known.volume, known.muted, title, { slate.act("audio.mute") { put("side", side) } }) { slate.act("audio.volume") { put("side", side); put("value", it) } }
        peaks?.let { Bar(((if (side == "output") it.output else it.input ?: 0)) / 100f, Modifier.fillMaxWidth().height(6.dp)) }
        Heading("Use")
        DeviceChoices(known.devices, known.id) { slate.act("audio.device") { put("side", side); put("id", it) } }
    }
}

class MixerSheet(private val tile: String) : Sheet("Windows sound") {
    override val topics = listOf("audio")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val sound by slate.link.topics.sound.value.collectAsStateWithLifecycle()
        val board by slate.store.board.collectAsStateWithLifecycle()
        val hidden = board.pages.firstNotNullOfOrNull { page -> page.tiles.firstOrNull { it.id == tile } }?.hiddenApps.orEmpty()
        val known = sound ?: return Line("Waiting for the PC", color = LocalPalette.current.muted)
        listOfNotNull(known.output?.let { "output" to it }, known.input?.let { "input" to it }).forEach { (side, level) ->
            Choice(if (side == "output") "Output" else "Microphone", false, Modifier.fillMaxWidth(), level.devices.firstOrNull { it.id == level.id }?.name) {
                sheets.open(DeviceSheet(side))
            }
        }
        known.solo?.let { solo -> TextButton("Bring the other apps back", Modifier.fillMaxWidth(), "volumeUp") { slate.act("audio.solo") { put("app", solo) } } }
        Heading("Apps")
        known.apps.forEach { app ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                TextButton(app.name, Modifier.weight(1f)) { sheets.open(AppSheet(app.name, tile)) }
                if (app.name in hidden) TextButton("Show") { slate.store.changeTile(tile) { it.hiding(it.hiddenApps - app.name) } }
                GlyphButton("volumeMute", if (app.muted) "Unmute ${app.name}" else "Mute ${app.name}", active = app.muted) { slate.act("audio.mute") { put("app", app.name) } }
            }
        }
    }
}
