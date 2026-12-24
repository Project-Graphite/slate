package com.projectgraphite.slate.board

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.JsonTransformingSerializer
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
    WORK("Work and people"),
    HOME("Home"),
    WEB("From the web"),
    PERSONAL("Personal"),
    LAYOUT("Page and device"),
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
    WORLD_CLOCK(Group.TIME, "clock", "World clock", "Other cities at a glance", 4, 3, 2, 2, listOf(CITY_NAMES)),
    CALENDAR(Group.TIME, "calendar", "Month", "This month, with a dot on busy days", 4, 4, 3, 3, listOf(weekNumbers, MONTH_LIST)),
    AGENDA(Group.TIME, "calendar", "Agenda", "Events and tasks from Strata and your calendar links", 4, 6, 3, 2, listOf(agendaDays, agendaTasks)),
    TIMER(Group.TIME, "clock", "Timer", "Countdown for focus or breaks", 3, 4, 2, 2, listOf(MINUTES, TIMER_SHOWS, TIMER_PRESETS)),
    NOTE(Group.PERSONAL, "note", "Note", "Text and checklists kept on the PC", 4, 4, 2, 2, listOf(NOTE_SIZE, NOTE_ALIGN)),
    WEATHER(Group.TIME, "partCloud", "Weather", "Now, the next hours and five days", 4, 4, 2, 2, listOf(WEATHER_VIEW, WEATHER_DETAILS)),
    MEDIA(Group.SOUND, "music", "Now playing", "Cover, position and controls", 5, 4, 3, 2, listOf(playerVolume, playerQueue, playerLike, playerSaved, playerName, coverSize)),
    LYRICS(Group.SOUND, "lyrics", "Lyrics", "Words of the song from lrclib.net, looked up only while shown", 4, 6, 3, 2, listOf(lyricSize)),
    STAT(Group.PC, "dashboard", "Reading", "One number from the PC", 2, 2, 2, 1, listOf(READING, BAR, graphSpan, STAT_LOOK, STAT_LIMIT) + STAT_MORE),
    GRAPH(Group.PC, "dashboard", "Graph", "One reading over the last minutes", 4, 3, 2, 2, listOf(READING, FILL, graphSpan)),
    PROCESSES(Group.PC, "dashboard", "Processes", "What uses the PC, with a way to end it", 5, 6, 3, 3),
    DRIVES(Group.PC, "folder", "Disks", "Space and activity of each disk", 4, 3, 2, 2),
    MIXER(Group.SOUND, "mixer", "Windows mixer", "A fader for every app", 8, 6, 3, 3, listOf(ONE_APP, APP_ORDER, METERS, MICROPHONE, SYSTEM_SOUNDS, COMPACT)),
    SONAR(Group.SOUND, "headphones", "Sonar mixer", "SteelSeries Sonar's six channels", 7, 6, 4, 3, SONAR_CHANNELS.values + listOf(CHANNEL_APPS, PRESET_NAMES, CHAT_MIX, COMPACT)),
    ROUTING(Group.SOUND, "speaker", "Sonar routing", "Output, microphone and voice preset", 5, 6, 3, 3),
    KEYS(Group.CONTROL, "keyboard", "Keys", "Apps, hotkeys, links and actions", 6, 4, 1, 1, listOf(KEY_NAMES, KEY_COLUMNS)),
    BATTERIES(Group.PC, "battery", "Batteries", "Every wireless device, lowest first", 3, 4, 2, 2, listOf(batteryOrder)),
    AGENTS(Group.WORK, "sparkle", "Agents", "Approvals and every coding agent session", 8, 8, 4, 3, AGENT_WIDGET_OPTIONS),
    LIMITS(Group.WORK, "sparkle", "Plan limits", "How much of each plan is used", 4, 4, 2, 2, LIMIT_WIDGET_OPTIONS),
    TOKENS(Group.WORK, "sparkle", "Tokens", "What each agent and model used in 30 days", 4, 4, 3, 3, TOKEN_WIDGET_OPTIONS),
    DISCORD(Group.WORK, "message", "Discord", "Your call, mute and channels to join", 4, 5, 2, 2, listOf(DISCORD_IDLE, DISCORD_WORDS, DISCORD_FACES, DISCORD_TALK)),
    STARTUP(Group.PC, "power", "Startup apps", "What starts with Windows, on or off", 4, 4, 2, 2, listOf(startupShown)),
    MACHINE(Group.PC, "monitor", "This PC", "Uptime, last start and a waiting restart", 3, 3, 2, 2),
    TRACKPAD(Group.CONTROL, "cursor", "Trackpad", "Move, click and scroll on the PC", 6, 5, 3, 3, listOf(PAD_SPEED, PAD_SCROLL, PAD_TAPS)),
    TYPING(Group.CONTROL, "keyboard", "Typing", "Type on the PC, with numbers and media keys", 4, 3, 2, 2),
    EXTRA_SCREEN(Group.CONTROL, "monitor", "Extra screen", "This device as one more screen of the PC, with touch", 12, 8, 4, 3),
    POWER(Group.CONTROL, "power", "Power", "Sleep, restart or shut down the PC, now or later", 4, 3, 2, 2),
    WINDOWS(Group.CONTROL, "windows", "Open windows", "What is open on the PC, and where", 5, 6, 3, 2, listOf(WINDOW_TAP, MINIMISED_WINDOWS, WINDOW_SCREEN)),
    DOCKER(Group.WORK, "docker", "Docker", "Containers by project, with start and stop", 5, 5, 3, 2, listOf(DOCKER_STOPPED, DOCKER_PORTS)),
    GITHUB(Group.WORK, "pull", "GitHub", "Reviews, pull requests, checks and notifications", 5, 6, 3, 2, listOf(GITHUB_LIST, GITHUB_COUNTS)),
    MONITORS(Group.PC, "monitor", "Monitors", "Brightness, contrast and input of each screen", 4, 4, 2, 2, listOf(MONITOR_SLIDERS, MONITOR_CONTRAST)),
    NETWORK(Group.PC, "wifi", "Network", "Connection, ping and wake a device", 4, 4, 2, 2, listOf(NETWORK_GRAPHS, NETWORK_WAKE)),
    PRIVACY(Group.PC, "mic", "Microphone and camera", "Which app is listening or watching", 3, 3, 2, 1, listOf(PRIVACY_NAMES)),
    CLIPBOARD(Group.CONTROL, "clipboard", "Clipboard", "What the PC copied, and saved snippets", 4, 4, 2, 2, listOf(COPIED, SNIPPETS)),
    GAMES(Group.PC, "game", "Games", "Your installed games, ready to launch", 6, 5, 3, 2, listOf(GAME_ORDER, GAME_SOURCE, GAME_TITLES)),

    HOME_ASSISTANT(Group.HOME, "home", "Home Assistant", "Lights, switches, climate and scenes of your home", 5, 5, 2, 2, listOf(HOUSE_ENTITIES, HOUSE_TAP, HOUSE_LAYOUT)),
    HOME_DASHBOARD(Group.HOME, "dashboard", "Home dashboard", "One of your Home Assistant dashboards, as it is", 8, 6, 3, 3, listOf(HOME_VIEW, HOME_ADDRESS, HOME_BARS)),
    HOME_VOICE(Group.HOME, "mic", "Home voice", "Speak to Home Assistant and hear the answer", 3, 3, 2, 2, listOf(VOICE_ASSISTANT, VOICE_SPOKEN)),
    PRINTERS(Group.HOME, "printer", "3D printers", "Klipper, Bambu Lab and OctoPrint printers", 5, 4, 3, 2, listOf(PRINTER_NAME, PRINTER_HEATS, PRINTER_FILE, PRINTER_CAMERA)),
    MQTT(Group.HOME, "wifi", "MQTT", "Values and switches from your MQTT broker", 4, 4, 2, 2, listOf(MQTT_VALUES, MQTT_ACTIONS, MQTT_CONNECTION)),

    OBS(Group.SOUND, "record", "OBS Studio", "Scenes, sources, sound, recording and stream", 6, 5, 2, 2, listOf(OBS_SHOWS)),
    OUTPUTS(Group.SOUND, "speaker", "Sound devices", "Every output and microphone, with level and balance", 5, 5, 3, 2, listOf(OUTPUTS_WHICH)),
    VOICE(Group.SOUND, "mic", "Microphone", "Gain, mute, level and hold to talk", 3, 3, 2, 1, listOf(VOICE_DEVICE, VOICE_LOOK)),
    SPECTRUM(Group.SOUND, "dashboard", "Spectrum", "The sound the PC plays, as moving bars", 5, 3, 2, 1, listOf(SPECTRUM_BARS, SPECTRUM_SPEED, SPECTRUM_PEAKS)),
    SOUNDBOARD(Group.SOUND, "music", "Soundboard", "Your own sounds, played on the PC", 5, 4, 2, 2),
    RADIO(Group.SOUND, "speaker", "Radio", "Internet radio, played on the PC", 4, 4, 2, 2),
    CONSOLE(Group.SOUND, "mixer", "Voicemeeter", "Strips and buses of Voicemeeter", 7, 5, 3, 2, listOf(CONSOLE_SHOWS)),
    ON_AIR(Group.SOUND, "camera", "On air", "Lights up while you are heard, seen, recorded or live", 3, 2, 2, 1, listOf(AIR_LOOK, AIR_PUSHED)),

    PLEX(Group.SOUND, "play", "Plex", "What plays, what comes next and your playlists", 5, 5, 3, 2, listOf(SERVER_PLAYER, SERVER_LISTS)),
    JELLYFIN(Group.SOUND, "play", "Jellyfin", "Playing now, continue watching and what is new", 5, 5, 3, 2, listOf(SERVER_PLAYER, SERVER_LISTS)),
    PHOTOS(Group.PERSONAL, "image", "Photo frame", "Pictures from a folder on the PC or Immich", 5, 4, 2, 2, listOf(PHOTO_INTERVAL, PHOTO_FIT, PHOTO_ORDER)),
    CAMERA(Group.HOME, "camera", "Camera", "A live picture from an IP camera or a PC screen", 5, 4, 2, 2, listOf(CAMERA_NAME, CAMERA_RATE)),
    LISTEN(Group.SOUND, "headphones", "Listen", "The PC sound, on this device", 3, 3, 2, 1, listOf(LISTEN_PC)),
    TABLET_MIC(Group.SOUND, "mic", "Device microphone", "This device as a microphone for the PC", 3, 3, 2, 1, listOf(MIC_GAIN, MIC_DELAY, MIC_MUTED)),

    STOCKS(Group.WEB, "dashboard", "Stocks", "Your list, with today's line", 4, 4, 2, 2, STOCK_OPTIONS),
    CRYPTO(Group.WEB, "dashboard", "Crypto", "Prices, the last day and the last week", 4, 4, 2, 2, CRYPTO_OPTIONS),
    RATES(Group.WEB, "refresh", "Exchange rates", "Daily rates and the last month", 4, 4, 2, 2, RATE_OPTIONS),
    NEWS(Group.WEB, "note", "News", "Your feeds, Hacker News and stock forums", 5, 5, 3, 2, NEWS_OPTIONS),
    WEBSITES(Group.WEB, "link", "Websites", "Whether your sites answer, and how fast", 4, 4, 2, 2),
    PUSHED(Group.WEB, "send", "Pushed value", "What your own scripts send to Slate", 3, 2, 2, 1, PUSHED_OPTIONS),
    INBOX(Group.WEB, "bell", "Messages", "What your own scripts tell you", 4, 4, 2, 2, INBOX_OPTIONS),
    PICTURE(Group.WEB, "image", "Picture", "A picture or webcam from the web, renewed as you like", 4, 4, 1, 1, PICTURE_OPTIONS),
    WEB_PAGE(Group.WEB, "link", "Web page", "Any page, or your own HTML with live data from the PC", 6, 5, 2, 2, PAGE_OPTIONS),

    MAIL(Group.WORK, "message", "Mail", "Unread mail in each of your accounts", 3, 3, 2, 1, listOf(MAIL_ACCOUNT)),
    SLACK(Group.WORK, "message", "Slack", "Unread mentions and direct messages", 4, 4, 2, 2),
    TRELLO(Group.WORK, "check", "Trello", "Your cards by due date", 4, 5, 3, 2, listOf(TRELLO_BOARD, TRELLO_SHOWS)),
    GITEA(Group.WORK, "pull", "Gitea", "Reviews, pull requests and notifications of your own server", 5, 5, 3, 2, listOf(GITEA_LIST, GITHUB_COUNTS)),
    STARS(Group.WORK, "sparkle", "GitHub stars", "Stars of your repositories, and how they grow", 4, 4, 2, 2, listOf(STAR_LINE)),
    FRIENDS(Group.PC, "game", "Steam friends", "Who is online and what they play", 4, 5, 2, 2, listOf(FRIENDS_OFFLINE, FRIENDS_PICTURES)),

    MODELS(Group.WORK, "sparkle", "Local models", "What llama-swap, Ollama and LM Studio have loaded, and load or unload it", 4, 4, 2, 2, MODEL_WIDGET_OPTIONS),
    HERMES(Group.WORK, "sparkle", "Hermes", "Hermes profiles, boards, tokens and cost", 5, 5, 3, 2, HERMES_WIDGET_OPTIONS),

    RULES(Group.CONTROL, "refresh", "Rules", "What your rules do right now, with a pause", 4, 4, 2, 2),
    SENSES(Group.CONTROL, "eye", "Senses", "What this device sees and feels, and what that starts", 4, 4, 2, 2),
    VOICE_COMMANDS(Group.CONTROL, "mic", "Voice commands", "Hold and say what the PC should do", 3, 3, 2, 1),
    OUTPUT(Group.CONTROL, "keyboard", "Command output", "What a command of yours prints, renewed as you like", 4, 3, 2, 1, listOf(OUTPUT_COMMAND)),
    SCREEN_TIME(Group.PC, "clock", "Computer time", "How long you used each app", 4, 5, 2, 2, listOf(TIME_SPAN, TIME_CHART)),
    JOBS(Group.CONTROL, "play", "Jobs", "Builds, tests, servers and Windows services to start and stop", 4, 5, 2, 2),

    DICTATION(Group.CONTROL, "mic", "Voice typing", "Windows voice typing on the PC, into the window in front", 3, 3, 2, 1),
    APP_KEYS(Group.CONTROL, "keyboard", "App keys", "Keys that follow the app in front on the PC", 5, 4, 2, 1, listOf(KEY_NAMES, APP_DIAL)),
    PC_NOTICES(Group.PC, "bell", "PC notifications", "What your PC apps tell you", 4, 5, 2, 2, listOf(NOTICE_TEXT)),

    DIAL(Group.TIME, "clock", "Analog clock", "A clock with hands, for here or another city", 3, 3, 2, 2, listOf(DIAL_FACE, DIAL_SECONDS)),
    WORDS(Group.TIME, "clock", "Word clock", "The time in words", 4, 3, 2, 2, listOf(WORD_DATE)),
    PROGRESS(Group.TIME, "calendar", "Time gone", "How much of the day, week, month and year has passed", 4, 3, 2, 1, PROGRESS_ROWS),
    NEXT_UP(Group.TIME, "calendar", "Next up", "Your next event, large, with a countdown", 4, 2, 2, 1, listOf(NEXT_ALL_DAY)),
    PRAYER(Group.TIME, "clock", "Prayer times", "Today's times, worked out on the PC", 3, 5, 2, 2, listOf(PRAYER_SUNRISE)),
    MOON(Group.TIME, "moon", "Moon", "Tonight's moon, and the next full and new one", 3, 3, 2, 2, listOf(MOON_VIEW, MOON_SUN)),
    FOCUS(Group.TIME, "clock", "Focus history", "Minutes of focus on each day of the week", 4, 3, 2, 2),
    WATER(Group.PERSONAL, "check", "Water", "What you drank today, with reminders", 3, 3, 2, 2),
    COUNTER(Group.PERSONAL, "plus", "Counter", "Tap to count anything", 2, 2, 1, 1, listOf(COUNTER_STEP, COUNTER_TARGET)),
    HABITS(Group.PERSONAL, "check", "Habits", "Tick what you did today", 3, 4, 2, 2),
    BREATHE(Group.PERSONAL, "sparkle", "Breathe", "Slow breathing to follow", 3, 3, 2, 2, listOf(BREATHE_RHYTHM, BREATHE_OWN)),
    QUOTE(Group.PERSONAL, "note", "Quotes", "One quote at a time, or your own", 4, 2, 2, 1, listOf(QUOTE_EVERY, QUOTE_FROM)),
    PET(Group.PERSONAL, "sparkle", "Pet", "A small companion that reacts to your PC and your agents", 3, 3, 2, 2, listOf(PET_CAPTION, PET_COLOUR, PET_SOUNDS, PET_AGENTS, PET_LOAD, PET_CPU, PET_CHECKS, PET_QUOTA, PET_MUSIC, PET_SLEEP)),
    TITLE(Group.LAYOUT, "note", "Title", "A heading for part of a page", 4, 1, 1, 1, listOf(TITLE_WORDS, TITLE_ALIGN, TITLE_SIZE)),
    STACK(Group.LAYOUT, "copy", "Stack", "Several widgets in one place, turning by themselves", 4, 4, 2, 2, listOf(STACK_TURN, STACK_ORDER, STACK_DOTS)),
    PAGES(Group.LAYOUT, "dashboard", "Page buttons", "Buttons that open your pages", 6, 1, 1, 1, listOf(PAGE_LABELS, PAGE_ONLY)),
    COMPUTERS(Group.LAYOUT, "monitor", "Computers", "The PCs this device is paired with", 3, 3, 2, 1),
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
    val zones: List<String> = emptyList(),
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

    fun roomFor(kind: Kind): Tile? {
        val least = kind.minWidth.coerceAtMost(columns) to kind.minHeight.coerceAtMost(rows)
        val sizes = generateSequence(kind.width.coerceAtMost(columns) to kind.height.coerceAtMost(rows)) { (w, h) ->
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

enum class LongText(val title: String) { SCROLL("Scrolls"), ONCE("Scrolls once"), CUT("Is cut off") }

enum class Dock(val title: String) { BUBBLES("Bubbles"), NAMES("Names"), ICONS("Icons") }

enum class Connection(val title: String) { NAMED("Icon and name"), ICON("Icon"), HIDDEN("Hide") }

enum class Side(val title: String) { BOTTOM("Bottom"), TOP("Top"), LEFT("Left"), RIGHT("Right"), FLOATING("Floating"), HIDDEN("Hidden") }

enum class Motion(val title: String) { SLIDE("Slide"), FADE("Fade"), ZOOM("Zoom"), NONE("None") }

enum class Hold(val title: String) { AUTO("Follow the device"), LANDSCAPE("Landscape"), PORTRAIT("Portrait") }

enum class Pace(val title: String) { AUTO("Slower on battery"), FAST("Always fast"), SAVER("Always slow") }

enum class Awake(val title: String) { ALWAYS("Always"), CHARGING("While charging"), NEVER("Follow Android") }

enum class ScreenOff(val title: String) { NEVER("Never, only dims"), SLEEPS("Shuts down or sleeps"), LOCKS("Shuts down, sleeps or is locked") }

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
    val offAfter: Int = 0,
    val aod: Boolean = true,
    val screenOff: ScreenOff = ScreenOff.NEVER,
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
    val wallpaperPhotos: Boolean = false,
    val wallpaperDim: Int = 45,
    val wallpaperBlur: Int = 0,
    val wallpaperPlace: String = "centre",
    val wallpaperZoom: Int = 100,
    val artTint: Boolean = false,
    val longText: LongText = LongText.SCROLL,
    val dock: Dock = Dock.BUBBLES,
    val side: Side = Side.BOTTOM,
    val connection: Connection = Connection.NAMED,
    val swipes: Boolean = true,
    val loop: Boolean = false,
    val volumeTurns: Boolean = false,
    val homeAfter: Int = 0,
    val homePage: String = "",
    val dropPage: String = "",
    val topApps: List<String> = emptyList(),
    val turnEvery: Int = 0,
    val switchCountdown: Int = 0,
    val switchGap: Int = 0,
    val ruleHold: Int = 0,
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
    val agentBanner: Boolean = true,
    val toneDone: Tone = Tone.RISING,
    val toneFailed: Tone = Tone.FALLING,
    val toneApproval: Tone = Tone.OFF,
    val toneMessage: Tone = Tone.OFF,
    val toneTimer: Tone = Tone.RISING,
    val volume: Int = 70,
    val buzz: Buzz = Buzz.OFF,
    val aodMusic: Boolean = true,
    val aodWeather: Boolean = true,
    val aodEvents: Boolean = true,
    val aodAgents: Boolean = true,
    val aodBatteries: Boolean = true,
    val aodPhotos: Boolean = false,
    val aodSize: Int = 100,
    val kiosk: Boolean = false,
    val quietApps: List<String> = emptyList(),
    val noticeAlert: NoticeAlert = NoticeAlert.NONE,
    val chargeCare: Boolean = false,
    val chargeLow: Int = 40,
    val chargeHigh: Int = 80,
    val units: Units = Units(),
    val language: String = "auto",
) {
    val turnsOff get() = screenOff != ScreenOff.NEVER || offAfter != 0

    val dimMillis get() = if (dimAfter < 0) dimAfter * -1_000L else dimAfter * 60_000L
}

object KnownPages : JsonTransformingSerializer<List<Page>>(ListSerializer(Page.serializer())) {
    private val removedKey = JsonObject(mapOf("type" to JsonPrimitive("tool"), "what" to JsonPrimitive("apps")))

    private fun kept(value: JsonElement): JsonElement? = when (value) {
        is JsonArray -> JsonArray(value.mapNotNull(::kept))
        is JsonObject -> {
            val inside = value.mapNotNull { (name, held) -> kept(held)?.let { name to it } }.toMap()
            val unknown = "x" in value && value["kind"].let { it is JsonPrimitive && it.content !in Kind.entries.map(Kind::name) }
            if (value == removedKey || unknown || (value.keys - inside.keys - "held").isNotEmpty()) null else JsonObject(inside)
        }
        else -> value
    }

    override fun transformDeserialize(element: JsonElement) = kept(element) ?: element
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

    fun blank(name: String, after: String) = pages.first { it.id == after }.let { Page(name = name, columns = it.columns, rows = it.rows) }

    fun insert(page: Page, after: String) = copy(pages = pages.flatMap { if (it.id == after) listOf(it, page) else listOf(it) })
}
