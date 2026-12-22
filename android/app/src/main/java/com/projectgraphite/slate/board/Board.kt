package com.projectgraphite.slate.board

import com.projectgraphite.slate.tools.Tools
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import java.util.UUID

const val COLUMNS = 12
const val ROWS = 8
const val APP_ICON = "app"

fun newId(): String = UUID.randomUUID().toString().take(8)

enum class Kind(
    val title: String,
    val about: String,
    val width: Int,
    val height: Int,
    val minWidth: Int,
    val minHeight: Int,
    val options: List<Option> = emptyList(),
) {
    CLOCK("Clock", "Time and date", 4, 3, 2, 1, listOf(SECONDS, DATE)),
    WORLD_CLOCK("World clock", "Other cities at a glance", 4, 3, 2, 2),
    CALENDAR("Month", "This month, with a dot on busy days", 4, 4, 3, 3, listOf(weekNumbers)),
    AGENDA("Agenda", "Events and tasks from Google Calendar and Strata", 4, 6, 3, 2, listOf(agendaDays, agendaTasks)),
    TIMER("Timer", "Countdown for focus or breaks", 3, 4, 2, 2, listOf(MINUTES, TIMER_SHOWS)),
    NOTE("Note", "Text kept on this tablet", 4, 4, 2, 2),
    WEATHER("Weather", "Now, the next hours and five days", 4, 4, 2, 2),
    MEDIA("Now playing", "Cover, position and controls", 5, 4, 3, 2, listOf(playerVolume, playerQueue, playerLike, playerName, coverSize)),
    LYRICS("Lyrics", "Words of the song from lrclib.net, looked up only while shown", 4, 6, 3, 2, listOf(lyricSize)),
    STAT("Reading", "One number from the PC", 2, 2, 2, 1, listOf(READING, BAR, graphSpan)),
    GRAPH("Graph", "One reading over the last minutes", 4, 3, 2, 2, listOf(READING, FILL, graphSpan)),
    PROCESSES("Processes", "What uses the PC, with a way to end it", 5, 6, 3, 3),
    DRIVES("Disks", "Space and activity of each disk", 4, 3, 2, 2),
    MIXER("Windows mixer", "A fader for every app", 8, 6, 3, 3, listOf(APP_ORDER, METERS, MICROPHONE, SYSTEM_SOUNDS, COMPACT)),
    SONAR("Sonar mixer", "SteelSeries Sonar's six channels", 7, 6, 4, 3, SONAR_CHANNELS.values + listOf(CHANNEL_APPS, PRESET_NAMES, CHAT_MIX, COMPACT)),
    ROUTING("Sonar routing", "Output, microphone and voice preset", 5, 6, 3, 3),
    KEYS("Keys", "Apps, hotkeys, links and actions", 6, 4, 1, 1, listOf(KEY_NAMES, KEY_COLUMNS)),
    BATTERIES("Batteries", "Every wireless device, lowest first", 3, 4, 2, 2, listOf(batteryOrder)),
    AGENTS("Agents", "Approvals and every Claude Code, Codex and Antigravity session", 8, 8, 4, 3, AGENT_WIDGET_OPTIONS),
    LIMITS("Plan limits", "How much of each plan is used", 4, 4, 2, 2, LIMIT_WIDGET_OPTIONS),
    TOKENS("Tokens", "What each agent and model used in 30 days", 4, 4, 3, 3, TOKEN_WIDGET_OPTIONS),
    DISCORD("Discord", "Your call, mute and channels to join", 4, 5, 2, 2, listOf(DISCORD_IDLE, DISCORD_FACES, DISCORD_TALK)),
    STARTUP("Startup apps", "What starts with Windows, on or off", 4, 4, 2, 2, listOf(startupShown)),
    MACHINE("This PC", "Uptime, last start and a waiting restart", 3, 3, 2, 2),
    TRACKPAD("Trackpad", "Move, click and scroll on the PC", 6, 5, 3, 3, listOf(PAD_SPEED, PAD_SCROLL, PAD_TAPS)),
    TYPING("Typing", "Type on the PC, with numbers and media keys", 4, 3, 2, 2),
    POWER("Power", "Sleep, restart or shut down the PC, now or later", 4, 3, 2, 2),
    WINDOWS("Open windows", "What is open on the PC, and where", 5, 6, 3, 2, listOf(WINDOW_TAP, MINIMISED_WINDOWS, WINDOW_SCREEN)),
    DOCKER("Docker", "Containers by project, with start and stop", 5, 5, 3, 2, listOf(DOCKER_STOPPED, DOCKER_PORTS)),
    GITHUB("GitHub", "Reviews, pull requests, checks and notifications", 5, 6, 3, 2, listOf(GITHUB_LIST, GITHUB_COUNTS)),
    MONITORS("Monitors", "Brightness, contrast and input of each screen", 4, 4, 2, 2, listOf(MONITOR_SLIDERS, MONITOR_CONTRAST)),
    NETWORK("Network", "Connection, ping and wake a device", 4, 4, 2, 2, listOf(NETWORK_GRAPHS, NETWORK_WAKE)),
    PRIVACY("Microphone and camera", "Which app is listening or watching", 3, 3, 2, 1, listOf(PRIVACY_NAMES)),
    CLIPBOARD("Clipboard", "What the PC copied, and saved snippets", 4, 4, 2, 2, listOf(COPIED, SNIPPETS)),
    GAMES("Games", "Your Steam and NVIDIA games, ready to launch", 6, 5, 3, 2, listOf(GAME_ORDER, GAME_SOURCE, GAME_TITLES)),
}

