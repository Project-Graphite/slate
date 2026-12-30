package com.projectgraphite.slate.board

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.json.JsonNames
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.JsonTransformingSerializer
import kotlinx.serialization.json.booleanOrNull
import java.util.UUID
import kotlin.math.abs

const val COLUMNS = 12
const val ROWS = 8
const val APP_ICON = "app"
const val MARK_PICTURE = "pic:"
const val MARK_TEXT = "text:"
const val OWN_FONT_FILE = "font"

fun newId(): String = UUID.randomUUID().toString().take(8)

enum class Group(val title: String) {
    TIME("Time and weather"),
    PC("The PC"),
    CONTROL("Control the PC"),
    SOUND("Sound and media"),
    WORK("People"),
    WEB("From the web"),
    PERSONAL("Personal"),
    LAYOUT("Page and device"),
    MODS("From your mods"),
}

enum class Kind(
    val group: Group,
    val icon: String,
    val title: String,
    val about: String,
    val width: Int,
    val height: Int,
    val minWidth: Int,
    val minHeight: Int,
    val options: List<Option> = emptyList(),
) {
    CLOCK(Group.TIME, "clock", "Clock", "Time and date", 4, 3, 2, 1, listOf(SECONDS, CLOCK_BLINK, DATE, CLOCK_HOURS, CLOCK_DATE_STYLE, CLOCK_ALIGN, CLOCK_WEEK, CLOCK_WEATHER, CLOCK_STATUS)),
    CALENDAR(Group.TIME, "calendar", "Month", "This month, with dots on scheduled days", 4, 4, 3, 3, listOf(weekNumbers, MONTH_LIST)),
    AGENDA(Group.TIME, "calendar", "Agenda", "Show your agenda or count down to the next event", 4, 6, 2, 1, listOf(agendaShows, agendaDays, agendaTasks, NEXT_ALL_DAY)),
    FOCUS(Group.TIME, "focus", "Focus", "Start a focus session for as long as you choose", 4, 4, 2, 2),
    TIMER(Group.TIME, "clock", "Timer", "Countdown with a sound or an action at the end", 3, 4, 2, 2, listOf(MINUTES, TIMER_SHOWS, TIMER_PRESETS)),
    NOTE(Group.PERSONAL, "note", "Note", "Text and checklists kept on the PC", 4, 4, 2, 2, listOf(NOTE_SIZE, NOTE_ALIGN)),
    WEATHER(Group.TIME, "partCloud", "Weather", "Hourly and five-day forecasts with current conditions", 4, 4, 2, 2, listOf(WEATHER_VIEW, WEATHER_DETAILS)),
    MEDIA(Group.SOUND, "music", "Now playing", "Cover art, playback progress and controls", 5, 4, 3, 2, listOf(playerVolume, playerQueue, playerLike, playerSaved, playerName, playerBars, coverSize)),
    LYRICS(Group.SOUND, "lyrics", "Lyrics", "Song lyrics from lrclib.net, fetched only while visible", 4, 6, 3, 2, listOf(lyricSize)),
    STAT(Group.PC, "dashboard", "Reading", "A single PC statistic", 2, 2, 2, 1, listOf(READING, STAT_LOOK, BAR, STAT_LIMIT, graphSpan) + STAT_MORE),
    GRAPH(Group.PC, "dashboard", "Graph", "Recent history of a PC statistic", 4, 3, 2, 2, listOf(READING, FILL, graphSpan)),
    PROCESSES(Group.PC, "dashboard", "Processes", "View resource usage and end processes", 5, 6, 3, 3),
    DRIVES(Group.PC, "folder", "Disks", "Space and activity of each disk", 4, 3, 2, 2),
    MIXER(Group.SOUND, "mixer", "Windows mixer", "Volume controls for apps playing audio", 8, 6, 3, 3, listOf(ONE_APP, APP_ORDER, METERS, MICROPHONE, SYSTEM_SOUNDS, COMPACT)),
    SONAR(Group.SOUND, "headphones", "Sonar mixer", "SteelSeries Sonar's six channels", 7, 6, 4, 3, SONAR_CHANNELS.values + listOf(CHANNEL_APPS, PRESET_NAMES, CHAT_MIX, METERS, COMPACT)),
    ROUTING(Group.SOUND, "speaker", "Sonar routing", "Output, microphone and voice preset", 5, 6, 3, 3),
    KEYS(Group.CONTROL, "keyboard", "Keys", "Apps, hotkeys, links and actions", 6, 4, 1, 1, listOf(KEY_NAMES, KEY_COLUMNS)),
    BATTERIES(Group.PC, "battery", "Batteries", "Wireless device battery levels, lowest first", 3, 4, 2, 2, listOf(batteryOrder)),
    DISCORD(Group.WORK, "message", "Discord", "Call controls and voice channels", 4, 5, 2, 2, listOf(DISCORD_IDLE, DISCORD_WORDS, DISCORD_FACES, DISCORD_TALK)),
    CHAT(Group.WORK, "message", "Discord chat", "Messages in the channel of your call", 4, 5, 2, 2, listOf(DISCORD_FACES)),
    TRACKPAD(Group.CONTROL, "cursor", "Trackpad", "Move, click and scroll on the PC", 6, 5, 3, 3, listOf(PAD_SPEED, PAD_SCROLL, PAD_TAPS)),
    COUCH(Group.CONTROL, "couch", "Couch remote", "Control playback, volume and the PC pointer", 5, 6, 3, 2),
    TYPING(Group.CONTROL, "keyboard", "Typing", "Type on the PC, with numbers and media keys", 4, 3, 2, 2),
    EXTRA_SCREEN(Group.CONTROL, "monitor", "Extra screen", "Use this device as a touchscreen display for your PC", 12, 8, 4, 3),
    WINDOW_PART(Group.CONTROL, "windowPart", "Part of a window", "Show part of a PC window live, such as a build or chat", 6, 4, 2, 1),
    POWER(Group.CONTROL, "power", "Power", "PC power controls, uptime and pending restarts", 4, 3, 2, 2, listOf(POWER_SHOWS)),
    WINDOWS(Group.CONTROL, "windows", "Open windows", "Open PC windows and their positions", 5, 6, 3, 2, listOf(WINDOW_TAP, MINIMISED_WINDOWS, WINDOW_SCREEN)),
    MONITORS(Group.PC, "monitor", "Monitors", "Brightness and contrast of each screen", 4, 4, 2, 2, listOf(MONITOR_CONTRAST)),
    NETWORK(Group.PC, "wifi", "Network", "Check connectivity, ping a host or wake a device", 4, 4, 2, 2, listOf(NETWORK_GRAPHS, NETWORK_WAKE)),
    PRIVACY(Group.PC, "mic", "Microphone and camera", "See which apps use the mic or camera", 3, 3, 2, 1, listOf(PRIVACY_NAMES)),
    CLIPBOARD(Group.CONTROL, "clipboard", "Clipboard", "PC clipboard and saved snippets", 4, 4, 2, 2, listOf(COPIED, SNIPPETS)),
    GAMES(Group.PC, "game", "Games", "Your installed games, ready to launch", 6, 5, 3, 2, listOf(GAME_ORDER, GAME_SOURCE, GAME_TITLES)),
    DOWNLOADS(Group.PC, "download", "Downloads", "Download and installation progress and time estimates", 5, 4, 2, 1),

    OBS(Group.SOUND, "record", "OBS Studio", "Scenes, sources, sound, recording and stream", 6, 5, 2, 2, listOf(OBS_SHOWS)),
    OUTPUTS(Group.SOUND, "speaker", "Sound devices", "Every output and microphone, with level and balance", 5, 5, 3, 2, listOf(OUTPUTS_WHICH)),
    VOICE(Group.SOUND, "mic", "Microphone", "Gain, mute, level and hold to talk", 3, 3, 2, 1, listOf(VOICE_DEVICE, VOICE_LOOK)),
    SOUNDBOARD(Group.SOUND, "music", "Soundboard", "Your own sounds, played on the PC", 5, 4, 2, 2, listOf(SOUND_PRESS, KEY_NAMES)),

    PHOTOS(Group.PERSONAL, "image", "Photo frame", "Pictures from a folder on the PC or Immich", 5, 4, 2, 2, listOf(PHOTO_INTERVAL, PHOTO_FIT, PHOTO_ORDER)),

    WEB_PAGE(Group.WEB, "link", "Web page", "A page by its address", 6, 5, 2, 2, PAGE_OPTIONS),

    FRIENDS(Group.PC, "game", "Steam friends", "See who’s online and what they’re playing", 4, 5, 2, 2, listOf(FRIENDS_OFFLINE, FRIENDS_PICTURES)),

    RULES(Group.CONTROL, "refresh", "Rules", "See active rules and pause them", 4, 4, 2, 2),
    SENSES(Group.CONTROL, "eye", "Senses", "See sensor activity and the actions it triggers", 4, 4, 2, 2),
    VOICE_COMMANDS(Group.CONTROL, "mic", "Voice commands", "Hold and say what the PC should do", 3, 3, 2, 1),

    DICTATION(Group.CONTROL, "dictate", "Voice typing", "Dictate into the active window on the PC", 3, 3, 2, 1),
    APP_KEYS(Group.CONTROL, "keyboard", "App keys", "Shortcuts for the active PC app", 5, 4, 2, 1, listOf(KEY_NAMES, APP_DIAL)),

    PRAYER(Group.TIME, "clock", "Prayer times", "Today’s prayer times, calculated on the PC", 3, 5, 2, 2, listOf(PRAYER_SUNRISE)),
    PET(Group.PERSONAL, "sparkle", "Pet", "A small companion that reacts to your PC", 3, 3, 2, 2, listOf(PET_CAPTION, PET_COLOUR, PET_SOUNDS, PET_LOAD, PET_CPU, PET_MUSIC, PET_SLEEP)),
    TITLE(Group.LAYOUT, "note", "Title", "A heading for part of a page", 4, 1, 1, 1, listOf(TITLE_WORDS, TITLE_ALIGN, TITLE_SIZE)),
    STACK(Group.LAYOUT, "copy", "Stack", "Auto-rotating widgets", 4, 4, 2, 2, listOf(STACK_TURN, STACK_ORDER, STACK_DOTS)),
    IN_USE(Group.LAYOUT, "bolt", "In use", "Widgets based on current PC activity", 8, 6, 3, 2),
    PAGES(Group.LAYOUT, "dashboard", "Page buttons", "Buttons to open pages", 6, 1, 1, 1, listOf(PAGE_LABELS, PAGE_ONLY)),
    MOD(Group.MODS, "sparkle", "From a mod", "A widget from one of your mods", 4, 4, 2, 1, listOf(MOD_WIDGET, MOD_FILTERS)),
}

