package com.projectgraphite.slate.board

val CLOCK_HOURS = Option("hours", "Hours", "auto" to "As in settings", "24" to "24 hour", "12" to "12 hour")
val CLOCK_DATE_STYLE = Option("style", "Date style", "long" to "Long", "short" to "Short", "full" to "With year", "numbers" to "Numbers")
val CLOCK_WEEK = switch("week", "Week number", on = false)
val CLOCK_BLINK = switch("blink", "Blinking colon", on = false)
val CLOCK_WEATHER = switch("weather", "Weather", on = false)
val CLOCK_STATUS = switch("status", "Status line", on = false)
val CLOCK_ALIGN = Option("align", "Alignment", "start" to "Left", "center" to "Centre", way = Way.STYLE)
val MONTH_LIST = switch("list", "Events of the day")
val TIMER_PRESETS = typed("presets", "Preset lengths in minutes", "1, 3, 5, 10, 15, 25")
val NOTE_SIZE = Option("size", "Note text", "15" to "Normal", "13" to "Small", "19" to "Large", "24" to "Larger", way = Way.STEPS)
val NOTE_ALIGN = Option("align", "Alignment", "start" to "Left", "center" to "Centre", "end" to "Right", way = Way.STYLE)
val WEATHER_VIEW = Option("view", "Shows", "all" to "Auto", "hours" to "Hours", "days" to "Days")
val WEATHER_DETAILS = switch("details", "Wind, pressure, UV and air quality", on = false)
val STAT_LOOK = Option("gauge", "Display", "number" to "Number", "ring" to "Ring gauge", "line" to "Sparkline", "graphics" to "All GPU readings", way = Way.STYLE)
val STAT_LIMIT = Option("limit", "Turn red from", "0" to "Never", "60" to "60%", "70" to "70%", "80" to "80%", "90" to "90%", "95" to "95%", way = Way.STEPS)
val STAT_MORE = (1..3).map { Option("also$it", "Also show ($it)", "" to "Nothing", *Reading.entries.map { reading -> reading.name to reading.title }.toTypedArray()) }

val NEXT_ALL_DAY = switch("allDay", "Include all-day events as next", on = false)
val POWER_SHOWS = Option("shows", "Shows", "keys" to "Controls and uptime", "state" to "Uptime only")
val PRAYER_SUNRISE = switch("sunrise", "Sunrise", on = false)
val PET_CAPTION = switch("caption", "Activity caption")
val PET_COLOUR = Option("colour", "Colour", "" to "Plain", "8FB8F6" to "Blue", "82D1A4" to "Green", "E5BC71" to "Amber", "F0A5B8" to "Rose", "BBA9F4" to "Violet", way = Way.ACCENT)
val PET_SOUNDS = switch("sounds", "Sounds", on = false)
val PET_LOAD = Option("load", "Reacts to the PC", "yes" to "Yes", "no" to "No", way = Way.SWITCH)
val PET_CPU = Option("cpu", "High CPU at", "85" to "85% processor", "70" to "70% processor", "95" to "95% processor", way = Way.STEPS)
val PET_MUSIC = Option("music", "Reacts to music", "yes" to "Yes", "no" to "No", way = Way.SWITCH)
val PET_SLEEP = Option("sleep", "Falls asleep after", "5" to "5 min", "1" to "1 min", "15" to "15 min", "60" to "1 hour", way = Way.STEPS)
val TITLE_WORDS = typed("words", "Title", "Kitchen")
val TITLE_ALIGN = Option("align", "Alignment", "start" to "Left", "center" to "Centre", "end" to "Right", way = Way.STYLE)
val TITLE_SIZE = Option("size", "Size", "22" to "Normal", "17" to "Small", "30" to "Large", "44" to "Larger", way = Way.STEPS)
val STACK_TURN = Option("turn", "Auto-rotate every", "10" to "10 s", "5" to "5 s", "30" to "30 s", "60" to "1 min", "300" to "5 min", "0" to "Never", way = Way.STEPS)
val STACK_ORDER = Option("order", "Shows", "turns" to "In order", "important" to "Priority")
val STACK_DOTS = switch("dots", "Dots")
val PAGE_LABELS = Option("labels", "Buttons show", "both" to "Icon and name", "names" to "Names", "icons" to "Icons", way = Way.STYLE)
val PAGE_ONLY = typed("only", "Selected pages only", "Home, Sound")

fun Tile.pagesOf(board: Board): List<Page> {
    val only = this[PAGE_ONLY].split(',').map { it.trim().lowercase() }.filter(String::isNotEmpty)
    return board.pages.filter { only.isEmpty() || it.name.lowercase() in only }
}
