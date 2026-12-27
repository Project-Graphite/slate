package com.projectgraphite.slate.board

import kotlin.math.abs

enum class Way { SWITCH, STEPS, PICK, PLACE, THEME, ACCENT, TIME, WORDS, CHIP, STYLE, FONT, SIDE, DOCK, TURN, DEVICES, HOLD, LEVEL, SOUND, KEPT }

class Part(val area: String, val title: String)

data class Setting(
    val part: Part,
    val key: String,
    val title: String,
    val choices: List<Pair<String, String>>,
    val way: Way,
    val typed: String? = null,
    val only: List<String> = emptyList(),
    val sets: Map<String, Map<String, String>> = emptyMap(),
    val read: (Preferences) -> String,
    val write: Preferences.(String) -> Preferences,
) {
    fun accepts(value: String) = typed != null || choices.any { it.first == value }

    fun matters(preferences: Preferences): Boolean = (way != Way.KEPT || read(preferences) != choices.first().first) && (only.isEmpty() || only.any { wish ->
        val key = wish.substringBefore('=').removeSuffix("!")
        val asked = settings.firstOrNull { it.key == key }
        val now = if (key == "wallpaper") preferences.wallpaper else asked?.read(preferences)
        asked?.matters(preferences) != false && (now == wish.substringAfter('=')) != ("!=" in wish)
    })

    fun said(preferences: Preferences) = read(preferences).let { now -> choices.firstOrNull { it.first == now }?.second ?: OWN_MIX }
}

const val OWN_MIX = "Your own mix"

private class Piece(val read: (Preferences) -> String, val write: Preferences.(String) -> Preferences?)

private fun amount(read: (Preferences) -> Int, write: Preferences.(Int) -> Preferences) = Piece({ "${read(it)}" }) { said -> said.toIntOrNull()?.let { write(it) } }

private fun flag(read: (Preferences) -> Boolean, write: Preferences.(Boolean) -> Preferences) = Piece({ "${read(it)}" }) { said -> said.toBooleanStrictOrNull()?.let { write(it) } }

private inline fun <reified T : Enum<T>> one(crossinline read: (Preferences) -> T, crossinline write: Preferences.(T) -> Preferences) =
    Piece({ read(it).name }) { said -> enumValues<T>().firstOrNull { it.name == said }?.let { write(it) } }

private val looksOfCards = mapOf(
    "edges" to one({ it.edges }) { copy(edges = it) },
    "corners" to amount({ it.corners }) { copy(corners = it) },
    "opacity" to amount({ it.opacity }) { copy(opacity = it) },
    "inner" to amount({ it.inner }) { copy(inner = it) },
    "gap" to amount({ it.gap }) { copy(gap = it) },
    "margin" to amount({ it.margin }) { copy(margin = it) },
)

private val looksOfPictures = mapOf(
    "wallpaperDim" to amount({ it.wallpaperDim }) { copy(wallpaperDim = it) },
    "wallpaperBlur" to amount({ it.wallpaperBlur }) { copy(wallpaperBlur = it) },
)

private val pieces = looksOfCards + looksOfPictures + mapOf(
    "colour" to flag({ it.colour }) { copy(colour = it) },
    "artTint" to flag({ it.artTint }) { copy(artTint = it) },
    "swipes" to flag({ it.swipes }) { copy(swipes = it) },
    "motion" to one({ it.motion }) { copy(motion = it) },
    "vibrate" to flag({ it.vibrate }) { copy(vibrate = it) },
    "buzz" to one({ it.buzz }) { copy(buzz = it) },
    "toneAsking" to one({ it.toneAsking }) { copy(toneAsking = it) },
    "toneMessage" to one({ it.toneMessage }) { copy(toneMessage = it) },
    "degrees" to one({ it.units.degrees }) { copy(units = units.copy(degrees = it)) },
    "wind" to one({ it.units.wind }) { copy(units = units.copy(wind = it)) },
    "rain" to one({ it.units.rain }) { copy(units = units.copy(rain = it)) },
    "pressure" to one({ it.units.pressure }) { copy(units = units.copy(pressure = it)) },
)

private fun setting(part: Part, key: String, title: String, choices: List<Pair<String, String>>, read: (Preferences) -> String, way: Way = Way.PICK, write: Preferences.(String) -> Preferences) =
    Setting(part, key, title, choices, way, read = read, write = write)

