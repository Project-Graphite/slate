package com.projectgraphite.slate.widgets

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.link.Sonar
import com.projectgraphite.slate.link.SonarPreset
import com.projectgraphite.slate.link.Sound
import com.projectgraphite.slate.ui.ask
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonPrimitive
import kotlin.math.abs
import kotlin.math.roundToInt

private fun sonarKey(label: String, icon: String, action: KeyAction, face: (Sonar) -> Face?) =
    Ready("Sonar", label, icon, action, topics = { listOf(sonar) }) {
        val sonar by link.topics.sonar.value.collectAsStateWithLifecycle()
        sonar?.takeIf { it.running }?.let(face)
    }

private fun windowsKey(group: String, label: String, icon: String, action: KeyAction, face: (Sound) -> Face?) =
    Ready(group, label, icon, action, topics = { listOf(sound) }) {
        val sound by link.topics.sound.value.collectAsStateWithLifecycle()
        sound?.let(face)
    }

private val channelNames = listOf("master" to "master", "game" to "game", "chat" to "chat", "media" to "media", "aux" to "aux", "mic" to "microphone")

private val steps = channelNames.flatMap { (channel, name) ->
    listOf(10, -10).map { by ->
        sonarKey("Sonar $name ${if (by > 0) "up" else "down"}", if (by > 0) "volumeUp" else "volumeDown", does("sonar.step", "channel" to JsonPrimitive(channel), "by" to JsonPrimitive(by))) { sonar ->
            sonar.channels.firstOrNull { it.id == channel }?.let { Face(note = "${it.volume.roundToInt()}%") }
        }
    }
}

private val solos = listOf("game", "chat", "media", "aux").map { channel ->
    sonarKey("Only Sonar $channel", "headphones", does("sonar.solo", "channel" to JsonPrimitive(channel))) { if (it.solo == channel) Face(on = true, note = "Only this") else null }
}

private val mixes = listOf("game" to -10, "chat" to 10).map { (side, by) ->
    sonarKey("Chat mix to $side", if (side == "game") "game" else "message", does("sonar.mix", "by" to JsonPrimitive(by))) { sonar ->
        val balance = (sonar.mix.balance * 100).roundToInt()
        Face(note = if (balance == 0) "Centred" else "${abs(balance)}% ${if (balance > 0) "chat" else "game"}")
    }
}

private val windows = listOf("output" to "PC", "input" to "Microphone").flatMap { (side, name) ->
    val level = { sound: Sound -> if (side == "input") sound.input else sound.output }
    listOf(5, -5).map { by ->
        windowsKey("Sound", "$name volume ${if (by > 0) "up" else "down"}", if (by > 0) "volumeUp" else "volumeDown", does("audio.step", "side" to JsonPrimitive(side), "by" to JsonPrimitive(by))) { sound ->
            level(sound)?.let { Face(note = "${it.volume}%") }
        }
    } + windowsKey("Sound", if (side == "input") "Swap microphone" else "Swap output", if (side == "input") "refresh" else "speaker", does("audio.swap", "side" to JsonPrimitive(side))) { sound ->
        level(sound)?.let { now -> now.devices.firstOrNull { it.id == now.id }?.let { Face(note = it.name) } }
    }
}

val mixingKeys = windows + steps + solos + mixes

private fun appMute(app: String) = windowsKey("Apps", "Mute $app", "volumeMute", does("audio.mute", "app" to JsonPrimitive(app))) { sound ->
    if (sound.apps.any { it.name == app && it.muted }) Face(on = true, note = "Muted") else null
}

private fun appSolo(app: String) = windowsKey("Apps", "Only $app", "headphones", does("audio.solo", "app" to JsonPrimitive(app))) { sound ->
    if (sound.solo == app) Face(on = true, note = "Only this") else null
}

private fun presetKey(label: String, id: String) = Ready("Sonar presets", label, "sliders", does("sonar.preset", "id" to JsonPrimitive(id)), topics = { listOf(sonar) }) {
    val sonar by link.topics.sonar.value.collectAsStateWithLifecycle()
    if (sonar?.channels?.any { it.presetId == id } == true) Face(on = true) else null
}

fun soundReady(action: KeyAction.Do): Ready? {
    val word = { key: String -> action.with[key]?.jsonPrimitive?.content }
    return when (action.act) {
        "audio.mute" -> word("app")?.let(::appMute)
        "audio.solo" -> word("app")?.let(::appSolo)
        "sonar.preset" -> word("id")?.let { presetKey("Preset", it) }
        else -> null
    }
}

@Composable
fun soundChoices(): List<Ready> {
    val slate = LocalSlate.current
    val apps by produceState(emptyList<String>()) { value = slate.ask("audio.apps") }
    val presets by produceState(emptyList<SonarPreset>()) { value = slate.ask("sonar.favorites") }
    return apps.flatMap { listOf(appMute(it), appSolo(it)) } + presets.map { presetKey(it.name, it.id) }
}