@Serializable
enum class Reading(val title: String) {
    CPU("CPU"),
    CPU_TEMP("CPU temperature"),
    CPU_POWER("CPU power"),
    FAN("Fan speed"),
    GPU("GPU"),
    GPU_TEMP("GPU temperature"),
    GPU_POWER("GPU power"),
    VRAM("VRAM"),
    RAM("Memory"),
    DISK("Disk"),
    @SerialName("DOWN") NETWORK("Network"),
    UP("Upload"),
    UPTIME("Uptime"),
}

@Serializable
sealed interface KeyAction {
    @Serializable @SerialName("app") data class App(val id: String) : KeyAction
    @Serializable @SerialName("link") data class Link(val url: String) : KeyAction
    @Serializable @SerialName("keys") data class Hotkey(val keys: String) : KeyAction
    @Serializable @SerialName("system") data class System(val what: String) : KeyAction
    @Serializable @SerialName("media") data class Media(val what: String) : KeyAction
    @Serializable @SerialName("sonar-mute") data class SonarMute(val channel: String) : KeyAction
    @Serializable @SerialName("sonar-swap") data class SonarSwap(val side: String) : KeyAction
    @Serializable @SerialName("mute") data class WindowsMute(val side: String) : KeyAction
    @Serializable @SerialName("command") data class Command(val name: String) : KeyAction
    @Serializable @SerialName("page") data class Page(val page: String) : KeyAction
    @Serializable @SerialName("do") data class Do(val act: String, val with: JsonObject = JsonObject(emptyMap())) : KeyAction
    @Serializable @SerialName("text") data class Text(val text: String) : KeyAction
    @Serializable @SerialName("steps") data class Steps(val steps: List<Step>) : KeyAction
    @Serializable @SerialName("toggle") data class Toggle(val on: KeyAction, val off: KeyAction, val back: Int = 0) : KeyAction
    @Serializable @SerialName("hold") data class Hold(val keys: String) : KeyAction
    @Serializable @SerialName("folder") data class Folder(val keys: List<DeckKey>) : KeyAction
    @Serializable @SerialName("tool") data class Tool(val what: String) : KeyAction
}