private fun toggle(part: Part, key: String, title: String, read: (Preferences) -> Boolean, way: Way = Way.SWITCH, write: Preferences.(Boolean) -> Preferences) =
    setting(part, key, title, listOf("true" to "On", "false" to "Off"), { "${read(it)}" }, way) { write(it.toBoolean()) }

private fun number(part: Part, key: String, title: String, choices: List<Pair<Int, String>>, read: (Preferences) -> Int, way: Way = Way.STEPS, write: Preferences.(Int) -> Preferences) =
    setting(part, key, title, choices.map { (value, name) -> "$value" to name }, { "${nearest(choices.map(Pair<Int, String>::first), read(it))}" }, way) { write(it.toInt()) }

fun nearest(steps: List<Int>, value: Int) = steps.filter { (it == 0) == (value == 0) }.minByOrNull { abs(it - value) } ?: value

private fun <T : Enum<T>> choice(part: Part, key: String, title: String, all: List<T>, name: (T) -> String, read: (Preferences) -> T, way: Way = Way.PICK, write: Preferences.(T) -> Preferences) =
    setting(part, key, title, all.map { it.name to name(it) }, { read(it).name }, way) { chosen -> write(all.first { it.name == chosen }) }

private fun words(part: Part, key: String, title: String, hint: String, read: (Preferences) -> String, way: Way = Way.WORDS, write: Preferences.(String) -> Preferences) =
    Setting(part, key, title, emptyList(), way, hint, read = read, write = write)

private class Mix(val id: String, val title: String, vararg val sets: Pair<String, Any>)

private fun mixed(part: Part, key: String, title: String, way: Way, vararg all: Mix): Setting {
    val sets = all.associate { mix -> mix.id to mix.sets.associate { (piece, value) -> piece to "$value" } }
    return Setting(
        part, key, title, all.map { it.id to it.title }, way, sets = sets,
        read = { preferences -> sets.entries.firstOrNull { (_, wanted) -> wanted.all { (piece, value) -> pieces.getValue(piece).read(preferences) == value } }?.key.orEmpty() },
        write = { chosen -> sets.getValue(chosen).entries.fold(this) { known, (piece, value) -> pieces.getValue(piece).write(known, value) ?: known } },
    )
}

private fun Setting.onlyFor(vararg wishes: String) = copy(only = wishes.toList())

const val LOOKS = "Look"
const val PAGES = "Dock and pages"
const val REST = "When nobody touches it"
const val SOUNDS = "Messages and sound"
const val DEVICE = "This device"

val COLOURS = Part(LOOKS, "Colours")
val CARDS = Part(LOOKS, "Cards")
val TEXT = Part(LOOKS, "Text")
val PICTURE = Part(LOOKS, "Picture behind the page")
val DOCK = Part(PAGES, "Dock")
val MOMENTS = Part(PAGES, "By themselves")
val TURNING = Part(PAGES, "Turning pages")
val FLOW = Part(REST, "What happens, and when")
val AOD = Part(REST, "Always-on display")
val NIGHT = Part(REST, "Night clock")
val SHOWN = Part(SOUNDS, "Where they show")
val HEARD = Part(SOUNDS, "What you hear and feel")
val SCREEN = Part(DEVICE, "Screen")
val LOCKS = Part(DEVICE, "Locks")
val UNITS = Part(DEVICE, "Units")
val KEPT = Part(DEVICE, "Kept from an earlier version")

private val background = setting(
    COLOURS, "black", "Background",
    listOf("true" to "Black", "false" to "Graphite", "light" to "Light", "contrast" to "High contrast", "eink" to "E-ink", "glass" to "Glass", "terminal" to "Terminal", "soft" to "Soft", "deep" to "Deep"),
    { if (it.theme == Theme.DARK) "${it.black}" else it.theme.name.lowercase() },
    Way.THEME,
) { chosen ->
    if (chosen == "true" || chosen == "false") copy(theme = Theme.DARK, black = chosen.toBoolean())
    else copy(theme = Theme.valueOf(chosen.uppercase()))
}

private fun cards(id: String, title: String, edges: Edges, corners: Int, opacity: Int = 100, inner: Int = 16, gap: Int = 10, margin: Int = 14) =
    Mix(id, title, "edges" to edges, "corners" to corners, "opacity" to opacity, "inner" to inner, "gap" to gap, "margin" to margin)

private fun tones(title: String, tone: Tone) = Mix(tone.name, title, "toneAsking" to tone, "toneMessage" to tone)

