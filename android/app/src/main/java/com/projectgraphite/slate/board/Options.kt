package com.projectgraphite.slate.board

class Option(val key: String, val title: String, vararg val choices: Pair<String, String>)

private const val YES = "yes"
private const val NO = "no"

fun switch(key: String, title: String, on: Boolean = true) =
    if (on) Option(key, title, YES to "Show", NO to "Hide") else Option(key, title, NO to "Hide", YES to "Show")

val HEADING = switch("heading", "Heading")
val LOOK = Option("look", "Background", "card" to "Card", "outline" to "Outline", "none" to "None")
val TEXT_SIZE = Option("text", "Text", "100" to "Normal", "85" to "Small", "115" to "Large", "135" to "Larger")
val COMMON = listOf(HEADING, LOOK, TEXT_SIZE)

val SECONDS = switch("seconds", "Seconds", on = false)
val DATE = switch("date", "Date")
val READING = Option("reading", "Reading", *Reading.entries.map { it.name to it.title }.toTypedArray())
val BAR = switch("bar", "Bar")
val FILL = switch("fill", "Fill under the line", on = false)
val MINUTES = Option("minutes", "Length", "25" to "25 min", "5" to "5 min", "10" to "10 min", "15" to "15 min", "45" to "45 min", "50" to "50 min", "90" to "90 min")
val DISCORD_IDLE = Option("idle", "When not in a call", "rooms" to "Channels to join", "buttons" to "Buttons only", "notices" to "Notifications")
val DISCORD_FACES = switch("faces", "Pictures")
val DISCORD_TALK = switch("talk", "Hold to talk button", on = false)
val KEY_NAMES = switch("names", "Names")
val KEY_COLUMNS = Option("columns", "Columns", "0" to "Automatic", *(1..12).map { "$it" to "$it" }.toTypedArray())

val TIMER_SHOWS = Option("shows", "Shows", "timer" to "Timer", "pomodoro" to "Pomodoro", "stopwatch" to "Stopwatch", "date" to "Days until", "alarm" to "Next alarm")
val PAD_SPEED = Option("speed", "Pointer speed", "100" to "Normal", "60" to "Slow", "150" to "Fast", "220" to "Faster")
val PAD_SCROLL = Option("scroll", "Scrolling", "natural" to "Content follows fingers", "wheel" to "Like a mouse wheel")
val PAD_TAPS = Option("taps", "Tap to click", "yes" to "On", "no" to "Off")

operator fun Tile.get(option: Option): String = when (option) {
    READING -> reading.name
    MINUTES -> "$minutes"
    else -> options[option.key]?.takeIf { chosen -> option.choices.any { it.first == chosen } } ?: option.choices.first().first
}

fun Tile.shows(option: Option) = this[option] == YES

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
val APP_ORDER = Option("order", "Order of apps", "name" to "By name", "loud" to "By loudness")
val METERS = switch("meters", "Level meters")
val MICROPHONE = switch("microphone", "Microphone fader")
val SYSTEM_SOUNDS = switch("system", "System sounds")
