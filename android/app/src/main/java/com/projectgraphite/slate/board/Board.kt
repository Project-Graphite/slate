package com.projectgraphite.slate.board

import com.projectgraphite.slate.tools.Tools
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import java.util.UUID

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
    WORK("Work and people"),
    HOME("Home"),
    WEB("From the web"),
    PERSONAL("Personal"),
    LAYOUT("Page and tablet"),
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
    CLOCK(Group.TIME, "clock", "Clock", "Time and date", 4, 3, 2, 1, listOf(SECONDS, DATE)),
    WORLD_CLOCK(Group.TIME, "clock", "World clock", "Other cities at a glance", 4, 3, 2, 2),
    CALENDAR(Group.TIME, "calendar", "Month", "This month, with a dot on busy days", 4, 4, 3, 3, listOf(weekNumbers)),
    AGENDA(Group.TIME, "calendar", "Agenda", "Events and tasks from Google Calendar and Strata", 4, 6, 3, 2, listOf(agendaDays, agendaTasks)),
    TIMER(Group.TIME, "clock", "Timer", "Countdown for focus or breaks", 3, 4, 2, 2, listOf(MINUTES, TIMER_SHOWS)),
    NOTE(Group.PERSONAL, "note", "Note", "Text kept on this tablet", 4, 4, 2, 2),
    WEATHER(Group.TIME, "partCloud", "Weather", "Now, the next hours and five days", 4, 4, 2, 2),
    MEDIA(Group.SOUND, "music", "Now playing", "Cover, position and controls", 5, 4, 3, 2, listOf(playerVolume, playerQueue, playerLike, playerName, coverSize)),
    LYRICS(Group.SOUND, "lyrics", "Lyrics", "Words of the song from lrclib.net, looked up only while shown", 4, 6, 3, 2, listOf(lyricSize)),
    STAT(Group.PC, "dashboard", "Reading", "One number from the PC", 2, 2, 2, 1, listOf(READING, BAR, graphSpan)),
    GRAPH(Group.PC, "dashboard", "Graph", "One reading over the last minutes", 4, 3, 2, 2, listOf(READING, FILL, graphSpan)),
    PROCESSES(Group.PC, "dashboard", "Processes", "What uses the PC, with a way to end it", 5, 6, 3, 3),
    DRIVES(Group.PC, "folder", "Disks", "Space and activity of each disk", 4, 3, 2, 2),
    MIXER(Group.SOUND, "mixer", "Windows mixer", "A fader for every app", 8, 6, 3, 3, listOf(APP_ORDER, METERS, MICROPHONE, SYSTEM_SOUNDS, COMPACT)),
    SONAR(Group.SOUND, "headphones", "Sonar mixer", "SteelSeries Sonar's six channels", 7, 6, 4, 3, SONAR_CHANNELS.values + listOf(CHANNEL_APPS, PRESET_NAMES, CHAT_MIX, COMPACT)),
    ROUTING(Group.SOUND, "speaker", "Sonar routing", "Output, microphone and voice preset", 5, 6, 3, 3),
    KEYS(Group.CONTROL, "keyboard", "Keys", "Apps, hotkeys, links and actions", 6, 4, 1, 1, listOf(KEY_NAMES, KEY_COLUMNS)),
    BATTERIES(Group.PC, "battery", "Batteries", "Every wireless device, lowest first", 3, 4, 2, 2, listOf(batteryOrder)),
    AGENTS(Group.WORK, "sparkle", "Agents", "Approvals and every Claude Code, Codex and Antigravity session", 8, 8, 4, 3, AGENT_WIDGET_OPTIONS),
    LIMITS(Group.WORK, "sparkle", "Plan limits", "How much of each plan is used", 4, 4, 2, 2, LIMIT_WIDGET_OPTIONS),
    TOKENS(Group.WORK, "sparkle", "Tokens", "What each agent and model used in 30 days", 4, 4, 3, 3, TOKEN_WIDGET_OPTIONS),
    DISCORD(Group.WORK, "message", "Discord", "Your call, mute and channels to join", 4, 5, 2, 2, listOf(DISCORD_IDLE, DISCORD_FACES, DISCORD_TALK)),
    STARTUP(Group.PC, "power", "Startup apps", "What starts with Windows, on or off", 4, 4, 2, 2, listOf(startupShown)),
    MACHINE(Group.PC, "monitor", "This PC", "Uptime, last start and a waiting restart", 3, 3, 2, 2),
    TRACKPAD(Group.CONTROL, "cursor", "Trackpad", "Move, click and scroll on the PC", 6, 5, 3, 3, listOf(PAD_SPEED, PAD_SCROLL, PAD_TAPS)),
    TYPING(Group.CONTROL, "keyboard", "Typing", "Type on the PC, with numbers and media keys", 4, 3, 2, 2),
    POWER(Group.CONTROL, "power", "Power", "Sleep, restart or shut down the PC, now or later", 4, 3, 2, 2),
    WINDOWS(Group.CONTROL, "windows", "Open windows", "What is open on the PC, and where", 5, 6, 3, 2, listOf(WINDOW_TAP, MINIMISED_WINDOWS, WINDOW_SCREEN)),
    DOCKER(Group.WORK, "docker", "Docker", "Containers by project, with start and stop", 5, 5, 3, 2, listOf(DOCKER_STOPPED, DOCKER_PORTS)),
    GITHUB(Group.WORK, "pull", "GitHub", "Reviews, pull requests, checks and notifications", 5, 6, 3, 2, listOf(GITHUB_LIST, GITHUB_COUNTS)),
    MONITORS(Group.PC, "monitor", "Monitors", "Brightness, contrast and input of each screen", 4, 4, 2, 2, listOf(MONITOR_SLIDERS, MONITOR_CONTRAST)),
    NETWORK(Group.PC, "wifi", "Network", "Connection, ping and wake a device", 4, 4, 2, 2, listOf(NETWORK_GRAPHS, NETWORK_WAKE)),
    PRIVACY(Group.PC, "mic", "Microphone and camera", "Which app is listening or watching", 3, 3, 2, 1, listOf(PRIVACY_NAMES)),
    CLIPBOARD(Group.CONTROL, "clipboard", "Clipboard", "What the PC copied, and saved snippets", 4, 4, 2, 2, listOf(COPIED, SNIPPETS)),
    GAMES(Group.PC, "game", "Games", "Your Steam and NVIDIA games, ready to launch", 6, 5, 3, 2, listOf(GAME_ORDER, GAME_SOURCE, GAME_TITLES)),

    HOME_ASSISTANT(Group.HOME, "home", "Home Assistant", "Lights, switches, climate and scenes of your home", 5, 5, 2, 2),
    HOME_DASHBOARD(Group.HOME, "dashboard", "Home dashboard", "One of your Home Assistant dashboards, as it is", 8, 6, 3, 3),
    HOME_VOICE(Group.HOME, "mic", "Home voice", "Speak to Home Assistant and hear the answer", 3, 3, 2, 2),
    PRINTERS(Group.HOME, "docker", "3D printers", "Klipper, Bambu Lab and OctoPrint printers", 5, 4, 3, 2),
    MQTT(Group.HOME, "wifi", "MQTT", "Values and switches from your MQTT broker", 4, 4, 2, 2),

    OBS(Group.SOUND, "record", "OBS Studio", "Scenes, sources, sound, recording and stream", 6, 5, 2, 2),
    OUTPUTS(Group.SOUND, "speaker", "Sound devices", "Every output and microphone, with level and balance", 5, 5, 3, 2),
    VOICE(Group.SOUND, "mic", "Microphone", "Gain, mute, level and hold to talk", 3, 3, 2, 1),
    SPECTRUM(Group.SOUND, "dashboard", "Spectrum", "The sound the PC plays, as moving bars", 5, 3, 2, 1),
    SOUNDBOARD(Group.SOUND, "music", "Soundboard", "Your own sounds, played on the PC", 5, 4, 2, 2),
    RADIO(Group.SOUND, "speaker", "Radio", "Internet radio, played on the PC", 4, 4, 2, 2),
    CONSOLE(Group.SOUND, "mixer", "Voicemeeter", "Strips and buses of Voicemeeter", 7, 5, 3, 2),
    ON_AIR(Group.SOUND, "camera", "On air", "Lights up while you are heard, seen, recorded or live", 3, 2, 2, 1),

    PLEX(Group.SOUND, "play", "Plex", "What plays, what comes next and your playlists", 5, 5, 3, 2),
    JELLYFIN(Group.SOUND, "play", "Jellyfin", "Playing now, continue watching and what is new", 5, 5, 3, 2),
    PHOTOS(Group.PERSONAL, "image", "Photo frame", "Pictures from a folder on the PC or Immich", 5, 4, 2, 2),
    CAMERA(Group.HOME, "camera", "Camera", "A live picture from an IP camera or a PC screen", 5, 4, 2, 2),
    LISTEN(Group.SOUND, "headphones", "Listen", "The PC sound, on this tablet", 3, 3, 2, 1),
    TABLET_MIC(Group.SOUND, "mic", "Tablet microphone", "This tablet as a microphone for the PC", 3, 3, 2, 1),
    TABLET_MUSIC(Group.SOUND, "music", "Music on this tablet", "What this tablet plays, and its queue", 5, 4, 3, 2),

    STOCKS(Group.WEB, "dashboard", "Stocks", "Your list, with today's line", 4, 4, 2, 2),
    CRYPTO(Group.WEB, "dashboard", "Crypto", "Prices, the last day and the last week", 4, 4, 2, 2),
    RATES(Group.WEB, "refresh", "Exchange rates", "Daily rates and the last month", 4, 4, 2, 2),
    NEWS(Group.WEB, "note", "News", "Your feeds, Hacker News and stock forums", 5, 5, 3, 2),
    WEBSITES(Group.WEB, "link", "Websites", "Whether your sites answer, and how fast", 4, 4, 2, 2),
    PUSHED(Group.WEB, "send", "Pushed value", "What your own scripts send to Slate", 3, 2, 2, 1),
    INBOX(Group.WEB, "bell", "Messages", "What your own scripts tell you", 4, 4, 2, 2),
    PICTURE(Group.WEB, "image", "Picture", "A picture or webcam from the web, renewed as you like", 4, 4, 1, 1),
    WEB_PAGE(Group.WEB, "link", "Web page", "Any page, or your own HTML with live data from the PC", 6, 5, 2, 2),

    MAIL(Group.WORK, "message", "Mail", "Unread mail in each of your accounts", 3, 3, 2, 1),
    SLACK(Group.WORK, "message", "Slack", "Unread mentions and direct messages", 4, 4, 2, 2),
    TRELLO(Group.WORK, "check", "Trello", "Your cards by due date", 4, 5, 3, 2),
    GITEA(Group.WORK, "pull", "Gitea", "Reviews, pull requests and notifications of your own server", 5, 5, 3, 2),
    STARS(Group.WORK, "sparkle", "GitHub stars", "Stars of your repositories, and how they grow", 4, 4, 2, 2),
    FRIENDS(Group.PC, "game", "Steam friends", "Who is online and what they play", 4, 5, 2, 2),

    MODELS(Group.WORK, "sparkle", "Local models", "What llama-swap has loaded, and how fast it answers", 4, 4, 2, 2),
    HERMES(Group.WORK, "sparkle", "Hermes", "Hermes profiles, boards, tokens and cost", 5, 5, 3, 2),

    RULES(Group.CONTROL, "refresh", "Rules", "What your rules do right now, with a pause", 4, 4, 2, 2),
    OUTPUT(Group.CONTROL, "keyboard", "Command output", "What a command of yours prints, renewed as you like", 4, 3, 2, 1),
    SCREEN_TIME(Group.PC, "clock", "Computer time", "How long you used each app", 4, 5, 2, 2),
    JOBS(Group.CONTROL, "play", "Jobs", "Builds, tests, servers and Windows services to start and stop", 4, 5, 2, 2),

    DICTATION(Group.CONTROL, "mic", "Dictation", "Speak here, and it is typed on the PC", 3, 3, 2, 1),
    APP_KEYS(Group.CONTROL, "keyboard", "App keys", "Keys that follow the app in front on the PC", 5, 4, 2, 1),
    PC_NOTICES(Group.PC, "bell", "PC notifications", "What your PC apps tell you", 4, 5, 2, 2),

    DIAL(Group.TIME, "clock", "Analog clock", "A clock with hands, for here or another city", 3, 3, 2, 2),
    WORDS(Group.TIME, "clock", "Word clock", "The time in words", 4, 3, 2, 2),
    PROGRESS(Group.TIME, "calendar", "Time gone", "How much of the day, week, month and year has passed", 4, 3, 2, 1),
    NEXT_UP(Group.TIME, "calendar", "Next up", "Your next event, large, with a countdown", 4, 2, 2, 1),
    PRAYER(Group.TIME, "clock", "Prayer times", "Today's times, worked out on the tablet", 3, 5, 2, 2),
    MOON(Group.TIME, "moon", "Moon", "Tonight's moon, and the next full and new one", 3, 3, 2, 2),
    FOCUS(Group.TIME, "clock", "Focus history", "Minutes of focus on each day of the week", 4, 3, 2, 2),
    WATER(Group.PERSONAL, "check", "Water", "What you drank today, with reminders", 3, 3, 2, 2),
    COUNTER(Group.PERSONAL, "plus", "Counter", "Tap to count anything", 2, 2, 1, 1),
    BREATHE(Group.PERSONAL, "sparkle", "Breathe", "Slow breathing to follow", 3, 3, 2, 2),
    QUOTE(Group.PERSONAL, "note", "Quotes", "One quote at a time, or your own", 4, 2, 2, 1),
    PET(Group.PERSONAL, "sparkle", "Pet", "A small companion that reacts to your PC and your agents", 3, 3, 2, 2),
    TITLE(Group.LAYOUT, "note", "Title", "A heading for part of a page", 4, 1, 1, 1),
    STACK(Group.LAYOUT, "copy", "Stack", "Several widgets in one place, turning by themselves", 4, 4, 2, 2),
    PAGES(Group.LAYOUT, "dashboard", "Page buttons", "Buttons that open your pages", 6, 1, 1, 1),
    TABLET_APPS(Group.LAYOUT, "phone", "Apps on this tablet", "Open an app that is installed here", 5, 4, 2, 2),
    COMPUTERS(Group.LAYOUT, "monitor", "Computers", "The PCs this tablet is paired with", 3, 3, 2, 1),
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
    val upright: List<Spot> = emptyList(),
) {
    fun accepts(tile: Tile) = tile.x >= 0 && tile.y >= 0 && tile.w >= tile.kind.minWidth && tile.h >= tile.kind.minHeight &&
        tile.x + tile.w <= columns && tile.y + tile.h <= rows && tiles.none(tile::overlaps)

    fun sized(columns: Int, rows: Int): Page? {
        val next = copy(columns = columns, rows = rows, upright = emptyList())
        return next.takeIf { tiles.all(next::accepts) }
    }

    fun turned(): Page {
        val arrangement = arrange(portrait = true)
        return copy(tiles = arrangement.tiles.map { it.tile.copy(x = it.x, y = it.y, w = it.w, h = it.h) }, columns = arrangement.columns, rows = arrangement.rows, upright = emptyList())
    }

    fun keepTurned(edited: Page) = copy(
        upright = edited.tiles.map { Spot(it.id, it.x, it.y, it.w, it.h) },
        tiles = tiles.filter { tile -> edited.tiles.any { it.id == tile.id } },
    )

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
            (0..rows - h).firstNotNullOfOrNull { y -> (0..columns - w).firstNotNullOfOrNull { x -> Tile(kind = kind, x = x, y = y, w = w, h = h).takeIf(::accepts) } }
        }
    }
}

