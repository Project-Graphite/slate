package com.projectgraphite.slate.board

class Setting(
    val group: String,
    val key: String,
    val title: String,
    val choices: List<Pair<String, String>>,
    val read: (Preferences) -> String,
    val write: Preferences.(String) -> Preferences,
)

private fun toggle(group: String, key: String, title: String, on: String, off: String, read: (Preferences) -> Boolean, write: Preferences.(Boolean) -> Preferences) =
    Setting(group, key, title, listOf("true" to on, "false" to off), { "${read(it)}" }) { write(it.toBoolean()) }

private fun number(group: String, key: String, title: String, choices: List<Pair<Int, String>>, read: (Preferences) -> Int, write: Preferences.(Int) -> Preferences) =
    Setting(group, key, title, choices.map { (value, name) -> "$value" to name }, { "${read(it)}" }) { write(it.toInt()) }

private fun <T : Enum<T>> choice(group: String, key: String, title: String, all: List<T>, name: (T) -> String, read: (Preferences) -> T, write: Preferences.(T) -> Preferences) =
    Setting(group, key, title, all.map { it.name to name(it) }, { read(it).name }) { chosen -> write(all.first { it.name == chosen }) }

private const val LOOKS = "Look"
private const val DONE = "When an action is done"
private const val REST = "Always-on display"
private const val POWER = "Screen and battery"
private const val BRIDGE = "PC and tablet"
private const val UNITS = "Units and time"

val settings = listOf(
    toggle(LOOKS, "black", "Background", "Black", "Graphite", { it.black }) { copy(black = it) },
    choice(LOOKS, "accent", "Colour of what is on", Accent.entries, { it.title }, { it.accent }) { copy(accent = it) },
    toggle(LOOKS, "colour", "Covers and app icons", "Colour", "Grey", { it.colour }) { copy(colour = it) },
    number(LOOKS, "textSize", "Text", listOf(90 to "Small", 100 to "Normal", 112 to "Large", 125 to "Larger"), { it.textSize }) { copy(textSize = it) },
    choice(LOOKS, "longText", "Text that does not fit", LongText.entries, { it.title }, { it.longText }) { copy(longText = it) },
    number(LOOKS, "gap", "Space between widgets", listOf(4 to "Tight", 10 to "Normal", 16 to "Wide"), { it.gap }) { copy(gap = it) },
    number(LOOKS, "corners", "Corners", listOf(4 to "Square", 16 to "Round", 28 to "Rounder"), { it.corners }) { copy(corners = it) },
    choice("Dock", "dock", "Pages as", Dock.entries, { it.title }, { it.dock }) { copy(dock = it) },
    toggle("Dock", "swipes", "Swipe sideways", "Turns the page", "Does nothing", { it.swipes }) { copy(swipes = it) },
    choice(DONE, "results", "Say so", Results.entries, { it.title }, { it.results }) { copy(results = it) },
    number(DONE, "resultSeconds", "For", listOf(2 to "2 s", 3 to "3 s", 6 to "6 s", 10 to "10 s"), { it.resultSeconds }) { copy(resultSeconds = it) },
    toggle(DONE, "resultSound", "Sound", "On", "Off", { it.resultSound }) { copy(resultSound = it) },
    choice(UNITS, "hours", "Hours", Hours.entries, { it.title }, { it.units.hours }) { copy(units = units.copy(hours = it)) },
    choice(UNITS, "week", "Week starts on", WeekStart.entries, { it.title }, { it.units.week }) { copy(units = units.copy(week = it)) },
    choice(UNITS, "degrees", "Temperature", Degrees.entries, { it.title }, { it.units.degrees }) { copy(units = units.copy(degrees = it)) },
    choice(UNITS, "wind", "Wind", Wind.entries, { it.title }, { it.units.wind }) { copy(units = units.copy(wind = it)) },
    choice(UNITS, "rain", "Rain and volume", Rain.entries, { it.title }, { it.units.rain }) { copy(units = units.copy(rain = it)) },
    choice(UNITS, "pressure", "Pressure", Pressure.entries, { it.title }, { it.units.pressure }) { copy(units = units.copy(pressure = it)) },
    toggle(REST, "aod", "When nobody touches it, show", "Always-on display", "The page, dimmed", { it.aod }) { copy(aod = it) },
    number(REST, "dimAfter", "After", listOf(1 to "1 min", 5 to "5 min", 15 to "15 min", 0 to "Never"), { it.dimAfter }) { copy(dimAfter = it) },
    number(REST, "dimTo", "Brightness then", listOf(1 to "1%", 8 to "8%", 25 to "25%"), { it.dimTo }) { copy(dimTo = it) },
    number(REST, "aodSize", "Clock", listOf(70 to "Small", 100 to "Normal", 130 to "Large"), { it.aodSize }) { copy(aodSize = it) },
    toggle(REST, "aodMusic", "Music", "Show", "Hide", { it.aodMusic }) { copy(aodMusic = it) },
    toggle(REST, "aodWeather", "Weather", "Show", "Hide", { it.aodWeather }) { copy(aodWeather = it) },
    toggle(REST, "aodEvents", "Next event", "Show", "Hide", { it.aodEvents }) { copy(aodEvents = it) },
    toggle(REST, "aodAgents", "Agents that wait", "Show", "Hide", { it.aodAgents }) { copy(aodAgents = it) },
    toggle(REST, "aodBatteries", "Low batteries", "Show", "Hide", { it.aodBatteries }) { copy(aodBatteries = it) },
    choice(POWER, "awake", "Keep the screen on", Awake.entries, { it.title }, { it.awake }) { copy(awake = it) },
    toggle(POWER, "sleepWithPc", "When the PC is locked, asleep or away", "Screen off, back with the PC", "Only dim", { it.sleepWithPc }) { copy(sleepWithPc = it) },
    choice(POWER, "pace", "Updates from the PC", Pace.entries, { it.title }, { it.pace }) { copy(pace = it) },
    number(POWER, "lowBattery", "Warn when a battery is at or below", listOf(10 to "10%", 20 to "20%", 30 to "30%"), { it.lowBattery }) { copy(lowBattery = it) },
    toggle(POWER, "chargeCare", "Battery care while plugged in", "On", "Off", { it.chargeCare }) { copy(chargeCare = it) },
    number(POWER, "chargeLow", "Charge again at", listOf(20 to "20%", 30 to "30%", 40 to "40%", 50 to "50%", 60 to "60%"), { it.chargeLow }) { copy(chargeLow = it) },
    number(POWER, "chargeHigh", "Stop charging at", listOf(70 to "70%", 80 to "80%", 90 to "90%"), { it.chargeHigh }) { copy(chargeHigh = it) },
    toggle(BRIDGE, "clipFromPc", "What the PC copies", "Also on this tablet", "Only by button", { it.clipFromPc }) { copy(clipFromPc = it) },
    toggle(BRIDGE, "clipToPc", "What this tablet copies, while Slate is on screen", "Also on the PC", "Only by button", { it.clipToPc }) { copy(clipToPc = it) },
    choice(BRIDGE, "noticeAlert", "When the PC gets a notification", NoticeAlert.entries, { it.title }, { it.noticeAlert }) { copy(noticeAlert = it) },
    toggle(BRIDGE, "tabletNotices", "This tablet's notifications on the PC", "On", "Off", { it.tabletNotices }) { copy(tabletNotices = it) },
    toggle(BRIDGE, "tabletCodes", "Login codes in them", "Copy to the PC", "Leave", { it.tabletCodes }) { copy(tabletCodes = it) },
)
