package com.projectgraphite.slate.ui

import android.util.Base64
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Playable
import com.projectgraphite.slate.link.Endpoint
import com.projectgraphite.slate.widgets.ObsParts
import com.projectgraphite.slate.widgets.runningTime
import com.projectgraphite.slate.widgets.switched
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put

class ObsSheet : Sheet("OBS Studio", wide = true) {
    override val topics = listOf("obs", "obslevels")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val known by slate.link.topics.studio.obs.value.collectAsStateWithLifecycle()
        val obs = known?.takeIf { it.connected } ?: return Text(known?.why ?: "Waiting for the PC", color = LocalPalette.current.muted)
        ObsParts(obs, "all")
        if (obs.transitions.isNotEmpty()) {
            Heading("Transition")
            Options(obs.transitions, obs.transition.orEmpty(), { it }) { slate.act("obs.transition") { put("name", it) } }
            obs.duration?.let { duration ->
                Heading("Transition length")
                Options((listOf(50, 150, 300, 500, 1_000, 2_000) + duration).distinct().sorted(), duration, { "$it ms" }) { slate.act("obs.duration") { put("value", it) } }
            }
        }
        if (obs.collections.size > 1) {
            Heading("Scene collection")
            Options(obs.collections, obs.collection.orEmpty(), { it }) { slate.act("obs.collection") { put("name", it) } }
        }
        if (obs.profiles.size > 1) {
            Heading("Profile")
            Options(obs.profiles, obs.profile.orEmpty(), { it }) { slate.act("obs.profile") { put("name", it) } }
        }
    }
}

class SoundDevicesSheet : Sheet("Sound devices") {
    override val topics = listOf("devices")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val known by slate.link.topics.studio.devices.value.collectAsStateWithLifecycle()
        val devices = known ?: return Text("Waiting for the PC", color = LocalPalette.current.muted)
        var name by remember { mutableStateOf("") }
        val apps by produceState(emptyList<String>()) { value = slate.ask("audio.apps") }
        TextButton("Mute everything", Modifier.fillMaxWidth(), "volumeMute", strong = true) { slate.act("device.panic") }
        TextButton("Microphones and camera off", Modifier.fillMaxWidth(), "micOff") { slate.act("device.dark") }
        if (devices.silenced > 0) TextButton("Unmute what Slate muted (${devices.silenced})", Modifier.fillMaxWidth(), "volumeUp") { slate.act("device.restore") }
        Heading("Audio profiles")
        devices.profiles.forEach { profile ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Choice(profile, false, Modifier.weight(1f)) { slate.act("device.profile") { put("name", profile) } }
                GlyphButton("refresh", "Save the present sound as $profile") { slate.act("device.profile-save") { put("name", profile) } }
                GlyphButton("trash", "Delete $profile") { slate.act("device.profile-delete") { put("name", profile) } }
            }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            TextBox(name, "Name of a new profile", Modifier.weight(1f)) { name = it }
            TextButton("Save", enabled = name.isNotBlank()) {
                slate.act("device.profile-save") { put("name", name) }
                name = ""
            }
        }
        Heading("Lower other apps while you talk")
        Options(listOf(false, true), devices.duck.on, { if (it) "On" else "Off" }) { slate.act("device.duck") { put("on", it) } }
        Options((listOf(0, 10, 20, 30, 50, 70) + devices.duck.percent).distinct().sorted(), devices.duck.percent, { "To $it%" }) { slate.act("device.duck") { put("percent", it) } }
        Choice("Every other app", devices.duck.apps.isEmpty(), Modifier.fillMaxWidth()) { slate.act("device.duck") { put("every", true) } }
        (apps + devices.duck.apps).distinct().forEach { app ->
            Choice(app, app in devices.duck.apps, Modifier.fillMaxWidth()) { slate.act("device.duck") { put("app", app) } }
        }
    }
}

class SoundDeviceSheet(private val id: String, name: String) : Sheet(name) {
    override val topics = listOf("devices")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val devices by slate.link.topics.studio.devices.value.collectAsStateWithLifecycle()
        val input = devices?.inputs?.any { it.id == id } == true
        val device = devices?.run { outputs + inputs }?.firstOrNull { it.id == id } ?: return Text("This device is gone.", color = LocalPalette.current.muted)
        LevelRow(device)
        device.balance?.let { balance ->
            Heading("Balance, left to right")
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Slide(balance, device.muted, "Balance of ${device.name}", Modifier.weight(1f)) { value ->
                    slate.link.send("device.balance.volume") {
                        put("id", id)
                        put("value", value)
                    }
                }
                TextButton("Centre") {
                    slate.act("device.balance.volume") {
                        put("id", id)
                        put("value", 50)
                    }
                }
            }
        }
        Choice(if (input) "Default microphone" else "Default output", device.default, Modifier.fillMaxWidth()) { slate.act("device.default") { put("id", id) } }
        Choice(if (input) "Microphone for calls" else "Output for calls", device.calls, Modifier.fillMaxWidth()) {
            slate.act("device.default") {
                put("id", id)
                put("calls", true)
            }
        }
    }
}