@Serializable
data class Step(val action: KeyAction, val wait: Int = 0)

@Serializable
data class DeckKey(val id: String = newId(), val label: String, val icon: String = "sparkle", val action: KeyAction, val set: String = "", val dial: String = "", val held: KeyAction? = null)

@Serializable
data class Tile(
    val id: String = newId(),
    val kind: Kind,
    val x: Int,
    val y: Int,
    val w: Int = kind.width,
    val h: Int = kind.height,
    val reading: Reading = Reading.CPU,
    val keys: List<DeckKey> = emptyList(),
    val text: String = "",
    val minutes: Int = 25,
    val name: String = "",
    val options: Map<String, String> = emptyMap(),
    val stack: List<Tile> = emptyList(),
) {
    fun overlaps(other: Tile) = id != other.id && x < other.x + other.w && other.x < x + w && y < other.y + other.h && other.y < y + h

    val withStacked get() = listOf(this) + stack

    fun renewed() = copy(id = newId(), stack = stack.map { it.copy(id = newId()) })
}

@Serializable
data class Spot(val id: String, val x: Int, val y: Int, val w: Int, val h: Int)

@Serializable
data class Page(
    val id: String = newId(),
    val name: String,
    val tiles: List<Tile> = emptyList(),
    val icon: String = "",
    val columns: Int = COLUMNS,
    val rows: Int = ROWS,
    val look: Map<String, String> = emptyMap(),
    val fitted: Map<Int, List<Spot>> = emptyMap(),
) {
    private fun largeEnough(tile: Tile) = tile.w >= tile.kind.minWidth.coerceAtMost(columns) && tile.h >= tile.kind.minHeight.coerceAtMost(rows)

    fun accepts(tile: Tile) = tile.x >= 0 && tile.y >= 0 && largeEnough(tile) && tile.x + tile.w <= columns && tile.y + tile.h <= rows && tiles.none(tile::overlaps)

    fun sized(columns: Int, rows: Int) = copy(columns = columns, rows = rows).takeIf { next -> tiles.all(next::accepts) }

    fun with(tile: Tile) = copy(tiles = tiles.filter { it.id != tile.id } + tile)

    private fun put(changed: List<Tile>) = changed.fold(this, Page::with).takeIf { next -> changed.all(next::accepts) }

    fun move(tile: Tile, x: Int, y: Int): Page? {
        val moved = tile.copy(x = x, y = y)
        return put(tiles.filter(moved::overlaps).map { it.copy(x = it.x + tile.x - x, y = it.y + tile.y - y) } + moved)
    }

    fun makeRoom(tile: Tile): Page? {
        val before = tiles.first { it.id == tile.id }
        return if (before.w == tile.w && before.h == tile.h) move(before, tile.x, tile.y) ?: aside(tile) ?: trade(before, tile)
        else put(listOf(tile)) ?: squeeze(before, tile) ?: aside(tile)
    }

    private fun aside(tile: Tile): Page? {
        val (covered, kept) = tiles.partition(tile::overlaps)
        return covered.sortedWith(compareBy({ -it.w * it.h }, { it.y }, { it.x })).fold(copy(tiles = kept).put(listOf(tile))) { page, other ->
            page?.run {
                (0..rows - other.h).flatMap { y -> (0..columns - other.w).map { x -> other.copy(x = x, y = y) } }
                    .filter(::accepts)
                    .minByOrNull { abs(it.x - other.x) + abs(it.y - other.y) }
                    ?.let(::with)
            }
        }
    }

    private fun trade(before: Tile, tile: Tile): Page? {
        val other = tiles.find { it.id != tile.id && 2 * tile.x + tile.w in 2 * it.x..<2 * (it.x + it.w) && 2 * tile.y + tile.h in 2 * it.y..<2 * (it.y + it.h) } ?: return null
        return put(listOf(tile.copy(x = other.x, y = other.y, w = other.w, h = other.h), other.copy(x = before.x, y = before.y, w = before.w, h = before.h)))
    }

    private fun squeeze(before: Tile, tile: Tile): Page? {
        val right = tile.x + tile.w
        val bottom = tile.y + tile.h
        val squeezed = tiles.filter(tile::overlaps).map { other ->
            listOfNotNull(
                other.copy(x = right, w = other.x + other.w - right).takeIf { other.x >= before.x + before.w },
                other.copy(y = bottom, h = other.y + other.h - bottom).takeIf { other.y >= before.y + before.h },
            ).filter(::largeEnough).maxByOrNull { it.w * it.h } ?: return null
        }
        return put(squeezed + tile)
    }

    fun roomFor(kind: Kind, width: Int = kind.width, height: Int = kind.height): Tile? {
        val least = kind.minWidth.coerceAtMost(columns) to kind.minHeight.coerceAtMost(rows)
        val sizes = generateSequence(width.coerceIn(least.first, columns) to height.coerceIn(least.second, rows)) { (w, h) ->
            if (w to h == least) null else maxOf(w - 1, least.first) to maxOf(h - 1, least.second)
        }
        return sizes.firstNotNullOfOrNull { (w, h) ->
            (0..rows - h).firstNotNullOfOrNull { y -> (0..columns - w).firstNotNullOfOrNull { x -> Tile(kind = kind, x = x, y = y, w = w, h = h).takeIf(::accepts) } }
        }
    }
}