enum class Accent(val title: String) { INK("White"), BLUE("Blue"), GREEN("Green"), AMBER("Amber"), ROSE("Rose"), VIOLET("Violet"), OWN("Your own") }

enum class Theme(val title: String) { DARK("Dark"), LIGHT("Light"), CONTRAST("High contrast"), EINK("E-ink") }

enum class Edges(val title: String) { NONE("None"), BORDER("Border"), SHADOW("Shadow") }

enum class Face(val title: String) { PLAIN("Standard"), CONDENSED("Narrow"), LIGHT("Thin"), SERIF("Serif"), MONO("Fixed width"), CASUAL("Casual"), OWN("Your own file") }

enum class Results(val title: String) { TABLET("On the tablet"), PC("On the PC"), BOTH("On both"), PROBLEMS("Only problems") }

enum class LongText(val title: String) { SCROLL("Scrolls"), ONCE("Scrolls once"), CUT("Is cut off") }

enum class Dock(val title: String) { BUBBLES("Bubbles"), NAMES("Names"), ICONS("Icons") }

enum class Side(val title: String) { BOTTOM("Bottom"), TOP("Top"), LEFT("Left"), RIGHT("Right"), HIDDEN("Hidden") }

enum class Motion(val title: String) { SLIDE("Slide"), FADE("Fade"), ZOOM("Zoom"), NONE("None") }

