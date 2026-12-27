package com.projectgraphite.slate.board

import com.projectgraphite.slate.Power
import com.projectgraphite.slate.calendar.Event
import com.projectgraphite.slate.calendar.agenda
import com.projectgraphite.slate.link.DiscordRoom
import com.projectgraphite.slate.link.Download
import com.projectgraphite.slate.link.Game
import com.projectgraphite.slate.link.HeadRow
import com.projectgraphite.slate.link.LineRow
import com.projectgraphite.slate.link.LiveMod
import com.projectgraphite.slate.link.ModNotice
import com.projectgraphite.slate.link.ModRow
import com.projectgraphite.slate.link.ModWidgetKind
import com.projectgraphite.slate.link.Monitor
import com.projectgraphite.slate.link.PluggedDrive
import com.projectgraphite.slate.link.SoundApp
import com.projectgraphite.slate.link.Stats
import com.projectgraphite.slate.link.Topic
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.link.WeatherHour
import com.projectgraphite.slate.link.isLow
import com.projectgraphite.slate.link.title
import com.projectgraphite.slate.tools.request
import com.projectgraphite.slate.widgets.allBatteries
import com.projectgraphite.slate.widgets.arranged
import com.projectgraphite.slate.widgets.nextUp
import java.time.LocalDateTime
import java.time.ZonedDateTime
import kotlin.math.roundToInt

enum class Zone { FIXED, DOING, WAITING }

enum class Matter(val zone: Zone) {
    SWITCHES(Zone.FIXED),
    AWAY(Zone.DOING), CALL(Zone.DOING), LISTENING(Zone.DOING), RECORDING(Zone.DOING), GAME(Zone.DOING), COUCH(Zone.DOING), MUSIC(Zone.DOING), DRIVE(Zone.DOING), DOWNLOADS(Zone.DOING),
    PLAN(Zone.WAITING), REQUEST(Zone.WAITING), TIMERS(Zone.WAITING), WARNINGS(Zone.WAITING), EVENT(Zone.WAITING), MOD(Zone.WAITING),
    SOUND(Zone.FIXED), BRIGHTNESS(Zone.FIXED),
    ROOMS(Zone.DOING), GAMES(Zone.DOING), WINDOWS(Zone.DOING),
    AGENDA(Zone.WAITING), READINGS(Zone.WAITING), BATTERIES(Zone.WAITING), WEATHER(Zone.WAITING),
}

data class Need(val matter: Matter, val use: Use, val least: Int, val most: Int = least, val step: Int = 1, val of: String = "") {
    val key get() = "$matter $of"
}

data class Fitted(val need: Need, val height: Int)

enum class About { BATTERY, HEAT, MEMORY, DISK, RESTART, OFFLINE }

data class Warning(val about: About, val title: String, val detail: String = "")

class Around(
    val now: ZonedDateTime,
    val connected: Boolean = true,
    val away: Boolean = false,
    val tablet: Power = Power(),
    val aside: Set<String> = emptySet(),
    val recent: List<Stats> = emptyList(),
    val warned: List<Warning> = emptyList(),
)

const val SWITCHES_ACROSS = 4
const val STEADY = 3
const val PAD = 16
const val HEAD = 32
const val ROW = 48
private const val SWITCH = 72
private const val TALLEST_SWITCH = 84
const val WINDOW = 52
const val CHOICE = 56
const val CLOCK = 56
const val DOWNLOAD = 64
const val BATTERY = 40
const val SONG = 116
const val WHOLE_SONG = 164
const val FIGURES = 60
const val GRAPHS = 170
const val HOURS = 72
private const val DRIVE_LASTS = 60 * 60_000L
private const val EVENT_NEARS = 60L
private const val PHONE = 640
private const val SMALL = 1_000
private const val ANY_ROOM = 100_000
private val here = setOf(KeyAction.Tool("rest"), KeyAction.Tool("dark"))

fun <T : Any> Topics.now(topic: Topic<T>): T? = topic.value.value?.takeIf { topic.key !in off.value.value?.topics.orEmpty() }