enum class Accent(val title: String) { INK("White"), BLUE("Blue"), GREEN("Green"), AMBER("Amber"), ROSE("Rose"), VIOLET("Violet"), OWN("Your own") }

enum class Theme(val title: String) { DARK("Dark"), LIGHT("Light"), CONTRAST("High contrast"), EINK("E-ink"), GLASS("Glass"), TERMINAL("Terminal"), SOFT("Soft"), DEEP("Deep") }

enum class Edges(val title: String) { NONE("None"), BORDER("Border"), SHADOW("Shadow") }

enum class Face(val title: String) { PLAIN("Standard"), CONDENSED("Narrow"), LIGHT("Thin"), SERIF("Serif"), MONO("Fixed width"), CASUAL("Casual"), OWN("Your own file") }

enum class Results(val title: String) { TABLET("On the device"), PC("On the PC"), BOTH("On both"), PROBLEMS("Only problems") }

enum class CardPlace(val title: String, val across: Int, val above: Boolean) {
    TOP_LEFT("Top left", -1, true),
    TOP("Top middle", 0, true),
    TOP_RIGHT("Top right", 1, true),
    BOTTOM_LEFT("Bottom left", -1, false),
    BOTTOM("Bottom middle", 0, false),
    BOTTOM_RIGHT("Bottom right", 1, false),
}

