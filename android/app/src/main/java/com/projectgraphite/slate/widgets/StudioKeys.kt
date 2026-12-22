package com.projectgraphite.slate.widgets

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.link.ConsoleChannel
import com.projectgraphite.slate.link.Devices
import com.projectgraphite.slate.link.Obs
import com.projectgraphite.slate.link.Playable
import com.projectgraphite.slate.link.Endpoint
import com.projectgraphite.slate.link.Topic
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.ui.SliderSheet
import com.projectgraphite.slate.ui.ask
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

val MIC_TALK = does("device.talk")

fun talking(held: Boolean, device: String = "") = does("device.talk", "id" to JsonPrimitive(device), "held" to JsonPrimitive(held))

private fun obsKey(label: String, icon: String, action: KeyAction, careful: Boolean = false, face: Slate.(Obs) -> Face?) =
    Ready("OBS", label, icon, action, careful = careful, topics = { listOf(studio.obs) }) {
        val obs by link.topics.studio.obs.value.collectAsStateWithLifecycle()
        obs?.let { if (it.connected) face(it) else Face(note = "OBS is not connected") }
    }

private fun deviceKey(group: String, label: String, icon: String, action: KeyAction, careful: Boolean = false, face: (Devices) -> Face?) =
    Ready(group, label, icon, action, careful = careful, topics = { listOf(studio.devices) }) {
        val devices by link.topics.studio.devices.value.collectAsStateWithLifecycle()
        devices?.let(face)
    }

private fun playerKey(group: String, label: String, icon: String, action: KeyAction, face: Slate.(List<Playable>, List<Playable>) -> Face?) =
    Ready(group, label, icon, action, topics = { listOf(studio.players) }) {
        val players by link.topics.studio.players.value.collectAsStateWithLifecycle()
        players?.let { face(it.sounds, it.radios) }
    }

private val microphoneFace = { devices: Devices ->
    devices.microphone("")?.let { Face(on = it.muted, icon = if (it.muted) "micOff" else "mic", note = if (it.muted) "Muted" else "On") }
}

val studioKeys = listOf(
    onAirKey,
    obsKey("Record", "record", does("obs.record")) { if (it.record.on) Face(on = true, label = "Recording", since = it.record.since, note = "Paused".takeIf { _ -> it.record.paused }) else Face(note = "Off") },
    obsKey("Pause recording", "pause", does("obs.pause")) { if (it.record.paused) Face(on = true, label = "Carry on recording", icon = "play") else null },
    obsKey("Stream", "send", does("obs.stream"), careful = true) { if (it.stream.on) Face(on = true, label = "Live", since = it.stream.since) else Face(note = "Off") },
    obsKey("Replay buffer", "refresh", does("obs.replay")) { Face(on = it.replay.on, note = if (!it.replay.there) "Not set up in OBS" else if (it.replay.on) "On" else "Off") },
    obsKey("Save replay", "download", does("obs.save")) { if (it.replay.on) null else Face(note = "Replay is off") },
    obsKey("Virtual camera", "camera", does("obs.camera")) { Face(on = it.camera.on, note = if (it.camera.on) "On" else "Off") },
    obsKey("Studio mode", "windows", does("obs.studio")) { Face(on = it.studio) },
    obsKey("Cut to live", "next", does("obs.cut")) { if (it.studio) Face(note = it.preview) else Face(note = "Studio mode is off") },
    deviceKey("Studio", "Mute everything", "volumeMute", does("device.panic")) { if (it.silenced > 0) Face(on = true, note = "Muted") else null },
    deviceKey("Studio", "Microphones and camera off", "micOff", does("device.dark")) { devices -> Face(on = devices.inputs.isNotEmpty() && devices.inputs.all(Endpoint::muted)) },
    deviceKey("Studio", "Unmute what Slate muted", "volumeUp", does("device.restore")) { Face(note = if (it.silenced == 0) "Nothing" else "${it.silenced}") },
    deviceKey("Studio", "Lower apps while talking", "volumeDown", does("device.duck")) { Face(on = it.duck.on, note = if (it.duck.on) "${it.duck.percent}%" else "Off") },
    deviceKey("Studio", "Mute the chosen microphone", "mic", does("device.mute"), face = microphoneFace),
    deviceKey("Studio", "Hold to talk", "mic", MIC_TALK, face = microphoneFace),
    Ready("Voicemeeter", "Restart audio engine", "refresh", does("console.restart"), careful = true),
    Ready("Studio", "Stop all sounds", "close", does("sound.stop")),
    playerKey("Radio", "Stop the radio", "close", does("radio.stop")) { _, radios -> radios.firstOrNull { it.playing }?.let { Face(on = true, note = it.name) } },
    playerKey("Radio", "Next station", "next", does("radio.next")) { _, _ -> null },
    playerKey("Radio", "Previous station", "previous", does("radio.previous")) { _, _ -> null },
)

