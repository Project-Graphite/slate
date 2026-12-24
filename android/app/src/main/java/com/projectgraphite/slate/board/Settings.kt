package com.projectgraphite.slate.board

import com.projectgraphite.slate.link.Languages

class Setting(
    val group: String,
    val key: String,
    val title: String,
    val choices: List<Pair<String, String>>,
    val typed: String? = null,
    val read: (Preferences) -> String,
    val write: Preferences.(String) -> Preferences,
) {
    fun accepts(value: String) = typed != null || choices.any { it.first == value }
}

private fun setting(group: String, key: String, title: String, choices: List<Pair<String, String>>, read: (Preferences) -> String, write: Preferences.(String) -> Preferences) =
    Setting(group, key, title, choices, null, read, write)

private fun toggle(group: String, key: String, title: String, on: String, off: String, read: (Preferences) -> Boolean, write: Preferences.(Boolean) -> Preferences) =
    setting(group, key, title, listOf("true" to on, "false" to off), { "${read(it)}" }) { write(it.toBoolean()) }

private fun number(group: String, key: String, title: String, choices: List<Pair<Int, String>>, read: (Preferences) -> Int, write: Preferences.(Int) -> Preferences) =
    setting(group, key, title, choices.map { (value, name) -> "$value" to name }, { "${read(it)}" }) { write(it.toInt()) }

private fun <T : Enum<T>> choice(group: String, key: String, title: String, all: List<T>, name: (T) -> String, read: (Preferences) -> T, write: Preferences.(T) -> Preferences) =
    setting(group, key, title, all.map { it.name to name(it) }, { read(it).name }) { chosen -> write(all.first { it.name == chosen }) }

private fun words(group: String, key: String, title: String, hint: String, read: (Preferences) -> String, write: Preferences.(String) -> Preferences) =
    Setting(group, key, title, emptyList(), hint, read, write)

private const val LOOKS = "Look"
const val WALLPAPER = "Wallpaper"
const val NIGHT = "Night"
private const val AROUND = "Moving around"
private const val DOCK = "Dock"
const val DONE = "Sounds and results"
private const val REST = "Always-on display"
private const val POWER = "Screen and battery"
private const val BRIDGE = "PC and device"
private const val UNITS = "Units and time"
const val SAFETY = "Safety and start"
val screenGroups = listOf(NIGHT, REST, POWER)
val groupAbout = mapOf(
    LOOKS to "Colours, text and cards",
    WALLPAPER to "The picture behind the page",
    AROUND to "Swiping, turning and screen direction",
    DOCK to "Where the pages are listed",
    DONE to "Results, sounds and vibration",
    BRIDGE to "Copying and notifications",
    UNITS to "Hours, temperature and other units",
    SAFETY to "Locks, PIN and start",
    "Language" to "The language Slate speaks",
)

private val background = setting(
    LOOKS, "black", "Background",
    listOf("true" to "Black", "false" to "Graphite", "light" to "Light", "contrast" to "High contrast", "eink" to "E-ink", "glass" to "Glass", "terminal" to "Terminal", "soft" to "Soft", "deep" to "Deep"),
    { if (it.theme == Theme.DARK) "${it.black}" else it.theme.name.lowercase() },
) { chosen ->
    if (chosen == "true" || chosen == "false") copy(theme = Theme.DARK, black = chosen.toBoolean())
    else copy(theme = Theme.valueOf(chosen.uppercase()))
}