enum class LongText(val title: String) { SCROLL("Scrolls"), ONCE("Scrolls once"), CUT("Truncate") }

enum class Dock(val title: String) { BUBBLES("Bubbles"), NAMES("Names"), ICONS("Icons") }

enum class Connection(val title: String) { NAMED("Icon and name"), ICON("Icon"), HIDDEN("Hide") }

enum class Side(val title: String) { BOTTOM("Bottom"), TOP("Top"), LEFT("Left"), RIGHT("Right"), FLOATING("Floating"), HIDDEN("Hidden") }

enum class Motion(val title: String) { SLIDE("Slide"), FADE("Fade"), ZOOM("Zoom"), NONE("None") }

enum class Hold(val title: String) { AUTO("Follow the device"), LANDSCAPE("Landscape"), PORTRAIT("Portrait") }

enum class Pace(val title: String) { AUTO("Slower on battery"), FAST("Always fast"), SAVER("Always slow") }

enum class Awake(val title: String) { ALWAYS("Always"), CHARGING("While charging"), NEVER("Follow Android") }

enum class ScreenOff(val title: String) { NEVER("Never, dim only"), SLEEPS("Shuts down or sleeps"), LOCKS("Shuts down, sleeps or is locked") }

enum class Tone(val title: String) { OFF("Off"), RISING("Rising"), FALLING("Falling"), BEEPS("Beeps"), DINGDONG("Ding dong"), BELL("Bell") }