@Serializable
enum class Reading(val title: String) {
    CPU("CPU"),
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
    @Serializable @SerialName("toggle") data class Toggle(val on: KeyAction, val off: KeyAction) : KeyAction
    @Serializable @SerialName("hold") data class Hold(val keys: String) : KeyAction
    @Serializable @SerialName("folder") data class Folder(val keys: List<DeckKey>) : KeyAction
    @Serializable @SerialName("tool") data class Tool(val what: String) : KeyAction
}

@Serializable
data class Step(val action: KeyAction, val wait: Int = 0)

@Serializable
data class DeckKey(val id: String = newId(), val label: String, val icon: String = "sparkle", val action: KeyAction)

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
    val zones: List<String> = emptyList(),
    val minutes: Int = 25,
    val name: String = "",
    val options: Map<String, String> = emptyMap(),
) {
    fun overlaps(other: Tile) = id != other.id && x < other.x + other.w && other.x < x + w && y < other.y + other.h && other.y < y + h
}

@Serializable
data class Page(val id: String = newId(), val name: String, val tiles: List<Tile> = emptyList(), val icon: String = "") {
    fun accepts(tile: Tile) = tile.x >= 0 && tile.y >= 0 && tile.w >= tile.kind.minWidth && tile.h >= tile.kind.minHeight &&
        tile.x + tile.w <= COLUMNS && tile.y + tile.h <= ROWS && tiles.none(tile::overlaps)

    fun with(tile: Tile) = copy(tiles = tiles.filter { it.id != tile.id } + tile)

    fun move(tile: Tile, x: Int, y: Int): Page? {
        val moved = tile.copy(x = x, y = y)
        val displaced = tiles.filter(moved::overlaps).map { it.copy(x = it.x + tile.x - x, y = it.y + tile.y - y) }
        val next = (displaced + moved).fold(this, Page::with)
        return next.takeIf { (displaced + moved).all(next::accepts) }
    }

    fun roomFor(kind: Kind): Tile? {
        val sizes = generateSequence(kind.width to kind.height) { (w, h) ->
            if (w == kind.minWidth && h == kind.minHeight) null else maxOf(w - 1, kind.minWidth) to maxOf(h - 1, kind.minHeight)
        }
        return sizes.firstNotNullOfOrNull { (w, h) ->
            (0..ROWS - h).firstNotNullOfOrNull { y -> (0..COLUMNS - w).firstNotNullOfOrNull { x -> Tile(kind = kind, x = x, y = y, w = w, h = h).takeIf(::accepts) } }
        }
    }
}

enum class Accent(val title: String) { INK("White"), BLUE("Blue"), GREEN("Green"), AMBER("Amber"), ROSE("Rose"), VIOLET("Violet") }