private fun playing(label: String, group: String, icon: String, action: KeyAction, id: String) = playerKey(group, label, icon, action) { sounds, radios ->
    (sounds + radios).firstOrNull { it.id == id && it.playing }?.let { player ->
        val time = player.left(link.pcNow())
        Face(on = true, since = player.since.takeIf { time == null }, note = time?.let(::runningTime) ?: player.title)
    }
}

private fun consoleKey(label: String, action: KeyAction, id: String, what: String) =
    Ready("Voicemeeter", label, if (what == "Mute") "volumeMute" else "mixer", action, topics = { listOf(studio.console) }) {
        val console by link.topics.studio.console.value.collectAsStateWithLifecycle()
        console?.let { known ->
            val channel = (known.strips + known.buses).firstOrNull { it.id == id }
            if (!known.running) Face(note = "Not running")
            else channel?.let { Face(on = it.switched(what), note = it.name) }
        }
    }

fun ConsoleChannel.switched(what: String) = when (what) {
    "Mute" -> muted
    "Solo" -> solo == true
    else -> routes[what] == true
}

private fun senderKey(group: String, label: String, action: KeyAction.Do, id: String, slider: Boolean) =
    Ready(group, label, "send", action, sheet = if (slider) SliderSheet(label, action.act.substringBefore('.'), id) else null, topics = { listOf(studio.senders) })

fun studioReady(action: KeyAction.Do): Ready? {
    val word = { key: String -> (action.with[key] as? JsonPrimitive)?.contentOrNull }
    val name = word("name")
    val id = word("id").orEmpty()
    fun chosen(label: String, icon: String, lit: (Obs) -> Boolean) = obsKey(label, icon, action) { if (lit(it)) Face(on = true) else null }
    return when (action.act) {
        "obs.scene" -> obsKey("Scene $name", "windows", action) { Face(on = it.program == name, note = "Preview".takeIf { _ -> it.studio && it.preview == name }) }
        "obs.source" -> chosen("Source $name", "image") { obs -> obs.sources.any { it.name == name && it.on } }
        "obs.mute" -> obsKey("Mute $name in OBS", "volumeMute", action) { obs -> if (obs.inputs.any { it.name == name && it.muted }) Face(on = true, note = "Muted") else null }
        "obs.transition" -> chosen("Transition $name", "refresh") { it.transition == name }
        "obs.collection" -> chosen("Collection $name", "folder") { it.collection == name }
        "obs.profile" -> chosen("OBS profile $name", "sliders") { it.profile == name }
        "device.profile" -> Ready("Audio profiles", "$name", "sliders", action)
        "device.mute" -> name?.let { deviceKey("Devices", "Mute $it", "volumeMute", action) { devices -> (devices.outputs + devices.inputs).firstOrNull { device -> device.id == id }?.let { device -> Face(on = device.muted, note = if (device.muted) "Muted" else "${device.volume}%") } } }
        "device.default" -> name?.let { deviceKey("Devices", "Use $it", "speaker", action) { devices -> (devices.outputs + devices.inputs).firstOrNull { device -> device.id == id }?.let { device -> Face(on = device.default, note = "Default".takeIf { device.default }) } } }
        "sound.toggle" -> playing("$name", "Soundboard", "music", action, id)
        "radio.toggle" -> playing("$name", "Radio", "radio", action, id)
        "console.toggle" -> word("what")?.let { consoleKey("$name ${if (it == "Mute") "mute" else it}", action, id, it) }
        "midi.send", "osc.send" -> senderKey(if (action.act == "midi.send") "MIDI" else "OSC", "$name", action, id, word("slider") == "true")
        else -> null
    }
}

@Serializable
data class Offered(val act: String, val with: JsonObject = JsonObject(emptyMap()))

@Composable
fun studioChoices(): List<Ready> {
    val slate = LocalSlate.current
    val offered by produceState(emptyList<Offered>()) {
        value = listOf("obs", "device", "sound", "radio", "console", "midi", "osc").flatMap { slate.ask<Offered>("$it.keys") }
    }
    return offered.mapNotNull { studioReady(KeyAction.Do(it.act, it.with)) }
}