enum class Buzz(val title: String) { OFF("Off"), SHORT("Short"), DOUBLE("Twice"), LONG("Long") }

@Serializable
data class Preferences @OptIn(ExperimentalSerializationApi::class) constructor(
    val black: Boolean = true,
    val theme: Theme = Theme.DARK,
    val pace: Pace = Pace.AUTO,
    val awake: Awake = Awake.CHARGING,
    val dimAfter: Int = 5,
    val dimTo: Int = 8,
    val offAfter: Int = 0,
    val aod: Boolean = true,
    val screenOff: ScreenOff = ScreenOff.NEVER,
    val lowBattery: Int = 20,
    val colour: Boolean = false,
    val accent: Accent = Accent.INK,
    val ownAccent: String = "#2dd4bf",
    val textSize: Int = 100,
    val gap: Int = 10,
    val corners: Int = 16,
    val edges: Edges = Edges.NONE,
    val opacity: Int = 100,
    val inner: Int = 16,
    val margin: Int = 14,
    val font: Face = Face.PLAIN,
    val wallpaper: String = "",
    val wallpaperPhotos: Boolean = false,
    val wallpaperDim: Int = 45,
    val wallpaperBlur: Int = 0,
    val artTint: Boolean = false,
    val longText: LongText = LongText.SCROLL,
    val dock: Dock = Dock.BUBBLES,
    val side: Side = Side.BOTTOM,
    val dockAway: Int = 0,
    val moments: Boolean = true,
    val quietMoments: List<String> = emptyList(),
    val gamePage: Boolean = true,
    val gamesWithoutPage: List<String> = emptyList(),
    val connection: Connection = Connection.NAMED,
    val swipes: Boolean = true,
    val loop: Boolean = false,
    val homeAfter: Int = 0,
    val homePage: String = "",
    val dropPage: String = "",
    val topApps: List<String> = emptyList(),
    val hiddenApps: List<String> = emptyList(),
    val motion: Motion = Motion.SLIDE,
    val fullScreen: Boolean = true,
    val orientation: Hold = Hold.AUTO,
    val vibrate: Boolean = true,
    val confirmRisky: Boolean = true,
    val locked: Boolean = false,
    val startOnBoot: Boolean = false,
    val nightAt: Boolean = false,
    val nightFrom: String = "23:00",
    val nightTo: String = "07:00",
    val nightDark: Boolean = false,
    val nightAway: Int = 0,
    val nightBrightness: Int = 1,
    val autoBrightness: Boolean = false,
    val brightness: Int = 0,
    val warm: Boolean = false,
    val shift: Int = 2,
    val results: Results = Results.BOTH,
    val noticePlace: CardPlace = CardPlace.TOP,
    val resultSound: Boolean = false,
    @JsonNames("toneApproval") val toneAsking: Tone = Tone.OFF,
    val toneMessage: Tone = Tone.OFF,
    val toneTimer: Tone = Tone.RISING,
    val volume: Int = 70,
    val buzz: Buzz = Buzz.OFF,
    val aodMusic: Boolean = true,
    val aodWeather: Boolean = true,
    val aodEvents: Boolean = true,
    val aodBatteries: Boolean = true,
    @JsonNames("aodPhotos") @Serializable(with = FormerPhotos::class) val aodPicture: AodPicture = AodPicture.NONE,
    val aodOwn: String = "",
    val aodClock: Boolean = true,
    val restBars: Boolean = false,
    val kiosk: Boolean = false,
    val quietApps: List<String> = emptyList(),
    val offered: List<String> = emptyList(),
    val extraAlways: Boolean = false,
    val extraFollows: Boolean = false,
    val couchOpens: Boolean = false,
    val couchLeft: Boolean = false,
    val couchSpeed: Int = 100,
    val units: Units = Units(),
) {
    val turnsOff get() = screenOff != ScreenOff.NEVER || offAfter != 0

    val dimMillis get() = if (dimAfter < 0) dimAfter * -1_000L else dimAfter * 60_000L
}