enum class Results(val title: String) { TABLET("On the tablet"), PC("On the PC"), BOTH("On both"), PROBLEMS("Only problems") }

enum class LongText(val title: String) { SCROLL("Scrolls"), ONCE("Scrolls once"), CUT("Is cut off") }

enum class Dock(val title: String) { BUBBLES("Bubbles"), NAMES("Names"), ICONS("Icons") }

enum class Pace(val title: String) { AUTO("Slower on battery"), FAST("Always fast"), SAVER("Always slow") }

enum class Awake(val title: String) { ALWAYS("Always"), CHARGING("While charging"), NEVER("Follow Android") }

@Serializable
data class Preferences(
    val black: Boolean = true,
    val pace: Pace = Pace.AUTO,
    val awake: Awake = Awake.CHARGING,
    val dimAfter: Int = 5,
    val dimTo: Int = 8,
    val aod: Boolean = true,
    val sleepWithPc: Boolean = false,
    val lowBattery: Int = 20,
    val colour: Boolean = false,
    val accent: Accent = Accent.INK,
    val textSize: Int = 100,
    val gap: Int = 10,
    val corners: Int = 16,
    val longText: LongText = LongText.SCROLL,
    val dock: Dock = Dock.BUBBLES,
    val swipes: Boolean = true,
    val results: Results = Results.TABLET,
    val resultSeconds: Int = 3,
    val resultSound: Boolean = false,
    val aodMusic: Boolean = true,
    val aodWeather: Boolean = true,
    val aodEvents: Boolean = true,
    val aodAgents: Boolean = true,
    val aodBatteries: Boolean = true,
    val aodSize: Int = 100,
    val kiosk: Boolean = false,
    val quietApps: List<String> = emptyList(),
)

@Serializable
data class Board(val pages: List<Page>, val preferences: Preferences = Preferences(), val tools: Tools = Tools()) {
    fun update(page: Page) = copy(pages = pages.map { if (it.id == page.id) page else it })

    fun insert(page: Page, after: String) = copy(pages = pages.flatMap { if (it.id == after) listOf(it, page) else listOf(it) })
}

data class Placed(val tile: Tile, val x: Int, val y: Int, val w: Int, val h: Int)

data class Arrangement(val columns: Int, val rows: Int, val tiles: List<Placed>)

fun Page.arrange(portrait: Boolean): Arrangement {
    if (!portrait) return Arrangement(COLUMNS, ROWS, tiles.map { Placed(it, it.x, it.y, it.w, it.h) })
    val columns = COLUMNS / 2
    val taken = mutableSetOf<Pair<Int, Int>>()
    val placed = tiles.sortedWith(compareBy(Tile::y, Tile::x)).map { tile ->
        val w = if (tile.w > columns / 2) columns else maxOf(tile.w, tile.kind.minWidth.coerceAtMost(columns))
        val (x, y) = generateSequence(0) { it + 1 }.firstNotNullOf { y ->
            (0..columns - w).firstOrNull { x -> cells(x, y, w, tile.h).none(taken::contains) }?.let { it to y }
        }
        taken += cells(x, y, w, tile.h)
        Placed(tile, x, y, w, tile.h)
    }
    val rows = maxOf(placed.maxOfOrNull { it.y + it.h } ?: 0, ROWS)
    val grown = placed.map { tile ->
        taken -= cells(tile.x, tile.y, tile.w, tile.h)
        val free = { w: Int, h: Int -> tile.x + w <= columns && tile.y + h <= rows && cells(tile.x, tile.y, w, h).none(taken::contains) }
        val w = generateSequence(tile.w) { it + 1 }.takeWhile { free(it, tile.h) }.last()
        val h = generateSequence(tile.h) { it + 1 }.takeWhile { free(w, it) }.last()
        taken += cells(tile.x, tile.y, w, h)
        tile.copy(w = w, h = h)
    }
    return Arrangement(columns, rows, grown)
}

private fun cells(x: Int, y: Int, w: Int, h: Int) = (y until y + h).flatMap { row -> (x until x + w).map { it to row } }.toSet()