private fun List<Double>.keep(from: Double, until: Double, was: Boolean) = size >= STEADY && if (was) any { it >= until } else all { it >= from }

private val ModRow.height get() = when (this) {
    is HeadRow -> 28
    is LineRow -> maxOf(if (press == null && open == null) 0 else CLOCK, 32 + 18 * listOf(sub, note).count { it.isNotEmpty() } + (if (bar == null) 0 else 8) + if (buttons.isEmpty()) 0 else CLOCK)
    else -> CHOICE
}

val Topics.liveMods: List<Pair<LiveMod, ModWidgetKind>> get() = now(mods)?.mods.orEmpty().flatMap { mod -> mod.widgets.map { mod to it } }

val Topics.audible: List<SoundApp> get() = now(sound)?.apps.orEmpty().filter { it.recent && it.name != "System sounds" }

val Topics.dimmable: List<Monitor> get() = now(monitors)?.monitors.orEmpty().filter { it.brightness != null }

val Topics.arrivals: List<Download> get() = now(downloads)?.items.orEmpty().filter { it.moves || it.opens }

fun Topics.justPlugged(now: Long): List<PluggedDrive> = now(plugged).orEmpty().filter { now - it.at < DRIVE_LASTS }.sortedByDescending { it.at }

val Topics.rooms: List<DiscordRoom> get() = now(discord)?.takeIf { it.ready && it.call == null }?.let { (it.favourites + it.recent).distinctBy(DiscordRoom::id) }.orEmpty()

val Topics.playedGames: List<Game> get() = now(games)?.takeIf { it.running == null }?.games?.arranged().orEmpty().filter { it.played > 0 && it.ready }

fun Topics.listeners(quiet: List<String>): Pair<List<String>, List<String>> {
    val known = now(privacy) ?: return emptyList<String>() to emptyList()
    return (if (now(discord)?.call == null) known.listening(quiet) else emptyList()) to known.camera.orEmpty() - quiet.toSet()
}

fun Topics.requests(aside: Set<String>, now: Long): List<ModNotice> =
    now(asking)?.notices.orEmpty().filter { notice -> notice.name in aside && (notice.until == null || notice.until > now) }

fun Topics.ahead(now: ZonedDateTime): Pair<Event?, List<Event>> {
    val events = agenda(now(calendar), now.zone).filter { !it.task && it.ends > now && it.starts.toLocalDate() <= now.toLocalDate().plusDays(1) }
    val next = nextUp(events, now, false)?.takeIf { it.starts.toLocalDate() <= now.toLocalDate() || it.starts <= now.plusMinutes(EVENT_NEARS) }
    return next to events - setOfNotNull(next)
}

fun Topics.hoursAhead(now: ZonedDateTime): List<WeatherHour> = now(weather)?.hours.orEmpty().filter { LocalDateTime.parse(it.time) > now.toLocalDateTime() }

fun Topics.switches(keys: List<DeckKey>, connected: Boolean): List<DeckKey> = keys.filter { key ->
    key.action in here || connected && when (key.action) {
        KeyAction.WindowsMute("input") -> now(sound)?.input != null
        KeyAction.WindowsMute("output") -> now(sound)?.output != null
        else -> (key.action.request()?.act?.substringBefore('.') ?: (key.action as? KeyAction.Tool)?.what) !in off.value.value?.run { actions + topics }.orEmpty()
    }
}