enum class Hold(val title: String) { AUTO("Follow the tablet"), LANDSCAPE("Landscape"), PORTRAIT("Portrait") }

enum class Pace(val title: String) { AUTO("Slower on battery"), FAST("Always fast"), SAVER("Always slow") }

enum class Awake(val title: String) { ALWAYS("Always"), CHARGING("While charging"), NEVER("Follow Android") }

enum class NightInk(val title: String) { RED("Red"), GREY("Grey") }

enum class Tone(val title: String) { OFF("Off"), RISING("Rising"), FALLING("Falling"), BEEPS("Beeps"), DINGDONG("Ding dong"), BELL("Bell") }

enum class Buzz(val title: String) { OFF("Off"), SHORT("Short"), DOUBLE("Twice"), LONG("Long") }

@Serializable
data class Preferences(
    val black: Boolean = true,
    val theme: Theme = Theme.DARK,
    val pace: Pace = Pace.AUTO,
    val awake: Awake = Awake.CHARGING,
    val dimAfter: Int = 5,
    val dimTo: Int = 8,
    val aod: Boolean = true,
    val sleepWithPc: Boolean = false,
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
    val wallpaperDim: Int = 45,
    val wallpaperBlur: Int = 0,
    val wallpaperPlace: String = "centre",
    val wallpaperZoom: Int = 100,
    val artTint: Boolean = false,
    val longText: LongText = LongText.SCROLL,
    val dock: Dock = Dock.BUBBLES,
    val side: Side = Side.BOTTOM,
    val swipes: Boolean = true,
    val loop: Boolean = false,
    val volumeTurns: Boolean = false,
    val homeAfter: Int = 0,
    val homePage: String = "",
    val turnEvery: Int = 0,
    val turnPause: Int = 30,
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
    val nightInk: NightInk = NightInk.RED,
    val nightBrightness: Int = 1,
    val nightNear: Boolean = true,
    val autoBrightness: Boolean = false,
    val shift: Int = 2,
    val results: Results = Results.BOTH,
    val resultSeconds: Int = 3,
    val resultSound: Boolean = false,
    val toneDone: Tone = Tone.RISING,
    val toneFailed: Tone = Tone.FALLING,
    val toneApproval: Tone = Tone.OFF,
    val toneMessage: Tone = Tone.OFF,
    val toneTimer: Tone = Tone.OFF,
    val volume: Int = 70,
    val buzz: Buzz = Buzz.OFF,
    val aodMusic: Boolean = true,
    val aodWeather: Boolean = true,
    val aodEvents: Boolean = true,
    val aodAgents: Boolean = true,
    val aodBatteries: Boolean = true,
    val aodSize: Int = 100,
    val kiosk: Boolean = false,
    val quietApps: List<String> = emptyList(),
    val language: String = "auto",
)

