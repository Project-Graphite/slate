package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement

val wire = Json {
    ignoreUnknownKeys = true
    explicitNulls = false
    coerceInputValues = true
}

@Serializable
data class PcState(val name: String = "PC", val locked: Boolean = false)

@Serializable
data class GpuStats(
    val name: String = "GPU",
    val load: Int? = null,
    val temp: Int? = null,
    val watts: Int? = null,
    val fan: Int? = null,
    val mhz: Int? = null,
    val used: Double? = null,
    val total: Double? = null,
)

@Serializable
data class Disk(val name: String, val read: Long = 0, val write: Long = 0, val busy: Double = 0.0)

@Serializable
data class Stats(
    val cpu: Double? = null,
    val cpuMhz: Int? = null,
    val cpuTemp: Int? = null,
    val used: Double? = null,
    val total: Double? = null,
    val gpu: GpuStats? = null,
    val down: Long? = null,
    val up: Long? = null,
    val disks: List<Disk> = emptyList(),
    val uptime: Long = 0,
)

@Serializable
data class Drive(val name: String, val used: Double, val total: Double)

@Serializable
data class PcProcess(val name: String, val cpu: Double, val mb: Long, val count: Int, val pid: Long, val born: String, val safe: Boolean, val io: Long = 0)

@Serializable
data class Media(
    val app: String = "",
    val title: String = "",
    val artist: String = "",
    val album: String = "",
    val playing: Boolean = false,
    val position: Long = 0,
    val updated: Long = 0,
    val duration: Long = 0,
    val shuffle: Boolean? = null,
    val repeat: String? = null,
    val canSeek: Boolean = false,
    val canNext: Boolean = false,
    val canPrevious: Boolean = false,
    val art: String = "",
)

@Serializable
data class Art(val key: String = "", val image: String? = null)

@Serializable
data class SoundDevice(val id: String, val name: String)

@Serializable
data class SoundSide(val id: String, val volume: Int, val muted: Boolean, val devices: List<SoundDevice> = emptyList())

@Serializable
data class SoundApp(val name: String, val volume: Int, val muted: Boolean, val icon: Boolean = false)

@Serializable
data class Sound(val output: SoundSide? = null, val input: SoundSide? = null, val apps: List<SoundApp> = emptyList())

@Serializable
data class Peaks(val output: Int = 0, val apps: Map<String, Int> = emptyMap())

@Serializable
data class SonarPreset(val id: String, val name: String, val favorite: Boolean = false)

@Serializable
data class SonarChannel(
    val id: String,
    val name: String,
    val volume: Double = 0.0,
    val muted: Boolean = false,
    val preset: String? = null,
    val presetId: String? = null,
    val presets: List<SonarPreset> = emptyList(),
)

@Serializable
data class Sonar(
    val running: Boolean = false,
    val channels: List<SonarChannel> = emptyList(),
    val outputs: List<SoundDevice> = emptyList(),
    val inputs: List<SoundDevice> = emptyList(),
    val routes: Map<String, String> = emptyMap(),
)

@Serializable
data class Battery(
    val name: String,
    val level: Int,
    val kind: String = "other",
    val charging: Boolean? = null,
    val away: Boolean = false,
    val seen: Long? = null,
    val label: String? = null,
    val icon: String? = null,
    val warn: Int? = null,
    val hidden: Boolean = false,
    val pinned: Boolean = false,
    val charged: Long? = null,
    val left: Long? = null,
)

@Serializable
data class AgentSession(
    val id: String,
    val title: String? = null,
    val provider: String? = null,
    val project: String? = null,
    val state: String = "idle",
    val doing: String? = null,
    val at: Long = 0,
    val done: Int = 0,
    val tasks: Int = 0,
)

@Serializable
data class Question(val text: String, val multi: Boolean = false, val options: List<String> = emptyList())

@Serializable
data class AgentRequest(
    val id: Long,
    val session: String,
    val kind: String = "tool",
    val tool: String = "",
    val preview: String? = null,
    val plan: String? = null,
    val questions: List<Question> = emptyList(),
)

@Serializable
data class Agents(val running: Boolean = false, val sessions: List<AgentSession> = emptyList(), val requests: List<AgentRequest> = emptyList())

@Serializable
data class LimitWindow(val name: String, val used: Double, val resets: JsonElement? = null)

@Serializable
data class Plan(val name: String, val windows: List<LimitWindow> = emptyList())

@Serializable
data class LatticeSession(
    val id: String,
    val agent: String? = null,
    val title: String = "",
    val folder: String? = null,
    val branch: String? = null,
    val model: String? = null,
    val state: String? = null,
    val doing: String? = null,
    val at: Long = 0,
    val pinned: Boolean = false,
    val resumable: Boolean = false,
)

@Serializable
data class ModelUse(val agent: String, val name: String, val tokens: Long)

@Serializable
data class Lattice(
    val running: Boolean = false,
    val sessions: List<LatticeSession> = emptyList(),
    val folders: List<String> = emptyList(),
    val agents: List<String> = emptyList(),
    val days: List<List<Long>> = emptyList(),
    val models: List<ModelUse> = emptyList(),
    val limits: List<Plan> = emptyList(),
)

@Serializable
data class WeatherHour(
    val time: String,
    val temp: Double,
    val code: Int,
    val day: Int = 1,
    val chance: Int? = null,
    val wind: Double? = null,
    val uv: Double? = null,
)

@Serializable
data class WeatherDay(
    val date: String,
    val code: Int,
    val high: Double,
    val low: Double,
    val sunrise: String? = null,
    val sunset: String? = null,
    val uv: Double? = null,
    val rain: Double? = null,
    val chance: Int? = null,
    val wind: Double? = null,
)

@Serializable
data class Weather(
    val place: String? = null,
    val temp: Double? = null,
    val feels: Double? = null,
    val humidity: Double? = null,
    val wind: Double? = null,
    val code: Int = 0,
    val day: Boolean = true,
    val hours: List<WeatherHour> = emptyList(),
    val days: List<WeatherDay> = emptyList(),
    val direction: Double? = null,
    val rain: Double? = null,
    val uv: Double? = null,
    val air: Air? = null,
    val places: List<SavedPlace> = emptyList(),
)

@Serializable
data class StrataEntry(
    val title: String,
    val kind: String = "event",
    val allDay: Boolean = false,
    val start: String,
    val end: String? = null,
    val location: String? = null,
    val itemId: String? = null,
    val calendarId: String? = null,
    val uid: String? = null,
)

@Serializable
data class StrataCalendar(
    val strata: String = "off",
    val events: List<StrataEntry> = emptyList(),
    val writable: Boolean = false,
    val from: String? = null,
    val to: String? = null,
)

@Serializable
data class PcApp(val name: String, val id: String)

@Serializable
data class FoundPlace(val name: String, val region: String = "", val latitude: Double, val longitude: Double)
