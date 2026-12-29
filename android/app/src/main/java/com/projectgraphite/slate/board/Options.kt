package com.projectgraphite.slate.board

class Option(val key: String, val title: String, vararg val choices: Pair<String, String>, val typed: String? = null, val way: Way = Way.PICK, val on: String = YES) {
    fun turned(on: Boolean) = choices.first { (it.first == this.on) == on }.first
}

fun typed(key: String, title: String, hint: String) = Option(key, title, typed = hint)

private const val YES = "yes"
private const val NO = "no"
private const val NAMES_ONLY = "only"

fun switch(key: String, title: String, on: Boolean = true) =
    if (on) Option(key, title, YES to "Show", NO to "Hide", way = Way.CHIP) else Option(key, title, NO to "Hide", YES to "Show", way = Way.CHIP)

val HEADING = switch("heading", "Heading")
val LOOK = Option("look", "Background", "card" to "Card", "outline" to "Outline", "none" to "None", way = Way.STYLE)
val TEXT_SIZE = Option("text", "Text", "100" to "Normal", "85" to "Small", "115" to "Large", "135" to "Larger", "170" to "Largest", way = Way.STEPS)
private const val AS_PAGE = "Match page"
private fun <T : Enum<T>> override(key: String, title: String, all: List<T>, way: Way, name: (T) -> String) =
    Option(key, title, "" to AS_PAGE, *all.map { it.name to name(it) }.toTypedArray(), way = way)

val OWN_FONT = override("font", "Font", Face.entries, Way.FONT, { it.title })
val OWN_ACCENT = override("accent", "Accent colour", Accent.entries, Way.ACCENT, { it.title })
val OWN_EDGES = override("edges", "Card edges", Edges.entries, Way.STYLE, { it.title })
val OWN_CORNERS = Option("corners", "Corners", "" to AS_PAGE, "4" to "Square", "16" to "Round", "28" to "Rounder", way = Way.STYLE)
val OWN_INNER = Option("inner", "Padding", "" to AS_PAGE, "6" to "Tight", "16" to "Normal", "24" to "Wide", way = Way.STYLE)
val OWN_OPACITY = Option("opacity", "Card", "" to AS_PAGE, "100" to "Solid", "75" to "Translucent", "45" to "Clear", "0" to "Invisible", way = Way.STYLE)
val WIDGET_LOOKS = listOf(OWN_FONT, OWN_ACCENT, OWN_EDGES, OWN_CORNERS, OWN_INNER, OWN_OPACITY)
val COMMON = listOf(HEADING, LOOK, TEXT_SIZE) + WIDGET_LOOKS

val SECONDS = switch("seconds", "Seconds", on = false)
val NETWORK_GRAPHS = switch("graphs", "Ping graphs")
val NETWORK_WAKE = switch("wake", "Wake buttons")
val DATE = switch("date", "Date")
val READING = Option("reading", "Reading", *Reading.entries.map { it.name to it.title }.toTypedArray())
val BAR = switch("bar", "Bar")
val FILL = switch("fill", "Fill under the line", on = false)
val MINUTES = Option("minutes", "Length", "25" to "25 min", "5" to "5 min", "10" to "10 min", "15" to "15 min", "30" to "30 min", "45" to "45 min", "50" to "50 min", "60" to "60 min", "90" to "90 min", way = Way.STEPS)
val PRIVACY_NAMES = switch("apps", "App names")
val WINDOW_TAP = Option("tap", "Tap a window", "front" to "Bring to front", "actions" to "Show actions")
val MINIMISED_WINDOWS = switch("minimised", "Minimised windows")
val WINDOW_SCREEN = switch("screen", "Screen number")
val DISCORD_IDLE = Option("idle", "When not in a call", "rooms" to "Channels to join", "buttons" to "Buttons only", "notices" to "Notifications", "ticker" to "One notification at a time")
val DISCORD_WORDS = switch("words", "Message text", on = false)
val DISCORD_FACES = switch("faces", "Pictures")
val DISCORD_TALK = switch("talk", "Hold to talk button", on = false)
val KEY_NAMES = Option("names", "Keys show", YES to "Icon and name", NAMES_ONLY to "Names only", NO to "Icons only", way = Way.STYLE)
val KEY_COLUMNS = Option("columns", "Columns", "0" to "Automatic", *(1..20).map { "$it" to "$it" }.toTypedArray(), way = Way.STEPS)
val MONITOR_CONTRAST = switch("contrast", "Contrast", on = false)
val COPIED = switch("copied", "Clipboard contents")
val SNIPPETS = switch("snippets", "Saved snippets")
val GAME_ORDER = Option("order", "Order", "recent" to "Last played", "name" to "Name")
val GAME_SOURCE = Option("source", "Games", "all" to "All", "steam" to "Steam", "xbox" to "Xbox", "epic" to "Epic", "gog" to "GOG", "ubisoft" to "Ubisoft", "ea" to "EA", "battlenet" to "Battle.net", "riot" to "Riot", "other" to "Other")
val GAME_TITLES = switch("titles", "Names", on = false)