@Serializable
data class Layout(val name: String, val pages: List<Page>)

@Serializable
data class Board(
    val pages: List<Page>,
    val preferences: Preferences = Preferences(),
    val tools: Tools = Tools(),
    val saved: List<Layout> = emptyList(),
    val fresh: Boolean = false,
) {
    fun update(page: Page) = copy(pages = pages.map { if (it.id == page.id) page else it })

    fun insert(page: Page, after: String) = copy(pages = pages.flatMap { if (it.id == after) listOf(it, page) else listOf(it) })
}

data class Placed(val tile: Tile, val x: Int, val y: Int, val w: Int, val h: Int)

data class Arrangement(val columns: Int, val rows: Int, val tiles: List<Placed>)

fun Page.arrange(portrait: Boolean): Arrangement {
    if (!portrait) return Arrangement(this.columns, this.rows, tiles.map { Placed(it, it.x, it.y, it.w, it.h) })
    val columns = this.columns / 2
    val set = upright.mapNotNull { spot -> tiles.firstOrNull { it.id == spot.id }?.let { Placed(it, spot.x, spot.y, spot.w, spot.h) } }
    val taken = set.flatMap { cells(it.x, it.y, it.w, it.h) }.toMutableSet()
    val placed = tiles.filter { tile -> set.none { it.tile.id == tile.id } }.sortedWith(compareBy(Tile::y, Tile::x)).map { tile ->
        val w = if (tile.w > columns / 2) columns else maxOf(tile.w, tile.kind.minWidth.coerceAtMost(columns))
        val (x, y) = generateSequence(0) { it + 1 }.firstNotNullOf { y ->
            (0..columns - w).firstOrNull { x -> cells(x, y, w, tile.h).none(taken::contains) }?.let { it to y }
        }
        taken += cells(x, y, w, tile.h)
        Placed(tile, x, y, w, tile.h)
    }
    val rows = maxOf((set + placed).maxOfOrNull { it.y + it.h } ?: 0, this.rows)
    if (set.isNotEmpty()) return Arrangement(columns, rows, set + placed)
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
