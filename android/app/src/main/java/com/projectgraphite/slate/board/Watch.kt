package com.projectgraphite.slate.board

import com.projectgraphite.slate.link.Off
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.tools.request
import com.projectgraphite.slate.widgets.Ready
import com.projectgraphite.slate.widgets.readyFor

private val Topics.byKind
    get() = mapOf(
        Kind.CALENDAR to listOf(calendar),
        Kind.AGENDA to listOf(calendar),
        Kind.NEXT_UP to listOf(calendar),
        Kind.WEATHER to listOf(weather),
        Kind.MEDIA to listOf(media, art, sound, spotify),
        Kind.LYRICS to listOf(lyrics, media),
        Kind.STAT to listOf(stats),
        Kind.GRAPH to listOf(stats),
        Kind.PROCESSES to listOf(processes),
        Kind.DRIVES to listOf(drives, stats),
        Kind.MIXER to listOf(sound, peaks),
        Kind.SONAR to listOf(sonar),
        Kind.ROUTING to listOf(sonar),
        Kind.AGENTS to listOf(agents, lattice, approvals),
        Kind.LIMITS to listOf(plans, lattice),
        Kind.TOKENS to listOf(lattice),
        Kind.WINDOWS to listOf(openWindows),
        Kind.DOCKER to listOf(docker),
        Kind.GITHUB to listOf(github),
        Kind.MONITORS to listOf(monitors),
        Kind.NETWORK to listOf(network),
        Kind.PRIVACY to listOf(privacy),
        Kind.CLIPBOARD to listOf(clipboard),
        Kind.GAMES to listOf(games),
        Kind.DISCORD to listOf(discord, discordLists),
        Kind.STARTUP to listOf(startup),
        Kind.BATTERIES to listOf(batteries),
        Kind.MACHINE to listOf(machine),
        Kind.POWER to listOf(power),
    )

private val HANDS = setOf("trackpad", "typing", "numbers")
val neededActions = mapOf(
    Kind.TRACKPAD to "input",
    Kind.TYPING to "input",
    Kind.HOME_DASHBOARD to "ha",
    Kind.HOME_VOICE to "ha",
    Kind.DICTATION to "input",
    Kind.APP_KEYS to "keys",
    Kind.WEB_PAGE to "webpage",
    Kind.PICTURE to "picture",
    Kind.PHOTOS to "photos",
    Kind.LISTEN to "listen",
    Kind.TABLET_MIC to "microphone",
)

fun Topics.shows(kind: Kind) = byKind[kind].orEmpty() + families.flatMap { it.shownBy[kind].orEmpty() }

fun Topics.offers(kind: Kind, off: Off?): Boolean = off == null || shows(kind).firstOrNull()?.key !in off.topics && neededActions[kind] !in off.actions

fun Topics.offers(ready: Ready, off: Off?): Boolean {
    if (off == null) return true
    ready.topics(this).firstOrNull()?.let { return it.key !in off.topics }
    return family(ready.action) !in off.actions
}

private fun family(action: KeyAction) = if (action is KeyAction.Tool && action.what in HANDS) "input" else action.request()?.act?.substringBefore('.')

fun Topics.uses(kind: Kind): List<String> = listOfNotNull(shows(kind).firstOrNull()?.key, neededActions[kind])

fun Topics.uses(ready: Ready): List<String> = listOfNotNull(ready.topics(this).firstOrNull()?.key ?: family(ready.action))

private fun Topics.byOptions(tile: Tile) = when {
    tile.kind == Kind.PET -> listOf(agents, stats, github, media, plans)
    tile.kind == Kind.STAT && tile[STAT_LOOK] == "graphics" -> listOf(graphics, processes)
    tile.kind == Kind.MOON && tile.shows(MOON_SUN) -> listOf(weather)
    tile.kind == Kind.CLOCK -> listOfNotNull(weather.takeIf { tile.shows(CLOCK_WEATHER) }, plans.takeIf { tile.shows(CLOCK_STATUS) })
    tile.kind == Kind.STACK && tile[STACK_ORDER] == "important" -> tile.stack.flatMap {
        when (it.kind) {
            Kind.AGENTS -> listOf(agents)
            Kind.MEDIA, Kind.LYRICS -> listOf(media)
            Kind.GITHUB -> listOf(github)
            else -> emptyList()
        }
    }
    else -> emptyList()
}

fun Topics.glance(): Map<String, Int> =
    mapOf(pc.key to 3_000, media.key to 3_000, agents.key to 3_000, batteries.key to 180_000, weather.key to 900_000, calendar.key to 900_000)

fun Topics.always(): Map<String, Int> =
    mapOf(power.key to 3_000, off.key to 3_000, routines.rules.key to 1_000, pad.keys.key to 3_000)

fun Topics.plan(tiles: List<Tile>, slow: Boolean, opened: List<String> = emptyList()): Map<String, Int> {
    val seen = tiles.map(Tile::visible)
    val wanted = tiles.flatMap { tile -> byOptions(tile).map { it.key } } + seen.flatMap { tile -> (shows(tile.kind) + byOptions(tile).takeIf { tile !in tiles }.orEmpty()).map { it.key } + tile.keys.flatMap { key -> (key.action as? KeyAction.Folder)?.keys ?: listOf(key) }.flatMap { key -> readyFor(key.action)?.topics?.invoke(this).orEmpty().map { it.key } } }
    val keys = wanted.toSet() + opened + pc.key + batteries.key - if (slow) setOf(peaks.key) else emptySet()
    val paces = families.flatMap { it.pace.entries }.associate { it.key.key to it.value }
    return keys.associateWith { key ->
        paces[key]?.let { return@associateWith if (slow) it * 3 else it }
        when (key) {
            peaks.key -> 66
            weather.key -> 900_000
            calendar.key -> 300_000
            batteries.key, drives.key, plans.key -> if (slow) 180_000 else 60_000
            processes.key -> if (slow) 5_000 else 2_000
            github.key -> 60_000
            monitors.key, network.key, games.key -> if (slow) 30_000 else 5_000
            docker.key, dockerStats.key, privacy.key -> if (slow) 10_000 else 2_000
            stats.key -> if (slow || seen.none { it.kind == Kind.STAT || it.kind == Kind.GRAPH || it.kind == Kind.DRIVES }) 5_000 else 1_000
            startup.key, machine.key -> 60_000
            else -> if (slow) 3_000 else 1_000
        }
    }
}
