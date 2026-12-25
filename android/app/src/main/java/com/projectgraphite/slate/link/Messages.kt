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
data class PcState(
    val name: String = "PC",
    val locked: Boolean = false,
    val dark: Boolean = false,
    val asleep: Boolean = false,
    val used: Boolean = false,
    val macs: List<String> = emptyList(),
    val abilities: List<String> = emptyList(),
    val region: Region? = null,
) {
    val resting get() = locked || dark || asleep
    val inUse get() = used && !resting
}

@Serializable
data class Off(val topics: Set<String> = emptySet(), val actions: Set<String> = emptySet())

@Serializable
data class ModListed(val id: String, val group: String = "", val name: String = "", val on: Boolean = true, val state: String = "ready", val words: String = "")

@Serializable
data class PersonalKey(val act: String, val mod: String = "", val title: String = "", val titleOn: String = "", val icon: String = "", val on: Boolean? = null)

@Serializable
data class Personal(val keys: List<PersonalKey> = emptyList(), val dark: Boolean = false)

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
    val cpuWatts: Int? = null,
    val fan: Int? = null,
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
    val players: List<Player> = emptyList(),
    val followed: Boolean = true,
)

@Serializable
data class Art(val key: String = "", val image: String? = null)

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
    val celsius: Int? = null,
)

@Serializable
data class LimitWindow(val name: String, val used: Double, val resets: JsonElement? = null, val minutes: Long? = null, val note: String? = null)

@Serializable
data class Plan(
    val name: String,
    val windows: List<LimitWindow> = emptyList(),
    val at: JsonElement? = null,
    val id: String = "",
    val plan: String? = null,
    val extra: String? = null,
    val error: String? = null,
    val details: List<String>? = null,
)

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
    val pressure: Double? = null,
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
    val colour: String? = null,
)

@Serializable
data class FeedEntry(
    val title: String = "",
    val start: String,
    val end: String? = null,
    val allDay: Boolean = false,
    val location: String? = null,
    val notes: String? = null,
    val link: String? = null,
    val calendar: String = "",
    val calendarId: String = "",
    val colour: String? = null,
)

@Serializable
data class StrataCalendar(
    val strata: String = "off",
    val events: List<StrataEntry> = emptyList(),
    val writable: Boolean = false,
    val from: String? = null,
    val to: String? = null,
    val feeds: List<FeedEntry> = emptyList(),
    val problems: List<String> = emptyList(),
    val calendars: List<CalendarSource> = emptyList(),
    val goesTo: List<GoogleTarget> = emptyList(),
    val colours: List<List<String>> = emptyList(),
    val lead: Int = 10,
    val sound: Boolean = true,
)

@Serializable
data class CalendarSource(val id: String, val name: String = "", val about: String = "", val shown: Boolean = true, val colour: String? = null)

@Serializable
data class GoogleTarget(val id: String, val name: String = "", val colour: String? = null, val default: Boolean = false)

@Serializable
data class ReminderRing(val sound: Boolean = true, val entry: StrataEntry? = null, val feed: FeedEntry? = null, val title: String = "", val text: String? = null)

@Serializable
data class Guest(val id: String = "", val name: String = "", val response: String = "")

@Serializable
data class EventDetails(
    val title: String = "",
    val description: String = "",
    val location: String = "",
    val meetingUrl: String? = null,
    val guests: List<Guest> = emptyList(),
    val startsOn: String? = null,
    val startTime: String? = null,
    val endsOn: String? = null,
    val endTime: String? = null,
    val timeZone: String? = null,
    val repeatRule: String? = null,
    val page: String? = null,
)

@Serializable
data class PcApp(val name: String, val id: String, val group: String = "app")

@Serializable
data class FoundPlace(val name: String, val region: String = "", val latitude: Double, val longitude: Double)