private fun measures(id: String, title: String, degrees: Degrees, wind: Wind, rain: Rain, pressure: Pressure) =
    Mix(id, title, "degrees" to degrees, "wind" to wind, "rain" to rain, "pressure" to pressure)

val settings: List<Setting> = listOf(
    background,
    choice(COLOURS, "accent", "Colour of what is on", Accent.entries, { it.title }, { it.accent }, Way.ACCENT) { copy(accent = it) },
    words(COLOURS, "ownAccent", "Your own colour", "A colour such as #2dd4bf", { it.ownAccent }) { copy(ownAccent = it.trim()) }.onlyFor("accent=OWN"),
    mixed(
        COLOURS, "covers", "Covers and app icons", Way.PICK,
        Mix("grey", "Grey", "colour" to false, "artTint" to false),
        Mix("colour", "Colour", "colour" to true, "artTint" to false),
        Mix("page", "Colour, and the page too", "colour" to true, "artTint" to true),
    ),
    mixed(
        CARDS, "cards", "Cards", Way.STYLE,
        cards("flat", "Flat", Edges.NONE, 16),
        cards("rounded", "Rounded", Edges.BORDER, 28),
        cards("compact", "Compact", Edges.NONE, 4, inner = 6, gap = 4, margin = 0),
        cards("airy", "Airy", Edges.SHADOW, 28, inner = 24, gap = 16, margin = 28),
        cards("clear", "See-through", Edges.BORDER, 16, opacity = 45),
        cards("bare", "Content only", Edges.NONE, 4, opacity = 0),
        cards("seamless", "Seamless", Edges.BORDER, 4, gap = 0, margin = 0),
    ),
    choice(TEXT, "font", "Font", Face.entries, { it.title }, { it.font }, Way.FONT) { copy(font = it) },
    number(TEXT, "textSize", "Text size", listOf(90 to "Small", 100 to "Normal", 112 to "Large", 125 to "Larger", 150 to "Largest"), { it.textSize }) { copy(textSize = it) },
    toggle(PICTURE, "wallpaperPhotos", "Photos from the PC, in turn", { it.wallpaperPhotos }) { copy(wallpaperPhotos = it) },
    mixed(
        PICTURE, "picture", "How strong it shows", Way.PICK,
        Mix("clear", "Clear", "wallpaperDim" to 25, "wallpaperBlur" to 0),
        Mix("normal", "Normal", "wallpaperDim" to 45, "wallpaperBlur" to 0),
        Mix("soft", "Soft", "wallpaperDim" to 45, "wallpaperBlur" to 10),
        Mix("quiet", "Quiet", "wallpaperDim" to 80, "wallpaperBlur" to 10),
    ).onlyFor("wallpaper!=", "wallpaperPhotos=true"),
    choice(DOCK, "side", "Where the dock sits", Side.entries, { it.title }, { it.side }, Way.SIDE) { copy(side = it) },
    choice(DOCK, "dock", "Pages in the dock", Dock.entries, { it.title }, { it.dock }, Way.DOCK) { copy(dock = it) }.onlyFor("side!=HIDDEN"),
    number(DOCK, "dockAway", "Hides after 5 seconds", listOf(5 to "On", 0 to "Off"), { it.dockAway }, Way.SWITCH) { copy(dockAway = it) }.onlyFor("side!=HIDDEN"),
    toggle(MOMENTS, "moments", "Buttons for the moment", { it.moments }) { copy(moments = it) },
    toggle(MOMENTS, "gamePage", "A page for each game", { it.gamePage }) { copy(gamePage = it) },
    mixed(
        TURNING, "turning", "Turning pages", Way.TURN,
        Mix("slide", "Slide", "swipes" to true, "motion" to Motion.SLIDE),
        Mix("fade", "Fade", "swipes" to true, "motion" to Motion.FADE),
        Mix("zoom", "Zoom", "swipes" to true, "motion" to Motion.ZOOM),
        Mix("none", "At once", "swipes" to true, "motion" to Motion.NONE),
        Mix("dock", "Dock only", "swipes" to false),
    ),
    number(FLOW, "homeAfter", "Back to the home page", listOf(30 to "After 30 s", 90 to "After 90 s", 300 to "After 5 min", 0 to "Never"), { it.homeAfter }) { copy(homeAfter = it) },
    number(FLOW, "dimAfter", "Starts to rest", listOf(-10 to "10 s", -30 to "30 s", 1 to "1 min", 5 to "5 min", 15 to "15 min", 0 to "Never"), { it.dimAfter }) { copy(dimAfter = it) },
    number(FLOW, "offAfter", "The screen goes off", listOf(5 to "5 min", 10 to "10 min", 30 to "30 min", 60 to "1 hour", 0 to "Never"), { it.offAfter }) { copy(offAfter = it) },
    choice(FLOW, "screenOff", "Off with the PC", ScreenOff.entries, { it.title }, { it.screenOff }) { copy(screenOff = it) },
    setting(AOD, "aod", "While it rests", listOf("true" to "Always-on display", "false" to "The page, dimmed"), { "${it.aod}" }) { copy(aod = it.toBoolean()) },
    choice(AOD, "aodPicture", "Behind the clock", AodPicture.entries, { it.title }, { it.aodPicture }) { copy(aodPicture = it) }.onlyFor("aod=true"),
    setting(AOD, "aodClock", "On the picture", listOf("true" to "Clock and the rest", "false" to "Nothing"), { "${it.aodClock}" }) { copy(aodClock = it.toBoolean()) }.onlyFor("aodPicture!=NONE"),
    toggle(AOD, "restBars", "Moving sound bars", { it.restBars }) { copy(restBars = it) }.onlyFor("aod=true"),
    toggle(AOD, "aodMusic", "Music", { it.aodMusic }, Way.CHIP) { copy(aodMusic = it) }.onlyFor("aodPicture=NONE", "aodClock=true"),
    toggle(AOD, "aodWeather", "Weather", { it.aodWeather }, Way.CHIP) { copy(aodWeather = it) }.onlyFor("aodPicture=NONE", "aodClock=true"),
    toggle(AOD, "aodEvents", "Next event", { it.aodEvents }, Way.CHIP) { copy(aodEvents = it) }.onlyFor("aodPicture=NONE", "aodClock=true"),
    toggle(AOD, "aodBatteries", "Low batteries", { it.aodBatteries }, Way.CHIP) { copy(aodBatteries = it) }.onlyFor("aodPicture=NONE", "aodClock=true"),
    number(AOD, "dimTo", "Brightness", listOf(1 to "1%", 8 to "8%", 25 to "25%"), { it.dimTo }) { copy(dimTo = it) },
    toggle(NIGHT, "nightAt", "At set times", { it.nightAt }, Way.CHIP) { copy(nightAt = it) },
    toggle(NIGHT, "nightDark", "When the room is dark", { it.nightDark }, Way.CHIP) { copy(nightDark = it) },
    number(NIGHT, "nightAway", "When the PC is away", listOf(5 to "On", 0 to "Off"), { it.nightAway }, Way.CHIP) { copy(nightAway = it) },
    words(NIGHT, "nightFrom", "From", "23:00", { it.nightFrom }, Way.TIME) { copy(nightFrom = it.trim()) }.onlyFor("nightAt=true"),
    words(NIGHT, "nightTo", "Until", "07:00", { it.nightTo }, Way.TIME) { copy(nightTo = it.trim()) }.onlyFor("nightAt=true"),
    choice(SHOWN, "noticePlace", "On this device", CardPlace.entries, { it.title }, { it.noticePlace }, Way.PLACE) { copy(noticePlace = it) },
    choice(SHOWN, "results", "Say when something worked", Results.entries, { it.title }, { it.results }, Way.DEVICES) { copy(results = it) },
    mixed(
        HEARD, "sound", "A message comes, or a mod asks", Way.SOUND,
        tones("Silent", Tone.OFF), *(Tone.entries - Tone.OFF).map { tones(it.title, it) }.toTypedArray(),
    ),
    choice(HEARD, "toneTimer", "A timer ends", Tone.entries - Tone.OFF, { it.title }, { it.toneTimer }, Way.SOUND) { copy(toneTimer = it) },
    number(HEARD, "volume", "How loud", listOf(30 to "Quiet", 70 to "Normal", 100 to "Loud"), { it.volume }, Way.LEVEL) { copy(volume = it) },
    mixed(
        HEARD, "vibration", "Vibration", Way.PICK,
        Mix("off", "Off", "vibrate" to false, "buzz" to Buzz.OFF),
        Mix("touch", "On touch", "vibrate" to true, "buzz" to Buzz.OFF),
        Mix("all", "On touch and for messages", "vibrate" to true, "buzz" to Buzz.SHORT),
    ),
    choice(SCREEN, "orientation", "Direction", Hold.entries, { it.title }, { it.orientation }, Way.HOLD) { copy(orientation = it) },
    choice(SCREEN, "awake", "Stays on", Awake.entries, { it.title }, { it.awake }) { copy(awake = it) },
    toggle(SCREEN, "autoBrightness", "Brightness follows the room", { it.autoBrightness }) { copy(autoBrightness = it) },
    toggle(SCREEN, "startOnBoot", "Slate opens when the device starts", { it.startOnBoot }) { copy(startOnBoot = it) },
    toggle(LOCKS, "locked", "Lock the pages against changes", { it.locked }) { copy(locked = it) },
    mixed(
        UNITS, "measures", "Weather in", Way.PICK,
        measures("region", "Your region", Degrees.AUTO, Wind.AUTO, Rain.AUTO, Pressure.AUTO),
        measures("metric", "°C, km/h", Degrees.CELSIUS, Wind.KMH, Rain.MM, Pressure.HPA),
        measures("metres", "°C, m/s", Degrees.CELSIUS, Wind.MS, Rain.MM, Pressure.HPA),
        measures("british", "°C, mph", Degrees.CELSIUS, Wind.MPH, Rain.MM, Pressure.HPA),
        measures("american", "°F, mph", Degrees.FAHRENHEIT, Wind.MPH, Rain.INCH, Pressure.INHG),
    ),
    choice(UNITS, "hours", "Clock", Hours.entries, { it.title }, { it.units.hours }) { copy(units = units.copy(hours = it)) },
    choice(KEPT, "longText", "Text that does not fit", LongText.entries, { it.title }, { it.longText }, Way.KEPT) { copy(longText = it) },
    choice(KEPT, "connection", "Cable or Wi-Fi in the dock", Connection.entries, { it.title }, { it.connection }, Way.KEPT) { copy(connection = it) },
    toggle(KEPT, "fullScreen", "Hide Android's bars", { it.fullScreen }, Way.KEPT) { copy(fullScreen = it) },
    toggle(KEPT, "confirmRisky", "Hold keys such as Shut down to run them", { it.confirmRisky }, Way.KEPT) { copy(confirmRisky = it) },
    number(KEPT, "shift", "Move the picture against burn-in", listOf(2 to "On", 0 to "Off", 4 to "4 px", 8 to "8 px"), { it.shift }, Way.KEPT) { copy(shift = it) },
    choice(KEPT, "pace", "Updates from the PC", Pace.entries, { it.title }, { it.pace }, Way.KEPT) { copy(pace = it) },
    choice(KEPT, "week", "Week starts on", WeekStart.entries, { it.title }, { it.units.week }, Way.KEPT) { copy(units = units.copy(week = it)) },
    number(KEPT, "nightBrightness", "Night clock", listOf(1 to "Lowest", 4 to "Low", 12 to "Medium"), { it.nightBrightness }, Way.KEPT) { copy(nightBrightness = it) },
    setting(KEPT, "loop", "After the last page", listOf("false" to "Nothing", "true" to "The first page"), { "${it.loop}" }, Way.KEPT) { copy(loop = it.toBoolean()) },
    setting(KEPT, "resultSound", "Sound when done or failed", listOf("false" to "Off", "true" to "On"), { "${it.resultSound}" }, Way.KEPT) { copy(resultSound = it.toBoolean()) },
)

private val looks = setOf("accent", "cards", "font", "textSize", "picture", "homeAfter")

val PAGE_LOOKS get() = settings.filter { it.key in looks }

fun Preferences.over(look: Map<String, String>): Preferences = look.entries.fold(this) { known, (key, value) ->
    when {
        key == "wallpaper" -> known.copy(wallpaper = value)
        value.isEmpty() -> known
        key in looks -> settings.first { it.key == key }.takeIf { it.accepts(value) }?.write?.invoke(known, value) ?: known
        else -> (looksOfCards + looksOfPictures)[key]?.write?.invoke(known, value) ?: known
    }
}

fun Map<String, String>.looking(setting: Setting, value: String) =
    (this - setting.key - setting.sets.values.flatMap { it.keys }.toSet()).let { if (value.isEmpty()) it else it + (setting.key to value) }

fun Map<String, String>.changes(setting: Setting) = setting.key in this || setting.sets.values.any { sets -> sets.keys.any(::containsKey) }
