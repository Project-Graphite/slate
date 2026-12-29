package com.projectgraphite.slate.link

import android.util.Log
import com.projectgraphite.slate.board.Kind
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.serialization.KSerializer
import kotlinx.serialization.SerializationException
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import java.util.concurrent.ConcurrentHashMap

class Topic<T : Any> internal constructor(val key: String, private val serializer: KSerializer<T>) {
    private val current = MutableStateFlow<T?>(null)
    val value: StateFlow<T?> = current

    internal fun accept(element: JsonElement) {
        current.value = if (element is JsonNull) null else try {
            wire.decodeFromJsonElement(serializer, element)
        } catch (error: SerializationException) {
            Log.w("Slate", "topic $key was not understood", error)
            return
        }
    }

    internal fun clear() {
        current.value = null
    }
}

abstract class TopicFamily {
    abstract val all: List<Topic<*>>
    abstract val shownBy: Map<Kind, List<Topic<*>>>
    open val pace: Map<Topic<*>, Int> = emptyMap()
    open val kept: Set<Topic<*>> = emptySet()
}

class Topics {
    val pc = Topic("pc", PcState.serializer())
    val off = Topic("off", Off.serializer())
    val mods = Topic("mods", Mods.serializer())
    val asking = Topic("asking", Asking.serializer())
    private val views = ConcurrentHashMap<String, Topic<ModView>>()
    fun view(widget: String) = viewed("mod.${widget.replace('/', '.')}")
    private fun viewed(key: String) = views.getOrPut(key) { Topic(key, ModView.serializer()) }
    val personal = Topic("personal", Personal.serializer())
    val stats = Topic("stats", Stats.serializer())
    val drives = Topic("drives", ListSerializer(Drive.serializer()))
    val plugged = Topic("plugged", ListSerializer(PluggedDrive.serializer()))
    val processes = Topic("processes", ListSerializer(PcProcess.serializer()))
    val media = Topic("media", Media.serializer())
    val art = Topic("art", Art.serializer())
    val film = Topic("film", Film.serializer())
    val sound = Topic("audio", Sound.serializer())
    val peaks = Topic("peaks", Peaks.serializer())
    val sonar = Topic("sonar", Sonar.serializer())
    val batteries = Topic("batteries", ListSerializer(Battery.serializer()))
    val capture = Topic("capture", Capture.serializer())
    val discord = Topic("discord", Discord.serializer())
    val discordLists = Topic("discordlist", DiscordLists.serializer())
    val discordChat = Topic("discordchat", DiscordChat.serializer())
    val weather = Topic("weather", Weather.serializer())
    val calendar = Topic("calendar", PcCalendar.serializer())
    val spotify = Topic("spotify", Spotify.serializer())
    val lyrics = Topic("lyrics", Lyrics.serializer())
    val power = Topic("power", PowerPlan.serializer())
    val front = Topic("front", Front.serializer())

    val cores = Topic("cores", Cores.serializer())
    val graphics = Topic("graphics", Graphics.serializer())
    val memory = Topic("memory", Memory.serializer())
    val adapters = Topic("adapters", Adapters.serializer())
    val health = Topic("health", Health.serializer())
    val machine = Topic("machine", Machine.serializer())

    val openWindows = Topic("windows", OpenWindows.serializer())
    val monitors = Topic("monitors", Monitors.serializer())
    val network = Topic("network", Network.serializer())
    val privacy = Topic("privacy", Privacy.serializer())
    val clipboard = Topic("clipboard", Clipboard.serializer())
    val games = Topic("games", Games.serializer())
    val downloads = Topic("downloads", Downloads.serializer())

    val studio = StudioTopics()
    val library = LibraryTopics()
    val people = PeopleTopics()
    val routines = RoutinesTopics()
    val bridge = BridgeTopics()
    val sensors = SensorsTopics()
    val pad = PadTopics()
    val calls = CallTopics()
    val senses = SensesTopics()
    val voice = VoiceTopics()
    val families = listOf(studio, library, people, routines, bridge, sensors, pad, calls, senses, voice)

    val byKind: Map<Kind, List<Topic<*>>> by lazy {
        val own = mapOf(
            Kind.CALENDAR to listOf(calendar),
            Kind.AGENDA to listOf(calendar),
            Kind.WEATHER to listOf(weather),
            Kind.MEDIA to listOf(media, art, sound, spotify),
            Kind.LYRICS to listOf(lyrics, media),
            Kind.COUCH to listOf(film, sound, sonar),
            Kind.STAT to listOf(stats),
            Kind.GRAPH to listOf(stats),
            Kind.PROCESSES to listOf(processes),
            Kind.DRIVES to listOf(drives, stats),
            Kind.MIXER to listOf(sound, peaks),
            Kind.SONAR to listOf(sonar),
            Kind.ROUTING to listOf(sonar),
            Kind.WINDOWS to listOf(openWindows),
            Kind.MONITORS to listOf(monitors),
            Kind.NETWORK to listOf(network),
            Kind.PRIVACY to listOf(privacy),
            Kind.CLIPBOARD to listOf(clipboard),
            Kind.GAMES to listOf(games),
            Kind.DOWNLOADS to listOf(downloads),
            Kind.DISCORD to listOf(discord, discordLists),
            Kind.CHAT to listOf(discord, discordChat),
            Kind.BATTERIES to listOf(batteries),
            Kind.POWER to listOf(power, machine),
            Kind.APP_KEYS to listOf(front),
        )
        Kind.entries.associateWith { kind -> own[kind].orEmpty() + families.flatMap { it.shownBy[kind].orEmpty() } }
    }

    val live = listOf(peaks, studio.spectrum)

    val paces: Map<String, Int> by lazy { families.flatMap { it.pace.entries }.associate { it.key.key to it.value } }

    private val all = (listOf(cores, graphics, memory, adapters, health, machine, pc, off, mods, asking, personal, stats, drives, plugged, processes, media, art, film, sound, peaks, sonar, batteries, weather, calendar, capture, discord, discordLists, discordChat, spotify, lyrics, power, front, openWindows, monitors, network, privacy, clipboard, games, downloads) + families.flatMap { it.all }).groupBy { it.key }

    val latest = ConcurrentHashMap<String, JsonElement>()
    private val arrived = MutableSharedFlow<String>(extraBufferCapacity = 64)
    val heard: SharedFlow<String> = arrived

    internal fun accept(key: String, element: JsonElement) {
        latest[key] = element
        arrived.tryEmit(key)
        all[key]?.forEach { it.accept(element) }
        if (key.startsWith("mod.")) viewed(key).accept(element)
    }

    internal fun reset() = (all.values.flatten() + views.values).forEach { it.clear() }

    internal fun clear() = (listOf(cores, graphics, memory, adapters, personal, stats, processes, media, art, film, sound, peaks, sonar, capture, discord, discordLists, discordChat, spotify, lyrics, power, front, openWindows, monitors, network, privacy, clipboard, games, downloads, mods, asking) + views.values + families.flatMap { it.all - it.kept }).forEach { it.clear() }
}
