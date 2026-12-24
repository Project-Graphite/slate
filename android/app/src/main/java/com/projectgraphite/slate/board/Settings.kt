package com.projectgraphite.slate.board

import com.projectgraphite.slate.link.Languages

enum class Way { SWITCH, STEPS, PICK, THEME, ACCENT, TIME, WORDS }

class Part(val area: String, val title: String)

data class Setting(
    val part: Part,
    val key: String,
    val title: String,
    val choices: List<Pair<String, String>>,
    val way: Way,
    val typed: String? = null,
    val only: List<String> = emptyList(),
    val together: String? = null,
    val read: (Preferences) -> String,
    val write: Preferences.(String) -> Preferences,
) {
    fun accepts(value: String) = typed != null || choices.any { it.first == value }

    fun matters(preferences: Preferences) = only.isEmpty() || only.any { wish ->
        val key = wish.substringBefore('=').removeSuffix("!")
        val now = if (key == "wallpaper") preferences.wallpaper else settings.first { it.key == key }.read(preferences)
        (now == wish.substringAfter('=')) != ("!=" in wish)
    }
}

private fun setting(part: Part, key: String, title: String, choices: List<Pair<String, String>>, read: (Preferences) -> String, way: Way = Way.PICK, write: Preferences.(String) -> Preferences) =
    Setting(part, key, title, choices, way, read = read, write = write)

private fun toggle(part: Part, key: String, title: String, read: (Preferences) -> Boolean, write: Preferences.(Boolean) -> Preferences) =
    setting(part, key, title, listOf("true" to "On", "false" to "Off"), { "${read(it)}" }, Way.SWITCH) { write(it.toBoolean()) }

private fun number(part: Part, key: String, title: String, choices: List<Pair<Int, String>>, read: (Preferences) -> Int, write: Preferences.(Int) -> Preferences) =
    setting(part, key, title, choices.map { (value, name) -> "$value" to name }, { "${read(it)}" }, Way.STEPS) { write(it.toInt()) }

private fun <T : Enum<T>> choice(part: Part, key: String, title: String, all: List<T>, name: (T) -> String, read: (Preferences) -> T, way: Way = Way.PICK, write: Preferences.(T) -> Preferences) =
    setting(part, key, title, all.map { it.name to name(it) }, { read(it).name }, way) { chosen -> write(all.first { it.name == chosen }) }

private fun words(part: Part, key: String, title: String, hint: String, read: (Preferences) -> String, way: Way = Way.WORDS, write: Preferences.(String) -> Preferences) =
    Setting(part, key, title, emptyList(), way, hint, read = read, write = write)

private fun Setting.onlyFor(vararg wishes: String) = copy(only = wishes.toList())

private fun Setting.togetherAs(title: String) = copy(together = title)

const val LOOKS = "Look"
const val PAGES = "Pages and dock"
const val SCREEN = "Screen and night"
const val SOUNDS = "Sounds and notices"
const val DEVICE = "PC and this device"
const val RARE = "Rarely changed"

private val COLOURS = Part(LOOKS, "Colours")
val TEXT = Part(LOOKS, "Text")
val CARDS = Part(LOOKS, "Cards")
val PICTURE = Part(LOOKS, "Picture behind the page")
private val DOCK = Part(PAGES, "Dock")
private val TURNING = Part(PAGES, "Turning pages")
val LAYOUT = Part(PAGES, "Layout")
private val REST = Part(SCREEN, "When nobody touches it")
private val NIGHT = Part(SCREEN, "Night clock")
private val POWER = Part(SCREEN, "Brightness and battery")
val RESULTS = Part(SOUNDS, "What you did")
private val NEWS = Part(SOUNDS, "Agents, messages and timers")
val BRIDGE = Part(SOUNDS, "Between the PC and this device")
val HERE = Part(DEVICE, "This device")
private val RARE_PAGES = Part(RARE, "Pages")
private val RARE_RULES = Part(RARE, "When a rule turns the page")
private val RARE_SCREEN = Part(RARE, "Screen and keys")
private val RARE_UNITS = Part(RARE, "Units and time")

private val background = setting(
    COLOURS, "black", "Background",
    listOf("true" to "Black", "false" to "Graphite", "light" to "Light", "contrast" to "High contrast", "eink" to "E-ink", "glass" to "Glass", "terminal" to "Terminal", "soft" to "Soft", "deep" to "Deep"),
    { if (it.theme == Theme.DARK) "${it.black}" else it.theme.name.lowercase() },
    Way.THEME,
) { chosen ->
    if (chosen == "true" || chosen == "false") copy(theme = Theme.DARK, black = chosen.toBoolean())
    else copy(theme = Theme.valueOf(chosen.uppercase()))
}