@Composable
fun LevelRow(device: Endpoint) {
    val slate = LocalSlate.current
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Slide(device.volume, device.muted, device.name, Modifier.weight(1f)) { value ->
            slate.link.send("device.volume") {
                put("id", device.id)
                put("value", value)
            }
        }
        Line("${device.volume}", Modifier.width(36.dp), Type.strong)
        GlyphButton("volumeMute", if (device.muted) "Unmute ${device.name}" else "Mute ${device.name}", active = device.muted) { slate.act("device.mute") { put("id", device.id) } }
    }
}

class SliderSheet(private val name: String, private val family: String, private val id: String) : Sheet(name) {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        Slide(0, false, name, Modifier.fillMaxWidth()) { value ->
            slate.link.send("$family.volume") {
                put("id", id)
                put("value", value)
            }
        }
        TextButton("Send the saved message", Modifier.fillMaxWidth(), "send") { slate.act("$family.send") { put("id", id) } }
    }
}

@Serializable
data class Station(val id: String = "", val name: String = "", val address: String = "", val picture: String = "", val country: String = "", val codec: String = "", val bitrate: Int = 0)

@Composable
fun StationPicture(station: Playable, modifier: Modifier = Modifier) {
    val slate = LocalSlate.current
    val picture by produceState<ImageBitmap?>(null, station.id, station.picture) {
        value = if (!station.picture) null else try {
            decodeImage(Base64.decode(slate.link.act("radio.picture") { put("id", station.id) }.jsonPrimitive.content, Base64.DEFAULT))
        } catch (_: ActionFailed) {
            null
        }
    }
    picture?.let { Image(it, null, modifier.size(32.dp)) } ?: Glyph("radio", modifier, size = 32.dp)
}

class RadioSheet : Sheet("Radio") {
    override val topics = listOf("players")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val scope = rememberCoroutineScope()
        val players by slate.link.topics.studio.players.value.collectAsStateWithLifecycle()
        var query by remember { mutableStateOf("") }
        var found by remember { mutableStateOf<List<Station>?>(null) }
        players?.radios.orEmpty().forEach { station ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                StationPicture(station)
                Line(station.name, Modifier.weight(1f))
                Slide(station.volume, false, "Volume of ${station.name}", Modifier.weight(1f)) { value ->
                    slate.link.send("radio.volume") {
                        put("id", station.id)
                        put("value", value)
                    }
                }
                GlyphButton("trash", "Remove ${station.name}") { slate.act("radio.forget") { put("id", station.id) } }
            }
        }
        Heading("Stop the radio after")
        Options(listOf(0, 15, 30, 60, 90), -1, { if (it == 0) "Off" else "$it min" }) { slate.act("radio.timer") { put("value", it) } }
        players?.ends?.let { ends ->
            rememberTick(1_000)
            Text("Stops in ${runningTime(ends - slate.link.pcNow())}", color = LocalPalette.current.muted)
        }
        Heading("Find a station")
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            TextBox(query, "Station name", Modifier.weight(1f)) { query = it }
            GlyphButton("search", "Search", enabled = query.isNotBlank()) { scope.launch { found = slate.ask("radio.search") { put("query", query) } } }
        }
        Text("The search goes from the PC to the public Radio Browser directory.", color = LocalPalette.current.muted, style = Type.small)
        if (found?.isEmpty() == true) Text("No station was found.", color = LocalPalette.current.muted)
        found?.forEach { station ->
            Choice(station.name, false, Modifier.fillMaxWidth(), listOf(station.country, station.codec, "${station.bitrate} kbps").filter(String::isNotBlank).joinToString(", ")) {
                slate.act("radio.add") {
                    put("id", station.id)
                    put("name", station.name)
                    put("address", station.address)
                    put("picture", station.picture)
                }
            }
        }
    }
}

class ConsoleChannelSheet(private val id: String, name: String) : Sheet(name) {
    override val topics = listOf("console")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val console by slate.link.topics.studio.console.value.collectAsStateWithLifecycle()
        val channel = console?.run { strips + buses }?.firstOrNull { it.id == id } ?: return Text("Voicemeeter is not running.", color = LocalPalette.current.muted)
        Line("${channel.db} dB", style = Type.title)
        (listOfNotNull("Mute", "Solo".takeIf { channel.solo != null }) + channel.routes.keys).forEach { what ->
            Choice(if (what in channel.routes) "Send to $what" else what, channel.switched(what), Modifier.fillMaxWidth()) {
                slate.act("console.toggle") {
                    put("id", id)
                    put("what", what)
                }
            }
        }
        Heading("Audio engine")
        HoldButton("Hold to restart", Modifier.fillMaxWidth(), "refresh") { slate.act("console.restart") }
    }
}
