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
import kotlinx.serialization.builtins.MapSerializer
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
    val stagehand = Topic("stagehand", Stagehand.serializer())
    val stats = Topic("stats", Stats.serializer())
    val drives = Topic("drives", ListSerializer(Drive.serializer()))
    val processes = Topic("processes", ListSerializer(PcProcess.serializer()))
    val media = Topic("media", Media.serializer())
    val art = Topic("art", Art.serializer())
    val sound = Topic("audio", Sound.serializer())
    val peaks = Topic("peaks", Peaks.serializer())
    val sonar = Topic("sonar", Sonar.serializer())
    val batteries = Topic("batteries", ListSerializer(Battery.serializer()))
    val agents = Topic("agents", Agents.serializer())
    val lattice = Topic("lattice", Lattice.serializer())
    val approvals = Topic("approvals", Approvals.serializer())
    val plans = Topic("quotas", ListSerializer(Plan.serializer()))
    val capture = Topic("capture", Capture.serializer())
    val discord = Topic("discord", Discord.serializer())
    val discordLists = Topic("discordlist", DiscordLists.serializer())
    val weather = Topic("weather", Weather.serializer())
    val calendar = Topic("calendar", StrataCalendar.serializer())
    val spotify = Topic("spotify", Spotify.serializer())
    val lyrics = Topic("lyrics", Lyrics.serializer())
    val power = Topic("power", PowerPlan.serializer())
    val front = Topic("front", Front.serializer())

    val cores = Topic("cores", Cores.serializer())
    val graphics = Topic("graphics", Graphics.serializer())
    val memory = Topic("memory", Memory.serializer())
    val adapters = Topic("adapters", Adapters.serializer())
    val health = Topic("health", Health.serializer())
    val startup = Topic("startup", ListSerializer(StartupApp.serializer()))
    val machine = Topic("machine", Machine.serializer())

    val openWindows = Topic("windows", OpenWindows.serializer())
    val docker = Topic("docker", Docker.serializer())
    val github = Topic("github", GitHub.serializer())
    val monitors = Topic("monitors", Monitors.serializer())
    val network = Topic("network", Network.serializer())
    val privacy = Topic("privacy", Privacy.serializer())
    val clipboard = Topic("clipboard", Clipboard.serializer())
    val games = Topic("games", Games.serializer())
    val dockerStats = Topic("dockerstats", MapSerializer(String.serializer(), ContainerUse.serializer()))

    val house = HouseTopics()
    val studio = StudioTopics()
    val library = LibraryTopics()
    val web = WebTopics()
    val people = PeopleTopics()
    val assistants = AssistantsTopics()
    val routines = RoutinesTopics()
    val bridge = BridgeTopics()
    val sensors = SensorsTopics()
    val pad = PadTopics()
    val families = listOf(house, studio, library, web, people, assistants, routines, bridge, sensors, pad)

    private val all = (listOf(cores, graphics, memory, adapters, health, startup, machine, pc, off, stagehand, stats, drives, processes, media, art, sound, peaks, sonar, batteries, agents, lattice, approvals, plans, weather, calendar, capture, discord, discordLists, spotify, lyrics, power, front, openWindows, docker, dockerStats, github, monitors, network, privacy, clipboard, games) + families.flatMap { it.all }).groupBy { it.key }

    val latest = ConcurrentHashMap<String, JsonElement>()
    private val arrived = MutableSharedFlow<String>(extraBufferCapacity = 64)
    val heard: SharedFlow<String> = arrived

    internal fun accept(key: String, element: JsonElement) {
        latest[key] = element
        arrived.tryEmit(key)
        all[key]?.forEach { it.accept(element) }
    }

    internal fun reset() = all.values.flatten().forEach { it.clear() }

    internal fun clear() = (listOf(cores, graphics, memory, adapters, stagehand, stats, processes, media, art, sound, peaks, sonar, agents, lattice, approvals, capture, discord, discordLists, spotify, lyrics, power, front, openWindows, docker, dockerStats, github, monitors, network, privacy, clipboard, games) + families.flatMap { it.all - it.kept }).forEach { it.clear() }
}
