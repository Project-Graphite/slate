package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlin.math.roundToInt

@Serializable
data class SoundDevice(val id: String, val name: String, val excluded: Boolean = false)

@Serializable
data class SoundSide(val id: String, val volume: Int, val muted: Boolean, val devices: List<SoundDevice> = emptyList())

@Serializable
data class SoundApp(
    val name: String,
    val volume: Int,
    val muted: Boolean,
    val icon: Boolean = false,
    val moves: Boolean = false,
    val output: String? = null,
    val recent: Boolean = true,
)

@Serializable
data class Sound(val output: SoundSide? = null, val input: SoundSide? = null, val apps: List<SoundApp> = emptyList(), val solo: String? = null)

@Serializable
data class Peaks(val output: Int = 0, val input: Int? = null, val apps: Map<String, Int> = emptyMap()) {
    fun of(app: String) = apps[app] ?: 0

    fun on(side: String) = if (side == "output") output else input ?: 0

    fun through(channel: SonarChannel, all: List<SonarChannel>, mixer: List<SoundApp>): Int = when (channel.id) {
        "mic" -> input ?: 0
        "master" -> all.filter { it.takesApps && !it.muted }.maxOfOrNull { (through(it, all, mixer) * it.volume / 100).roundToInt() } ?: 0
        else -> channel.apps.maxOfOrNull { app -> mixer.firstOrNull { it.name == app.name }?.takeIf { !it.muted }?.let { of(it.name) * it.volume / 100 } ?: 0 } ?: 0
    }
}

@Serializable
data class SonarPreset(val id: String, val name: String, val favorite: Boolean = false)

@Serializable
data class SonarApp(val name: String, val active: Boolean = false)

@Serializable
data class StreamLevel(val volume: Double = 0.0, val muted: Boolean = false, val on: Boolean? = null)

@Serializable
data class SonarChannel(
    val id: String,
    val name: String,
    val volume: Double = 0.0,
    val muted: Boolean = false,
    val preset: String? = null,
    val presetId: String? = null,
    val presets: List<SonarPreset> = emptyList(),
    val takesApps: Boolean = false,
    val apps: List<SonarApp> = emptyList(),
    val effects: JsonObject? = null,
    val mixes: Map<String, StreamLevel>? = null,
) {
    val off get() = !takesApps && id != "master" && id != "mic"
}

@Serializable
data class ChatMix(val balance: Double = 0.0, val enabled: Boolean = false)

@Serializable
data class Sonar(
    val running: Boolean = false,
    val why: String = "Sonar is not running on the PC",
    val fix: Fix? = null,
    val mode: String = "classic",
    val mix: ChatMix = ChatMix(),
    val solo: String? = null,
    val monitoring: Boolean? = null,
    val streams: Map<String, String?>? = null,
    val channels: List<SonarChannel> = emptyList(),
    val outputs: List<SoundDevice> = emptyList(),
    val inputs: List<SoundDevice> = emptyList(),
    val routes: Map<String, String?> = emptyMap(),
)
