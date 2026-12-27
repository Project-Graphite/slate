package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.decodeFromJsonElement

val wire = Json {
    ignoreUnknownKeys = true
    explicitNulls = false
    coerceInputValues = true
}

inline fun <reified T> JsonElement.understood(): T? = try {
    wire.decodeFromJsonElement<T>(this)
} catch (_: IllegalArgumentException) {
    null
}

const val UNREADABLE = "Slate could not read what the PC sent"

inline fun <reified T> JsonElement.read(): T = understood<T>() ?: throw ActionFailed(UNREADABLE)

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
data class Fix(val title: String, val act: String, val id: String? = null)

@Serializable
data class OffMod(val id: String, val name: String = "", val topics: Set<String> = emptySet(), val actions: Set<String> = emptySet())

@Serializable
data class Off(val topics: Set<String> = emptySet(), val actions: Set<String> = emptySet(), val mods: List<OffMod> = emptyList()) {
    fun behind(uses: List<String>) = mods.firstOrNull { one -> uses.any { it in one.topics || it in one.actions } }
}

@Serializable
data class ModListed(val id: String, val group: String = "", val name: String = "", val on: Boolean = true, val state: String = "ready", val words: String = "")

@Serializable
data class PersonalKey(val act: String, val mod: String = "", val title: String = "", val titleOn: String = "", val icon: String = "", val group: String = "", val on: Boolean? = null, val monitor: String = "")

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
data class PluggedDrive(val id: String, val name: String, val at: Long)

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
data class Film(
    val app: String = "",
    val full: Boolean = false,
    val screen: Int = 0,
    val playing: Boolean? = null,
    val title: String = "",
    val back: Int? = null,
    val forward: Int? = null,
    val subtitles: Boolean = false,
    val next: Boolean = false,
    val timed: Boolean = false,
) {
    val lacks get() = listOfNotNull("jumping back and forward".takeIf { back == null && forward == null }, "subtitles".takeIf { !subtitles }, "the next episode".takeIf { !next })
}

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
data class CalendarEntry(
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
data class PcCalendar(
    val state: String = "off",
    val events: List<CalendarEntry> = emptyList(),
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
data class ReminderRing(val sound: Boolean = true, val entry: CalendarEntry? = null, val feed: FeedEntry? = null, val title: String = "", val text: String? = null)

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
data class PcApp(val name: String, val id: String, val group: String = "app", val used: Long = 0, val likely: Int = 0, val game: Boolean = false)

@Serializable
data class FoundPlace(val name: String, val region: String = "", val latitude: Double, val longitude: Double)