fun Topics.warnings(low: Int, around: Around): List<Warning> = buildList {
    allBatteries(batteries.value.value.takeIf { around.connected }, around.tablet).filter { !it.away && it.isLow(low) }.forEach { add(Warning(About.BATTERY, it.title, "${it.level}%")) }
    if (!around.connected) return@buildList
    val recent = around.recent.takeLast(STEADY)
    fun kept(about: About, from: Double, until: Double, read: (Stats) -> Double?) = recent.mapNotNull(read).takeIf { it.keep(from, until, around.warned.any { it.about == about }) }?.average()
    fun heat(what: String, from: Int, read: (Stats) -> Int?) = kept(About.HEAT, from.toDouble(), from - 5.0) { read(it)?.toDouble() }?.let { add(Warning(About.HEAT, "$what is hot", "${it.roundToInt()} °C")) }
    heat("The processor", HOT_CPU) { it.cpuTemp }
    heat("The graphics card", HOT_GPU) { it.gpu?.temp }
    kept(About.MEMORY, 0.94, 0.9) { stats -> stats.total?.takeIf { it > 0 }?.let { (stats.used ?: 0.0) / it } }?.let {
        add(Warning(About.MEMORY, "Memory is nearly full", "${(it * 100).roundToInt()}%"))
    }
    now(drives).orEmpty().filter { it.total > 0 && it.total - it.used < minOf(it.total * 0.05, 20.0) }.forEach {
        add(Warning(About.DISK, "${it.name} is nearly full", "${(it.total - it.used).roundToInt()} GB left"))
    }
    now(machine)?.restart?.let { add(Warning(About.RESTART, "A restart is waiting", it)) }
    if (now(network)?.online == false) add(Warning(About.OFFLINE, "The PC has no internet"))
}

fun Topics.centre(): List<Topic<*>> = listOf(
    pc, mods, sound, sonar, media, art, film, spotify, discord, studio.obs, capture, privacy, calls.going, games, front, monitors, openWindows,
    downloads, stats, drives, plugged, machine, network, weather, calendar, batteries, library.sleep,
) + liveMods.map { (mod, widget) -> view("${mod.id}/${widget.id}") }