val settings = listOf(
    background,
    choice(LOOKS, "accent", "Colour of what is on", Accent.entries, { it.title }, { it.accent }) { copy(accent = it) },
    words(LOOKS, "ownAccent", "Your own colour", "A colour such as #2dd4bf", { it.ownAccent }) { copy(ownAccent = it.trim()) },
    toggle(LOOKS, "colour", "Covers and app icons", "Colour", "Grey", { it.colour }) { copy(colour = it) },
    number(LOOKS, "textSize", "Text", listOf(90 to "Small", 100 to "Normal", 112 to "Large", 125 to "Larger", 150 to "Largest"), { it.textSize }) { copy(textSize = it) },
    choice(LOOKS, "font", "Font", Face.entries, { it.title }, { it.font }) { copy(font = it) },
    choice(LOOKS, "longText", "Text that does not fit", LongText.entries, { it.title }, { it.longText }) { copy(longText = it) },
    number(LOOKS, "corners", "Corners", listOf(4 to "Square", 16 to "Round", 28 to "Rounder"), { it.corners }) { copy(corners = it) },
    choice(LOOKS, "edges", "Card edges", Edges.entries, { it.title }, { it.edges }) { copy(edges = it) },
    number(LOOKS, "opacity", "Card", listOf(100 to "Solid", 75 to "Slightly clear", 45 to "Clear", 0 to "Invisible"), { it.opacity }) { copy(opacity = it) },
    number(LOOKS, "gap", "Space between widgets", listOf(0 to "None", 4 to "Tight", 10 to "Normal", 16 to "Wide", 24 to "Widest"), { it.gap }) { copy(gap = it) },
    number(LOOKS, "inner", "Space inside widgets", listOf(6 to "Tight", 16 to "Normal", 24 to "Wide"), { it.inner }) { copy(inner = it) },
    number(LOOKS, "margin", "Space around the page", listOf(0 to "None", 14 to "Normal", 28 to "Wide"), { it.margin }) { copy(margin = it) },
    toggle(WALLPAPER, "wallpaperPhotos", "Photos from the PC", "Behind the widgets", "Off", { it.wallpaperPhotos }) { copy(wallpaperPhotos = it) },
    number(WALLPAPER, "wallpaperDim", "Darken the picture", listOf(0 to "Not at all", 25 to "A little", 45 to "Normal", 65 to "A lot", 80 to "Most"), { it.wallpaperDim }) { copy(wallpaperDim = it) },
    number(WALLPAPER, "wallpaperBlur", "Blur", listOf(0 to "None", 4 to "Soft", 10 to "Strong", 20 to "Very strong"), { it.wallpaperBlur }) { copy(wallpaperBlur = it) },
    setting(WALLPAPER, "wallpaperPlace", "Part of the picture", listOf("centre" to "Middle", "top" to "Top", "bottom" to "Bottom", "left" to "Left", "right" to "Right"), { it.wallpaperPlace }) { copy(wallpaperPlace = it) },
    number(WALLPAPER, "wallpaperZoom", "Zoom", listOf(100 to "Fill", 125 to "125%", 160 to "160%", 220 to "220%"), { it.wallpaperZoom }) { copy(wallpaperZoom = it) },
    toggle(WALLPAPER, "artTint", "Tint from the cover of the song", "On", "Off", { it.artTint }) { copy(artTint = it) },
    toggle(NIGHT, "nightAt", "Night clock at set times", "On", "Off", { it.nightAt }) { copy(nightAt = it) },
    words(NIGHT, "nightFrom", "From", "23:00", { it.nightFrom }) { copy(nightFrom = it.trim()) },
    words(NIGHT, "nightTo", "Until", "07:00", { it.nightTo }) { copy(nightTo = it.trim()) },
    toggle(NIGHT, "nightDark", "Night clock when the room is dark", "On", "Off", { it.nightDark }) { copy(nightDark = it) },
    number(NIGHT, "nightAway", "Night clock when the PC is unreachable", listOf(0 to "Never", 1 to "After 1 min", 5 to "After 5 min", 30 to "After 30 min"), { it.nightAway }) { copy(nightAway = it) },
    choice(NIGHT, "nightInk", "Clock colour", NightInk.entries, { it.title }, { it.nightInk }) { copy(nightInk = it) },
    number(NIGHT, "nightBrightness", "Night brightness", listOf(1 to "Lowest", 4 to "Low", 12 to "Medium"), { it.nightBrightness }) { copy(nightBrightness = it) },
    toggle(NIGHT, "nightNear", "A hand near the device wakes it", "On", "Off", { it.nightNear }) { copy(nightNear = it) },
    toggle(NIGHT, "autoBrightness", "Brightness follows the room", "On", "Off", { it.autoBrightness }) { copy(autoBrightness = it) },
    toggle(AROUND, "swipes", "Swipe sideways", "Turns the page", "Does nothing", { it.swipes }) { copy(swipes = it) },
    toggle(AROUND, "loop", "After the last page", "Back to the first", "Stop there", { it.loop }) { copy(loop = it) },
    toggle(AROUND, "volumeTurns", "Volume keys", "Turn the page", "Change the volume", { it.volumeTurns }) { copy(volumeTurns = it) },
    choice(AROUND, "motion", "Page animation", Motion.entries, { it.title }, { it.motion }) { copy(motion = it) },
    number(AROUND, "homeAfter", "Return to the home page", listOf(0 to "Never", 30 to "After 30 s", 90 to "After 90 s", 300 to "After 5 min"), { it.homeAfter }) { copy(homeAfter = it) },
    number(AROUND, "turnEvery", "Turn pages by themselves", listOf(0 to "Off", 10 to "Every 10 s", 30 to "Every 30 s", 60 to "Every minute"), { it.turnEvery }) { copy(turnEvery = it) },
    number(AROUND, "switchCountdown", "Before a rule turns the page", listOf(0 to "Turn at once", 3 to "Wait 3 s", 5 to "Wait 5 s", 10 to "Wait 10 s"), { it.switchCountdown }) { copy(switchCountdown = it) },
    number(AROUND, "switchGap", "Between turns by rules", listOf(0 to "No limit", 10 to "At least 10 s", 30 to "At least 30 s", 60 to "At least 1 min"), { it.switchGap }) { copy(switchGap = it) },
    number(AROUND, "ruleHold", "A rule keeps its page", listOf(0 to "While it holds", 5 to "5 min at most", 15 to "15 min at most", 60 to "1 hour at most"), { it.ruleHold }) { copy(ruleHold = it) },
    number(AROUND, "turnPause", "Pause after a touch", listOf(15 to "15 s", 30 to "30 s", 120 to "2 min"), { it.turnPause }) { copy(turnPause = it) },
    choice(AROUND, "orientation", "Screen direction", Hold.entries, { it.title }, { it.orientation }) { copy(orientation = it) },
    toggle(AROUND, "fullScreen", "Android's bars", "Hidden", "Shown", { it.fullScreen }) { copy(fullScreen = it) },
    choice(DOCK, "dock", "Pages as", Dock.entries, { it.title }, { it.dock }) { copy(dock = it) },
    choice(DOCK, "side", "Dock at", Side.entries, { it.title }, { it.side }) { copy(side = it) },
    choice(DOCK, "connection", "Cable or Wi-Fi", Connection.entries, { it.title }, { it.connection }) { copy(connection = it) },
    choice(DONE, "results", "Say so", Results.entries, { it.title }, { it.results }) { copy(results = it) },
    number(DONE, "resultSeconds", "For", listOf(2 to "2 s", 3 to "3 s", 6 to "6 s", 10 to "10 s"), { it.resultSeconds }) { copy(resultSeconds = it) },
    toggle(DONE, "resultSound", "Sound when done or failed", "On", "Off", { it.resultSound }) { copy(resultSound = it) },
    choice(DONE, "toneDone", "Done", Tone.entries, { it.title }, { it.toneDone }) { copy(toneDone = it) },
    choice(DONE, "toneFailed", "Failed", Tone.entries, { it.title }, { it.toneFailed }) { copy(toneFailed = it) },
    toggle(DONE, "agentBanner", "Answer agents from any page", "On", "Off", { it.agentBanner }) { copy(agentBanner = it) },
    choice(DONE, "toneApproval", "An agent asks", Tone.entries, { it.title }, { it.toneApproval }) { copy(toneApproval = it) },
    choice(DONE, "toneMessage", "A message", Tone.entries, { it.title }, { it.toneMessage }) { copy(toneMessage = it) },
    choice(DONE, "toneTimer", "A timer ends", Tone.entries - Tone.OFF, { it.title }, { it.timerTone }) { copy(toneTimer = it) },
    number(DONE, "volume", "Sound volume", listOf(30 to "Quiet", 70 to "Normal", 100 to "Loud"), { it.volume }) { copy(volume = it) },
    choice(DONE, "buzz", "Vibrate when an agent asks or a message comes", Buzz.entries, { it.title }, { it.buzz }) { copy(buzz = it) },
    toggle(DONE, "vibrate", "Vibrate on touch", "On", "Off", { it.vibrate }) { copy(vibrate = it) },
    choice(UNITS, "hours", "Hours", Hours.entries, { it.title }, { it.units.hours }) { copy(units = units.copy(hours = it)) },
    choice(UNITS, "week", "Week starts on", WeekStart.entries, { it.title }, { it.units.week }) { copy(units = units.copy(week = it)) },
    choice(UNITS, "degrees", "Temperature", Degrees.entries, { it.title }, { it.units.degrees }) { copy(units = units.copy(degrees = it)) },
    choice(UNITS, "wind", "Wind", Wind.entries, { it.title }, { it.units.wind }) { copy(units = units.copy(wind = it)) },
    choice(UNITS, "rain", "Rain and volume", Rain.entries, { it.title }, { it.units.rain }) { copy(units = units.copy(rain = it)) },
    choice(UNITS, "network", "Network speed", Traffic.entries, { it.title }, { it.units.network }) { copy(units = units.copy(network = it)) },
    choice(UNITS, "pressure", "Pressure", Pressure.entries, { it.title }, { it.units.pressure }) { copy(units = units.copy(pressure = it)) },
    toggle(REST, "aod", "When nobody touches it, show", "Always-on display", "The page, dimmed", { it.aod }) { copy(aod = it) },
    number(REST, "dimAfter", "After", listOf(-10 to "10 s", -30 to "30 s", 1 to "1 min", 5 to "5 min", 15 to "15 min", 0 to "Never"), { it.dimAfter }) { copy(dimAfter = it) },
    number(REST, "dimTo", "Brightness then", listOf(1 to "1%", 8 to "8%", 25 to "25%"), { it.dimTo }) { copy(dimTo = it) },
    number(REST, "aodSize", "Clock", listOf(70 to "Small", 100 to "Normal", 130 to "Large"), { it.aodSize }) { copy(aodSize = it) },
    toggle(REST, "aodMusic", "Music", "Show", "Hide", { it.aodMusic }) { copy(aodMusic = it) },
    toggle(REST, "aodWeather", "Weather", "Show", "Hide", { it.aodWeather }) { copy(aodWeather = it) },
    toggle(REST, "aodEvents", "Next event", "Show", "Hide", { it.aodEvents }) { copy(aodEvents = it) },
    toggle(REST, "aodAgents", "Agents that wait", "Show", "Hide", { it.aodAgents }) { copy(aodAgents = it) },
    toggle(REST, "aodPhotos", "Photos behind the clock", "Show", "Hide", { it.aodPhotos }) { copy(aodPhotos = it) },
    toggle(REST, "aodBatteries", "Low batteries", "Show", "Hide", { it.aodBatteries }) { copy(aodBatteries = it) },
    choice(POWER, "awake", "Keep the screen on", Awake.entries, { it.title }, { it.awake }) { copy(awake = it) },
    choice(POWER, "screenOff", "Screen off when the PC", ScreenOff.entries, { it.title }, { it.screenOff }) { copy(screenOff = it) },
    choice(POWER, "pace", "Updates from the PC", Pace.entries, { it.title }, { it.pace }) { copy(pace = it) },
    number(POWER, "shift", "Move the picture against burn-in", listOf(0 to "Off", 2 to "2 px", 4 to "4 px", 8 to "8 px"), { it.shift }) { copy(shift = it) },
    number(POWER, "lowBattery", "Warn when a battery is at or below", listOf(10 to "10%", 20 to "20%", 30 to "30%"), { it.lowBattery }) { copy(lowBattery = it) },
    toggle(POWER, "chargeCare", "Battery care while plugged in", "On", "Off", { it.chargeCare }) { copy(chargeCare = it) },
    number(POWER, "chargeLow", "Charge again at", listOf(20 to "20%", 30 to "30%", 40 to "40%", 50 to "50%", 60 to "60%"), { it.chargeLow }) { copy(chargeLow = it) },
    number(POWER, "chargeHigh", "Stop charging at", listOf(70 to "70%", 80 to "80%", 90 to "90%"), { it.chargeHigh }) { copy(chargeHigh = it) },
    toggle(BRIDGE, "clipFromPc", "What the PC copies", "Also on this device", "Only by button", { it.clipFromPc }) { copy(clipFromPc = it) },
    toggle(BRIDGE, "clipToPc", "What this device copies, while Slate is on screen", "Also on the PC", "Only by button", { it.clipToPc }) { copy(clipToPc = it) },
    choice(BRIDGE, "noticeAlert", "When the PC gets a notification", NoticeAlert.entries, { it.title }, { it.noticeAlert }) { copy(noticeAlert = it) },
    toggle(BRIDGE, "tabletNotices", "This device's notifications on the PC", "On", "Off", { it.tabletNotices }) { copy(tabletNotices = it) },
    toggle(BRIDGE, "tabletCodes", "Login codes in them", "Copy to the PC", "Leave", { it.tabletCodes }) { copy(tabletCodes = it) },
    toggle(SAFETY, "confirmRisky", "Keys such as Shut down", "Hold to run", "Tap to run", { it.confirmRisky }) { copy(confirmRisky = it) },
    toggle(SAFETY, "locked", "Layout", "Locked", "Can be edited", { it.locked }) { copy(locked = it) },
    toggle(SAFETY, "startOnBoot", "Open Slate when the device starts", "On", "Off", { it.startOnBoot }) { copy(startOnBoot = it) },
    setting("Language", "language", "Language", listOf("auto" to "As the device") + Languages.all, { it.language }) { copy(language = it) },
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
