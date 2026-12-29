package com.projectgraphite.slate.board

import com.projectgraphite.slate.link.Off
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.tools.request
import com.projectgraphite.slate.widgets.Ready
import com.projectgraphite.slate.widgets.readyFor

private val HANDS = setOf("trackpad", "typing", "numbers")
val OPEN_EXTRA_SCREEN = KeyAction.Tool("extrascreen")
val neededActions = mapOf(
    Kind.TRACKPAD to "input",
    Kind.TYPING to "input",
    Kind.DICTATION to "input",
    Kind.APP_KEYS to "keys",
    Kind.WEB_PAGE to "webpage",
    Kind.PHOTOS to "photos",
    Kind.EXTRA_SCREEN to "extrascreen",
    Kind.WINDOW_PART to "windowpart",
)

fun Topics.shows(kind: Kind) = byKind.getValue(kind)

fun Topics.offers(kind: Kind, off: Off?): Boolean = off == null || shows(kind).firstOrNull()?.key !in off.topics && neededActions[kind] !in off.actions

fun Topics.offers(ready: Ready, off: Off?): Boolean {
    if (off == null) return true
    ready.topics(this).firstOrNull()?.let { return it.key !in off.topics }
    return family(ready.action) !in off.actions
}

private fun family(action: KeyAction) = when {
    action is KeyAction.Tool && action.what in HANDS -> "input"
    action == OPEN_EXTRA_SCREEN -> neededActions[Kind.EXTRA_SCREEN]
    else -> action.request()?.act?.substringBefore('.')
}

fun Topics.uses(kind: Kind): List<String> = listOfNotNull(shows(kind).firstOrNull()?.key, neededActions[kind])

fun Topics.uses(ready: Ready): List<String> = listOfNotNull(ready.topics(this).firstOrNull()?.key ?: family(ready.action))

private fun Topics.reads(tile: Tile) =
    if (tile.kind == Kind.MOD) listOfNotNull(mods, tile[MOD_WIDGET].takeIf { '/' in it }?.let(::view)) else shows(tile.kind)

private fun Topics.byOptions(tile: Tile) = when {
    tile.kind == Kind.PET -> listOf(stats, media)
    tile.kind == Kind.MEDIA && tile.shows(playerBars) -> listOfNotNull(studio.spectrum.takeIf { media.value.value?.playing == true })
    tile.kind == Kind.SONAR && tile.shows(METERS) -> listOf(sound, peaks)
    tile.kind == Kind.STAT && tile[STAT_LOOK] == "graphics" -> listOf(graphics, processes)
    tile.kind == Kind.CLOCK -> listOfNotNull(weather.takeIf { tile.shows(CLOCK_WEATHER) })
    tile.kind == Kind.STACK && tile[STACK_ORDER] == "important" -> tile.stack.flatMap {
        when (it.kind) {
            Kind.MEDIA, Kind.LYRICS -> listOf(media)
            Kind.DISCORD, Kind.CHAT -> listOf(discord)
            else -> emptyList()
        }
    }
    else -> emptyList()
}

fun Topics.glance(cover: Boolean = false, bars: Boolean = false): Map<String, Int> =
    mapOf(pc.key to 3_000, media.key to 3_000, batteries.key to 180_000, weather.key to 900_000, calendar.key to 900_000) +
        (if (cover) mapOf(art.key to 3_000, spotify.key to 3_000) else emptyMap()) +
        if (bars && media.value.value?.playing == true) mapOf(art.key to 3_000, studio.spectrum.key to paces.getValue(studio.spectrum.key)) else emptyMap()

fun Topics.always(): Map<String, Int> =
    mapOf(power.key to 3_000, off.key to 3_000, routines.rules.key to 1_000, senses.sensing.key to 1_000, senses.leaving.key to 250, pad.keys.key to 3_000)

fun Map<String, Int>.sooner(more: Map<String, Int>) = this + more.mapValues { (key, every) -> minOf(every, this[key] ?: every) }

fun Topics.plan(tiles: List<Tile>, slow: Boolean, opened: List<String> = emptyList()): Map<String, Int> {
    val seen = tiles.map(Tile::visible).flatMap(Tile::filled)
    val wanted = tiles.flatMap { tile -> byOptions(tile).map { it.key } } + seen.flatMap { tile -> (reads(tile) + byOptions(tile).takeIf { tile !in tiles }.orEmpty()).map { it.key } + tile.keys.flatMap { key -> (key.action as? KeyAction.Folder)?.keys ?: listOf(key) }.flatMap { key -> readyFor(key.action)?.topics?.invoke(this).orEmpty().map { it.key } } }
    val keys = wanted.toSet() + opened + pc.key + batteries.key - if (slow) live.map { it.key }.toSet() else emptySet()
    return keys.associateWith { key ->
        paces[key]?.let { return@associateWith if (slow) it * 3 else it }
        when (key) {
            peaks.key -> 66
            sound.key -> if (slow) 3_000 else 50
            weather.key -> 900_000
            calendar.key -> 300_000
            batteries.key, drives.key -> if (slow) 180_000 else 60_000
            processes.key -> if (slow) 5_000 else 2_000
            monitors.key, network.key, games.key -> if (slow) 30_000 else 5_000
            film.key -> if (slow) 5_000 else 1_000
            privacy.key -> if (slow) 10_000 else 2_000
            stats.key -> if (slow || seen.none { it.kind == Kind.STAT || it.kind == Kind.GRAPH || it.kind == Kind.DRIVES }) 5_000 else 1_000
            machine.key -> 60_000
            else -> if (slow) 3_000 else 1_000
        }
    }
}