fun Topics.needs(board: Board, keys: List<DeckKey>, gap: Int, around: Around, warnings: List<Warning> = emptyList()): List<Need> = buildList {
    fun rows(matter: Matter, use: Use, count: Int, row: Int, least: Int = count, base: Int = PAD) {
        if (count > 0) add(Need(matter, use, base + row * minOf(least, count), base + row * count, row))
    }

    val instant = around.now.toInstant().toEpochMilli()
    val switches = (switches(keys, around.connected).size + SWITCHES_ACROSS - 1) / SWITCHES_ACROSS
    add(Need(Matter.SWITCHES, Use.BUSY, switches * (SWITCH + gap) - gap, switches * (TALLEST_SWITCH + gap) - gap))
    val clocks = pad.timers.value.value
    val timing = if (clocks == null) 0 else clocks.timers.count { !it.idle } + listOf(!clocks.pomodoro.idle, clocks.stopwatch.running).count { it }
    rows(Matter.TIMERS, if (clocks?.timing == true) Use.BUSY else Use.OPEN, timing, CLOCK)
    rows(Matter.WARNINGS, Use.BUSY, warnings.size, ROW)
    val (next, later) = ahead(around.now)
    if (next != null) add(Need(Matter.EVENT, if (next.starts <= around.now.plusMinutes(EVENT_NEARS)) Use.BUSY else Use.OPEN, PAD + CLOCK))
    rows(Matter.AGENDA, Use.SPARE, minOf(later.size, 6), ROW, 1, PAD + HEAD)
    rows(Matter.BATTERIES, Use.SPARE, (minOf(allBatteries(now(batteries), around.tablet).size, 8) + 1) / 2, BATTERY, 1, PAD + HEAD)
    if (hoursAhead(around.now).size > 3) add(Need(Matter.WEATHER, Use.SPARE, PAD + HOURS))
    if (around.away) add(Need(Matter.AWAY, Use.BUSY, PAD + ROW + CLOCK))
    if (!around.connected) return@buildList

    rows(Matter.BRIGHTNESS, Use.BUSY, dimmable.size + 1, ROW)
    val sonic = now(sonar)?.takeIf { it.running }
    val loud = now(sound)
    if (sonic != null || loud?.output != null) {
        val base = PAD + ROW * if (sonic != null || loud?.input != null) 3 else 2
        add(Need(Matter.SOUND, Use.BUSY, base, base + ROW * minOf(audible.size, 6), ROW))
    }
    now(discord)?.takeIf { it.ready }?.call?.let { rows(Matter.CALL, Use.BUSY, (it.people.size + 1) / 2, ROW, 1, PAD + WINDOW) }
    if (listeners(board.preferences.quietApps).toList().any { it.isNotEmpty() }) add(Need(Matter.LISTENING, Use.BUSY, PAD + ROW))
    val obs = now(studio.obs)?.takeIf { it.connected }
    rows(Matter.RECORDING, Use.BUSY, listOf(now(capture)?.recording, obs?.record?.on, obs?.stream?.on).count { it == true }, CLOCK)
    val playing = now(games)?.running?.takeIf { it.name.isNotEmpty() }
    if (playing != null) add(Need(Matter.GAME, Use.BUSY, PAD + 88))
    if (now(film)?.full == true) add(Need(Matter.COUCH, Use.BUSY, PAD + CLOCK))
    now(media)?.takeIf { it.title.isNotEmpty() }?.let { add(Need(Matter.MUSIC, if (it.playing) Use.BUSY else Use.OPEN, PAD + SONG, PAD + if (it.duration > 0) WHOLE_SONG else SONG, WHOLE_SONG - SONG)) }
    rows(Matter.DRIVE, Use.BUSY, minOf(justPlugged(instant).size, 3), CLOCK)
    rows(Matter.DOWNLOADS, Use.BUSY, minOf(arrivals.size, 3), DOWNLOAD)
    rows(Matter.PLAN, Use.BUSY, listOf(now(power)?.what, now(library.sleep)?.ends).count { it != null }, CLOCK)
    requests(around.aside, instant).forEach { add(Need(Matter.REQUEST, Use.BUSY, PAD + CLOCK, of = it.name)) }
    liveMods.forEach { (mod, widget) ->
        val view = view("${mod.id}/${widget.id}").value.value?.takeIf { it.now } ?: return@forEach
        val rows = view.shown(emptyMap()).sumOf(ModRow::height) + if (view.buttons.isEmpty()) 0 else CLOCK
        add(Need(Matter.MOD, Use.BUSY, PAD + HEAD + rows.coerceIn(ROW, 110), PAD + HEAD + rows.coerceIn(ROW, 320), of = "${mod.id}/${widget.id}"))
    }
    rows(Matter.ROOMS, if (playing != null) Use.OPEN else Use.SPARE, (minOf(rooms.size, 6) + 1) / 2, CHOICE, 1, PAD + HEAD)
    if (playedGames.isNotEmpty()) add(Need(Matter.GAMES, Use.SPARE, PAD + HEAD + 128, PAD + HEAD + 196))
    rows(Matter.WINDOWS, Use.SPARE, minOf(now(openWindows)?.windows.orEmpty().size, 10), WINDOW, 2, PAD + HEAD)
    if (now(stats) != null) add(Need(Matter.READINGS, Use.SPARE, PAD + FIGURES, PAD + GRAPHS, GRAPHS - FIGURES))
}

fun List<Need>.fitted(room: Int, gap: Int): List<Fitted> {
    var left = room + gap
    return sortedWith(compareByDescending(Need::use).thenBy(Need::matter)).groupBy { it.use == Use.SPARE }.values.flatMap { needs ->
        val kept = needs.filter { need ->
            val fits = need.use == Use.BUSY || need.least + gap <= left
            if (fits) left -= need.least + gap
            fits
        }
        kept.sortedWith(compareByDescending(Need::use).thenBy { it.step == 1 }).map { need ->
            val more = minOf(need.most - need.least, left).coerceAtLeast(0) / need.step * need.step
            left -= more
            Fitted(need, need.least + more)
        }
    }.sortedBy { it.need.matter }
}

fun List<Need>.columned(width: Int, height: Int, gap: Int): List<List<Fitted>> = when {
    width < PHONE -> listOf(fitted(ANY_ROOM, gap))
    width < SMALL -> partition { it.matter.zone == Zone.FIXED || height > SMALL && it.matter >= Matter.AGENDA }.toList().map { it.fitted(height, gap) }
    else -> Zone.entries.map { zone -> filter { it.matter.zone == zone }.fitted(height, gap) }
}