val TIMER_SHOWS = Option("shows", "Shows", "timer" to "Timer", "stopwatch" to "Stopwatch", "date" to "Days until", "alarm" to "Next alarm")
val PAD_SPEED = Option("speed", "Pointer speed", "100" to "Normal", "60" to "Slow", "150" to "Fast", "220" to "Faster", way = Way.STEPS)
val PAD_SCROLL = Option("scroll", "Scrolling", "natural" to "Content follows fingers", "wheel" to "Like a mouse wheel")
val PAD_TAPS = Option("taps", "Tap to click", "yes" to "On", "no" to "Off", way = Way.SWITCH)

operator fun Tile.get(option: Option): String = when (option) {
    READING -> reading.name
    MINUTES -> "$minutes"
    else -> if (option.typed != null) options[option.key].orEmpty() else options[option.key]?.takeIf { chosen -> option.choices.any { it.first == chosen } } ?: option.choices.first().first
}

fun Tile.shows(option: Option) = this[option] == option.on

fun keysNamed(shown: String) = shown != NO
fun keysPictured(shown: String) = shown != NAMES_ONLY

fun Tile.uses(option: Option) = when (option) {
    MINUTES, TIMER_PRESETS -> this[TIMER_SHOWS] == "timer"
    agendaDays, agendaTasks -> this[agendaShows] == "list"
    NEXT_ALL_DAY -> this[agendaShows] == "next"
    CLOCK_DATE_STYLE -> shows(DATE)
    BAR -> this[STAT_LOOK] == "number"
    READING -> kind != Kind.STAT || this[STAT_LOOK] != "graphics"
    in STAT_MORE -> this[STAT_LOOK] != "graphics"
    PET_CPU -> shows(PET_LOAD)
    APP_ORDER -> this[ONE_APP].isBlank()
    else -> true
}

fun Tile.with(option: Option, value: String) = when (option) {
    READING -> copy(reading = Reading.valueOf(value))
    MINUTES -> copy(minutes = value.toInt())
    else -> copy(options = options + (option.key to value))
}

private val SONAR_CHANNEL_NAMES = listOf("master" to "Master", "game" to "Game", "chat" to "Chat", "media" to "Media", "aux" to "Aux", "mic" to "Mic")
val SONAR_CHANNELS = SONAR_CHANNEL_NAMES.associate { (id, name) -> id to switch("channel-$id", "$name channel") }
val CHANNEL_APPS = switch("apps", "Apps under channels")
val PRESET_NAMES = switch("presets", "Preset names")
val CHAT_MIX = switch("mix", "Chat mix")
val COMPACT = switch("compact", "Compact faders", on = false)
val ONE_APP = typed("only", "Single app", "App name, blank for all apps")
val APP_ORDER = Option("order", "Order of apps", "name" to "By name", "loud" to "By loudness")
val METERS = switch("meters", "Level meters")
val MICROPHONE = switch("microphone", "Microphone fader")
val SYSTEM_SOUNDS = switch("system", "System sounds")
val MOD_WIDGET = typed("widget", "Widget", "Mod widget")
val MOD_FILTERS = typed("filters", "Filters", "Leave blank for all")