@Serializable
enum class AodPicture(val title: String) { NONE("Nothing"), OWN("Picture"), FOLDER("PC folder"), COVER("Album wall") }

object FormerPhotos : JsonTransformingSerializer<AodPicture>(AodPicture.serializer()) {
    override fun transformDeserialize(element: JsonElement) = when ((element as? JsonPrimitive)?.booleanOrNull) {
        true -> JsonPrimitive(AodPicture.FOLDER.name)
        false -> JsonPrimitive(AodPicture.NONE.name)
        null -> element
    }
}

object KnownPages : JsonTransformingSerializer<List<Page>>(ListSerializer(Page.serializer())) {
    private val removedTools = setOf("apps", "focus", "listen", "microphone", "microphone.mute", "water.add")
    private val removedActs = setOf(
        "agents.clear", "agents.decide", "agents.new", "agents.show", "agents.snooze", "bridge.notices", "console.restart", "console.toggle", "console.volume",
        "docker.launch", "hermes.show", "inbox.clear", "job.open", "job.restart", "job.toggle", "lattice.start", "midi.send", "models.show",
        "mqtt.send", "osc.send", "printer.light", "printer.pause", "printer.resume", "printer.stop", "project.open", "websites.check",
        "winservice.toggle", "workflow.run",
    )
    private val removedFamilies = setOf("ha", "news", "notices", "radio", "screentime", "startup")
    private val removedParts = listOf("pad.habit.", "pad.meeting.", "pad.water.")
    private val removedSheets = setOf("jobs", "present", "time")
    private val removedSlides = setOf("right", "left", "f5", "b", "esc")

    private val movedToMods = mapOf("AGENTS" to "coding-agents/sessions", "LIMITS" to "coding-agents/limits", "TOKENS" to "lattice/tokens")

    private class Joined(val kind: Kind, val option: Option, val choice: String, val w: Int, val h: Int)

    private val joined = mapOf("NEXT_UP" to Joined(Kind.AGENDA, agendaShows, "next", 4, 2), "MACHINE" to Joined(Kind.POWER, POWER_SHOWS, "state", 3, 3))

    private fun JsonElement?.word() = (this as? JsonPrimitive)?.content

    private fun moved(tile: JsonObject): JsonObject {
        val options = tile["options"] as? JsonObject
        joined[tile["kind"].word()]?.let { now ->
            return JsonObject(mapOf("w" to JsonPrimitive(now.w), "h" to JsonPrimitive(now.h)) + tile + ("kind" to JsonPrimitive(now.kind.name)) + ("options" to JsonObject(options.orEmpty() + (now.option.key to JsonPrimitive(now.choice)))))
        }
        val carried = options.orEmpty().filterKeys { key -> COMMON.any { it.key == key } }
        if (tile["kind"].word() == Kind.TIMER.name && options?.get(TIMER_SHOWS.key).word() == "pomodoro") return JsonObject(tile + ("kind" to JsonPrimitive(Kind.FOCUS.name)) + ("options" to JsonObject(carried)))
        val widget = movedToMods[tile["kind"].word()]?.takeIf { "x" in tile } ?: return tile
        val filters = options?.get("agent").word()?.takeIf { it != "all" }?.let { MOD_FILTERS.key to JsonPrimitive("agent=$it") }
        val sized = if (tile["kind"].word() == "AGENTS") mapOf("w" to JsonPrimitive(8), "h" to JsonPrimitive(8)) else emptyMap()
        return JsonObject(sized + tile + ("kind" to JsonPrimitive(Kind.MOD.name)) + ("options" to JsonObject(carried + (MOD_WIDGET.key to JsonPrimitive(widget)) + listOfNotNull(filters))))
    }

    private val renamedActs = mapOf("discord.leave" to "call.leave")

    private fun renamed(value: JsonObject): JsonObject =
        renamedActs[value["act"].word()]?.let { JsonObject(value + ("act" to JsonPrimitive(it))) } ?: value