val settings: List<Setting> = listOf(
    background,
    choice(COLOURS, "accent", "Colour of what is on", Accent.entries, { it.title }, { it.accent }, Way.ACCENT) { copy(accent = it) },
    words(COLOURS, "ownAccent", "Your own colour", "A colour such as #2dd4bf", { it.ownAccent }) { copy(ownAccent = it.trim()) }.onlyFor("accent=OWN"),
    setting(COLOURS, "colour", "Covers and app icons", listOf("true" to "Colour", "false" to "Grey"), { "${it.colour}" }) { copy(colour = it.toBoolean()) },
    toggle(COLOURS, "artTint", "Tint from the cover of the song", { it.artTint }) { copy(artTint = it) },
    number(TEXT, "textSize", "Text size", listOf(90 to "Small", 100 to "Normal", 112 to "Large", 125 to "Larger", 150 to "Largest"), { it.textSize }) { copy(textSize = it) },
    choice(TEXT, "font", "Font", Face.entries, { it.title }, { it.font }) { copy(font = it) },
    number(CARDS, "corners", "Corners", listOf(4 to "Square", 16 to "Round", 28 to "Rounder"), { it.corners }) { copy(corners = it) },
    choice(CARDS, "edges", "Card edges", Edges.entries, { it.title }, { it.edges }) { copy(edges = it) },
    number(CARDS, "opacity", "Card", listOf(0 to "Invisible", 45 to "Clear", 75 to "Slightly clear", 100 to "Solid"), { it.opacity }) { copy(opacity = it) },
    number(CARDS, "gap", "Space between widgets", listOf(0 to "None", 4 to "Tight", 10 to "Normal", 16 to "Wide", 24 to "Widest"), { it.gap }) { copy(gap = it) },
    number(CARDS, "inner", "Space inside widgets", listOf(6 to "Tight", 16 to "Normal", 24 to "Wide"), { it.inner }) { copy(inner = it) },
    number(CARDS, "margin", "Space around the page", listOf(0 to "None", 14 to "Normal", 28 to "Wide"), { it.margin }) { copy(margin = it) },
    toggle(PICTURE, "wallpaperPhotos", "Photos from the PC", { it.wallpaperPhotos }) { copy(wallpaperPhotos = it) },
    number(PICTURE, "wallpaperDim", "Darken the picture", listOf(0 to "Not at all", 25 to "A little", 45 to "Normal", 65 to "A lot", 80 to "Most"), { it.wallpaperDim }) { copy(wallpaperDim = it) }.onlyFor("wallpaper!=", "wallpaperPhotos=true"),
    number(PICTURE, "wallpaperBlur", "Blur", listOf(0 to "None", 4 to "Soft", 10 to "Strong", 20 to "Very strong"), { it.wallpaperBlur }) { copy(wallpaperBlur = it) }.onlyFor("wallpaper!=", "wallpaperPhotos=true"),
    setting(PICTURE, "wallpaperPlace", "Part of the picture", listOf("centre" to "Middle", "top" to "Top", "bottom" to "Bottom", "left" to "Left", "right" to "Right"), { it.wallpaperPlace }) { copy(wallpaperPlace = it) }.onlyFor("wallpaper!=", "wallpaperPhotos=true"),
    number(PICTURE, "wallpaperZoom", "Zoom", listOf(100 to "Fill", 125 to "125%", 160 to "160%", 220 to "220%"), { it.wallpaperZoom }) { copy(wallpaperZoom = it) }.onlyFor("wallpaper!=", "wallpaperPhotos=true"),
    choice(DOCK, "side", "Dock at", Side.entries, { it.title }, { it.side }) { copy(side = it) },
    choice(DOCK, "dock", "Pages as", Dock.entries, { it.title }, { it.dock }) { copy(dock = it) }.onlyFor("side!=HIDDEN"),
    choice(DOCK, "connection", "Cable or Wi-Fi", Connection.entries, { it.title }, { it.connection }) { copy(connection = it) }.onlyFor("side!=HIDDEN"),
    toggle(TURNING, "loop", "After the last page, start at the first", { it.loop }) { copy(loop = it) },
    number(TURNING, "homeAfter", "Return to the home page", listOf(0 to "Never", 30 to "After 30 s", 90 to "After 90 s", 300 to "After 5 min"), { it.homeAfter }) { copy(homeAfter = it) },
    number(TURNING, "turnEvery", "Turn pages by themselves", listOf(0 to "Off", 10 to "Every 10 s", 30 to "Every 30 s", 60 to "Every minute"), { it.turnEvery }) { copy(turnEvery = it) },
    number(TURNING, "turnPause", "Pause after a touch", listOf(15 to "15 s", 30 to "30 s", 120 to "2 min"), { it.turnPause }) { copy(turnPause = it) }.onlyFor("turnEvery!=0"),
    toggle(LAYOUT, "locked", "Lock the layout", { it.locked }) { copy(locked = it) },
    setting(REST, "aod", "Show", listOf("true" to "Always-on display", "false" to "The page, dimmed"), { "${it.aod}" }) { copy(aod = it.toBoolean()) },
    number(REST, "dimAfter", "Dim after", listOf(-10 to "10 s", -30 to "30 s", 1 to "1 min", 5 to "5 min", 15 to "15 min", 0 to "Never"), { it.dimAfter }) { copy(dimAfter = it) },
    number(REST, "dimTo", "Brightness when dimmed", listOf(1 to "1%", 8 to "8%", 25 to "25%"), { it.dimTo }) { copy(dimTo = it) },
    number(REST, "offAfter", "Screen off after", listOf(5 to "5 min", 10 to "10 min", 30 to "30 min", 60 to "1 hour", 0 to "Never"), { it.offAfter }) { copy(offAfter = it) },
    number(REST, "aodSize", "Size of the clock", listOf(70 to "Small", 100 to "Normal", 130 to "Large"), { it.aodSize }) { copy(aodSize = it) }.onlyFor("aod=true"),
    toggle(REST, "aodMusic", "Music", { it.aodMusic }) { copy(aodMusic = it) }.togetherAs("With the clock").onlyFor("aod=true"),
    toggle(REST, "aodWeather", "Weather", { it.aodWeather }) { copy(aodWeather = it) }.togetherAs("With the clock").onlyFor("aod=true"),
    toggle(REST, "aodEvents", "Next event", { it.aodEvents }) { copy(aodEvents = it) }.togetherAs("With the clock").onlyFor("aod=true"),
    toggle(REST, "aodAgents", "Agents that wait", { it.aodAgents }) { copy(aodAgents = it) }.togetherAs("With the clock").onlyFor("aod=true"),
    toggle(REST, "aodBatteries", "Low batteries", { it.aodBatteries }) { copy(aodBatteries = it) }.togetherAs("With the clock").onlyFor("aod=true"),
    toggle(REST, "aodPhotos", "Photos behind it", { it.aodPhotos }) { copy(aodPhotos = it) }.togetherAs("With the clock").onlyFor("aod=true"),
    toggle(NIGHT, "nightAt", "At set times", { it.nightAt }) { copy(nightAt = it) },
    words(NIGHT, "nightFrom", "From", "23:00", { it.nightFrom }, Way.TIME) { copy(nightFrom = it.trim()) }.onlyFor("nightAt=true"),
    words(NIGHT, "nightTo", "Until", "07:00", { it.nightTo }, Way.TIME) { copy(nightTo = it.trim()) }.onlyFor("nightAt=true"),
    toggle(NIGHT, "nightDark", "When the room is dark", { it.nightDark }) { copy(nightDark = it) },
    number(NIGHT, "nightAway", "When the PC is unreachable", listOf(0 to "Never", 1 to "After 1 min", 5 to "After 5 min", 30 to "After 30 min"), { it.nightAway }) { copy(nightAway = it) },
    choice(NIGHT, "nightInk", "Clock colour", NightInk.entries, { it.title }, { it.nightInk }) { copy(nightInk = it) }.onlyFor("nightAt=true", "nightDark=true", "nightAway!=0"),
    number(NIGHT, "nightBrightness", "Night brightness", listOf(1 to "Lowest", 4 to "Low", 12 to "Medium"), { it.nightBrightness }) { copy(nightBrightness = it) }.onlyFor("nightAt=true", "nightDark=true", "nightAway!=0"),
    toggle(NIGHT, "nightNear", "A hand near the device wakes it", { it.nightNear }) { copy(nightNear = it) }.onlyFor("nightAt=true", "nightDark=true", "nightAway!=0"),
    toggle(POWER, "autoBrightness", "Brightness follows the room", { it.autoBrightness }) { copy(autoBrightness = it) },
    choice(POWER, "screenOff", "Screen off when the PC", ScreenOff.entries, { it.title }, { it.screenOff }) { copy(screenOff = it) },
    choice(POWER, "awake", "Keep the screen on", Awake.entries, { it.title }, { it.awake }) { copy(awake = it) },
    number(POWER, "lowBattery", "Warn when a battery is at or below", listOf(10 to "10%", 20 to "20%", 30 to "30%"), { it.lowBattery }) { copy(lowBattery = it) },
    toggle(POWER, "chargeCare", "Battery care while plugged in", { it.chargeCare }) { copy(chargeCare = it) },
    number(POWER, "chargeLow", "Charge again at", listOf(20 to "20%", 30 to "30%", 40 to "40%", 50 to "50%", 60 to "60%"), { it.chargeLow }) { copy(chargeLow = it) }.onlyFor("chargeCare=true"),
    number(POWER, "chargeHigh", "Stop charging at", listOf(70 to "70%", 80 to "80%", 90 to "90%"), { it.chargeHigh }) { copy(chargeHigh = it) }.onlyFor("chargeCare=true"),
    choice(RESULTS, "results", "Show results", Results.entries, { it.title }, { it.results }) { copy(results = it) },
    number(RESULTS, "resultSeconds", "Keep them on this device for", listOf(2 to "2 s", 3 to "3 s", 6 to "6 s", 10 to "10 s"), { it.resultSeconds }) { copy(resultSeconds = it) },
    toggle(RESULTS, "vibrate", "Vibrate on touch", { it.vibrate }) { copy(vibrate = it) },
    toggle(RESULTS, "resultSound", "Sound when done or failed", { it.resultSound }) { copy(resultSound = it) },
    choice(RESULTS, "toneDone", "Sound when done", Tone.entries, { it.title }, { it.toneDone }) { copy(toneDone = it) }.onlyFor("resultSound=true"),
    choice(RESULTS, "toneFailed", "Sound when failed", Tone.entries, { it.title }, { it.toneFailed }) { copy(toneFailed = it) }.onlyFor("resultSound=true"),
    toggle(NEWS, "agentBanner", "Answer agents from any page", { it.agentBanner }) { copy(agentBanner = it) },
    choice(NEWS, "toneApproval", "Sound when an agent asks", Tone.entries, { it.title }, { it.toneApproval }) { copy(toneApproval = it) },
    choice(NEWS, "toneMessage", "Sound when a message comes", Tone.entries, { it.title }, { it.toneMessage }) { copy(toneMessage = it) },
    choice(NEWS, "toneTimer", "Sound when a timer ends", Tone.entries - Tone.OFF, { it.title }, { it.toneTimer }) { copy(toneTimer = it) },
    number(NEWS, "volume", "Sound volume", listOf(30 to "Quiet", 70 to "Normal", 100 to "Loud"), { it.volume }) { copy(volume = it) },
    choice(NEWS, "buzz", "Vibrate when an agent asks or a message comes", Buzz.entries, { it.title }, { it.buzz }) { copy(buzz = it) },
    choice(BRIDGE, "noticeAlert", "When the PC gets a notification", NoticeAlert.entries, { it.title }, { it.noticeAlert }) { copy(noticeAlert = it) },
    toggle(BRIDGE, "tabletNotices", "This device's notifications on the PC", { it.tabletNotices }) { copy(tabletNotices = it) },
    toggle(BRIDGE, "tabletCodes", "Copy login codes in them to the PC", { it.tabletCodes }) { copy(tabletCodes = it) }.onlyFor("tabletNotices=true"),
    toggle(BRIDGE, "clipFromPc", "What the PC copies is also on this device", { it.clipFromPc }) { copy(clipFromPc = it) },
    toggle(BRIDGE, "clipToPc", "What this device copies in Slate is also on the PC", { it.clipToPc }) { copy(clipToPc = it) },
    toggle(HERE, "startOnBoot", "Open Slate when the device starts", { it.startOnBoot }) { copy(startOnBoot = it) },
    setting(HERE, "language", "Language", listOf("auto" to "As the device") + Languages.all, { it.language }) { copy(language = it) },
    toggle(RARE_PAGES, "swipes", "Swipe sideways to turn the page", { it.swipes }) { copy(swipes = it) },
    toggle(RARE_PAGES, "volumeTurns", "Volume keys turn the page", { it.volumeTurns }) { copy(volumeTurns = it) },
    choice(RARE_PAGES, "motion", "Page animation", Motion.entries, { it.title }, { it.motion }) { copy(motion = it) },
    choice(RARE_PAGES, "longText", "Text that does not fit", LongText.entries, { it.title }, { it.longText }) { copy(longText = it) },
    number(RARE_RULES, "switchCountdown", "Before it turns", listOf(0 to "Turn at once", 3 to "Wait 3 s", 5 to "Wait 5 s", 10 to "Wait 10 s"), { it.switchCountdown }) { copy(switchCountdown = it) },
    number(RARE_RULES, "switchGap", "Between two turns", listOf(0 to "No limit", 10 to "At least 10 s", 30 to "At least 30 s", 60 to "At least 1 min"), { it.switchGap }) { copy(switchGap = it) },
    number(RARE_RULES, "ruleHold", "It keeps its page", listOf(0 to "While it holds", 5 to "5 min at most", 15 to "15 min at most", 60 to "1 hour at most"), { it.ruleHold }) { copy(ruleHold = it) },
    choice(RARE_SCREEN, "orientation", "Screen direction", Hold.entries, { it.title }, { it.orientation }) { copy(orientation = it) },
    toggle(RARE_SCREEN, "fullScreen", "Hide Android's bars", { it.fullScreen }) { copy(fullScreen = it) },
    number(RARE_SCREEN, "shift", "Move the picture against burn-in", listOf(0 to "Off", 2 to "2 px", 4 to "4 px", 8 to "8 px"), { it.shift }) { copy(shift = it) },
    choice(RARE_SCREEN, "pace", "Updates from the PC", Pace.entries, { it.title }, { it.pace }) { copy(pace = it) },
    toggle(RARE_SCREEN, "confirmRisky", "Hold keys such as Shut down to run them", { it.confirmRisky }) { copy(confirmRisky = it) },
    choice(RARE_UNITS, "hours", "Hours", Hours.entries, { it.title }, { it.units.hours }) { copy(units = units.copy(hours = it)) },
    choice(RARE_UNITS, "week", "Week starts on", WeekStart.entries, { it.title }, { it.units.week }) { copy(units = units.copy(week = it)) },
    choice(RARE_UNITS, "degrees", "Temperature", Degrees.entries, { it.title }, { it.units.degrees }) { copy(units = units.copy(degrees = it)) },
    choice(RARE_UNITS, "wind", "Wind", Wind.entries, { it.title }, { it.units.wind }) { copy(units = units.copy(wind = it)) },
    choice(RARE_UNITS, "rain", "Rain and volume", Rain.entries, { it.title }, { it.units.rain }) { copy(units = units.copy(rain = it)) },
    choice(RARE_UNITS, "network", "Network speed", Traffic.entries, { it.title }, { it.units.network }) { copy(units = units.copy(network = it)) },
    choice(RARE_UNITS, "pressure", "Pressure", Pressure.entries, { it.title }, { it.units.pressure }) { copy(units = units.copy(pressure = it)) },
)

private fun style(edges: Edges, corners: Int, opacity: Int, gap: Int, margin: Int) =
    mapOf("edges" to edges.name, "corners" to "$corners", "opacity" to "$opacity", "inner" to "16", "gap" to "$gap", "margin" to "$margin")

val STYLES = listOf(
    "Rounded" to style(Edges.BORDER, 28, 100, 10, 14),
    "Flat" to style(Edges.NONE, 16, 100, 10, 14),
    "Content only" to style(Edges.NONE, 4, 0, 10, 14),
    "Seamless" to style(Edges.BORDER, 4, 100, 0, 0),
)

private val looks = setOf("font", "accent", "edges", "corners", "inner", "opacity", "textSize", "gap", "margin", "wallpaper", "wallpaperDim", "wallpaperBlur", "homeAfter")

val PAGE_LOOKS get() = settings.filter { it.key in looks }

fun Preferences.over(look: Map<String, String>): Preferences = look.entries.fold(this) { known, (key, value) ->
    when {
        key == "wallpaper" -> known.copy(wallpaper = value)
        key !in looks || value.isEmpty() -> known
        else -> settings.first { it.key == key }.takeIf { it.accepts(value) }?.write?.invoke(known, value) ?: known
    }
}
