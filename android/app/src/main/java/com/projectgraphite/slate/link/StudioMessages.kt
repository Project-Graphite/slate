package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer

@Serializable
data class ObsSource(val id: Long = 0, val name: String = "", val on: Boolean = false)

@Serializable
data class ObsInput(val name: String = "", val volume: Int = 0, val muted: Boolean = false)

@Serializable
data class ObsRun(
    val on: Boolean = false,
    val paused: Boolean = false,
    val since: Long? = null,
    val ms: Long = 0,
    val reconnecting: Boolean? = null,
    val dropped: Long? = null,
    val total: Long? = null,
    val kbps: Long? = null,
)

@Serializable
data class ObsOutput(val there: Boolean = false, val on: Boolean = false)

@Serializable
data class Obs(
    val connected: Boolean = false,
    val why: String? = null,
    val scenes: List<String> = emptyList(),
    val program: String? = null,
    val preview: String? = null,
    val studio: Boolean = false,
    val sources: List<ObsSource> = emptyList(),
    val inputs: List<ObsInput> = emptyList(),
    val transitions: List<String> = emptyList(),
    val transition: String? = null,
    val duration: Int? = null,
    val record: ObsRun = ObsRun(),
    val stream: ObsRun = ObsRun(),
    val replay: ObsOutput = ObsOutput(),
    val camera: ObsOutput = ObsOutput(),
    val collections: List<String> = emptyList(),
    val collection: String? = null,
    val profiles: List<String> = emptyList(),
    val profile: String? = null,
)

@Serializable
data class Endpoint(
    val id: String = "",
    val name: String = "",
    val volume: Int = 0,
    val muted: Boolean = false,
    val balance: Int? = null,
    val default: Boolean = false,
    val calls: Boolean = false,
)

@Serializable
data class Ducking(val on: Boolean = false, val percent: Int = 30, val apps: List<String> = emptyList())

@Serializable
data class Devices(
    val outputs: List<Endpoint> = emptyList(),
    val inputs: List<Endpoint> = emptyList(),
    val silenced: Int = 0,
    val profiles: List<String> = emptyList(),
    val duck: Ducking = Ducking(),
) {
    fun microphone(wanted: String) =
        if (wanted.isBlank()) inputs.firstOrNull { it.default } else inputs.firstOrNull { it.name.contains(wanted.trim(), ignoreCase = true) }
}

@Serializable
data class Bands(val b: List<Int> = emptyList())

@Serializable
data class Playable(
    val id: String = "",
    val name: String = "",
    val icon: String = "",
    val volume: Int = 100,
    val playing: Boolean = false,
    val since: Long? = null,
    val length: Long? = null,
    val title: String? = null,
    val picture: Boolean = false,
) {
    fun left(now: Long): Long? = if (since == null || length == null) null else (since + length - now).coerceAtLeast(0)
}

@Serializable
data class Players(val sounds: List<Playable> = emptyList(), val radios: List<Playable> = emptyList(), val ends: Long? = null)

class StudioTopics : TopicFamily() {
    val obs = Topic("obs", Obs.serializer())
    val obsLevels = Topic("obslevels", MapSerializer(String.serializer(), Int.serializer()))
    val devices = Topic("devices", Devices.serializer())
    val devicePeaks = Topic("devicepeaks", MapSerializer(String.serializer(), Int.serializer()))
    val spectrum = Topic("spectrum", Bands.serializer())
    val players = Topic("players", Players.serializer())

    override val all = listOf(obs, obsLevels, devices, devicePeaks, spectrum, players)
    override val shownBy = mapOf(
        Kind.OBS to listOf(obs, obsLevels),
        Kind.OUTPUTS to listOf(devices, devicePeaks),
        Kind.VOICE to listOf(devices, devicePeaks),
        Kind.SPECTRUM to listOf(spectrum),
        Kind.SOUNDBOARD to listOf(players),
        Kind.RADIO to listOf(players),
        Kind.ON_AIR to listOf(Topic("privacy", Privacy.serializer()), obs, Topic("capture", Capture.serializer())),
    )
    override val pace = mapOf<Topic<*>, Int>(spectrum to 40, obsLevels to 100, devicePeaks to 100, obs to 300, players to 500, devices to 700)
}