    private fun removed(value: JsonObject) = when (value["type"].word()) {
        "tool" -> value["what"].word() in removedTools
        "do" -> {
            val act = value["act"].word().orEmpty()
            val with = value["with"] as? JsonObject
            act in removedActs || act.substringBefore('.') in removedFamilies || removedParts.any(act::startsWith) || when (act) {
                "people.show" -> with?.get("what").word() != Kind.FRIENDS.name
                "routine.sheet" -> with?.get("sheet").word() in removedSheets
                "device.dark" -> with?.get("from").word() == "onair"
                "keys" -> with?.keys == setOf("keys") && with["keys"].word() in removedSlides
                else -> false
            }
        }
        else -> false
    }

    private fun folderPage(tile: JsonObject) = tile["kind"].word() == Kind.WEB_PAGE.name && (tile["options"] as? JsonObject)?.let {
        !it["widget"].word().isNullOrBlank() && it["url"].word().isNullOrBlank()
    } == true

    private fun emptied(before: JsonElement?, after: JsonElement?) = (before as? JsonArray)?.isNotEmpty() == true && (after as? JsonArray)?.isEmpty() == true

    private fun kept(value: JsonElement): JsonElement? = when (value) {
        is JsonArray -> JsonArray(value.mapNotNull(::kept))
        is JsonObject -> {
            val read = renamed(moved(value))
            val inside = read.mapNotNull { (name, held) -> kept(held)?.let { name to it } }.toMap()
            val unknown = "x" in read && read["kind"].let { it is JsonPrimitive && it.content !in Kind.entries.map(Kind::name) }
            if (removed(read) || unknown || folderPage(read) || listOf("stack", "steps").any { emptied(read[it], inside[it]) } || (read.keys - inside.keys - "held").isNotEmpty()) null else JsonObject(inside)
        }
        else -> value
    }

    override fun transformDeserialize(element: JsonElement): JsonElement {
        if (element !is JsonArray) return element
        val pages = element.mapNotNull { page -> kept(page)?.let { page to it } }
        val filled = pages.filterNot { (before, after) -> emptied((before as? JsonObject)?.get("tiles"), (after as? JsonObject)?.get("tiles")) }
        return JsonArray(filled.ifEmpty { pages.take(1) }.map { it.second })
    }
}

@Serializable
data class Layout(val name: String, @Serializable(with = KnownPages::class) val pages: List<Page>)

@Serializable
data class Board(
    @Serializable(with = KnownPages::class) val pages: List<Page>,
    val preferences: Preferences = Preferences(),
    val tools: JsonObject? = null,
    val saved: List<Layout> = emptyList(),
    val fresh: Boolean = false,
) {
    fun update(page: Page) = copy(pages = pages.map { if (it.id == page.id) page else it })

    val tiles get() = pages.flatMap { page -> page.tiles.flatMap { it.withStacked } }

    val dropped get() = pages.firstOrNull { it.id == preferences.dropPage && pages.size > 1 }

    val turning: Board by lazy { dropped?.let { copy(pages = pages - it) } ?: this }

    fun tileOf(id: String) = tiles.firstOrNull { it.id == id }

    fun changeTile(id: String, edit: (Tile) -> Tile) = copy(pages = pages.map { page ->
        if (page.tiles.none { tile -> tile.withStacked.any { it.id == id } }) page
        else page.copy(tiles = page.tiles.map { tile ->
            when {
                tile.id == id -> edit(tile)
                tile.stack.any { it.id == id } -> tile.copy(stack = tile.stack.map { if (it.id == id) edit(it) else it })
                else -> tile
            }
        })
    })

    fun holder(id: String) = tiles.firstOrNull { tile -> tile.stack.any { it.id == id } }

    fun without(id: String) = copy(pages = pages.map { page -> page.copy(tiles = page.tiles.filter { it.id != id }.map { tile -> tile.copy(stack = tile.stack.filter { it.id != id }) }) })

    fun blank(name: String, after: String) = pages.first { it.id == after }.let { Page(name = name, columns = it.columns, rows = it.rows) }

    fun insert(page: Page, after: String) = copy(pages = pages.flatMap { if (it.id == after) listOf(it, page) else listOf(it) })
}
