package com.projectgraphite.slate.board

import com.projectgraphite.slate.link.Topics

private val Topics.byKind
    get() = mapOf(
        Kind.WEATHER to listOf(weather),
        Kind.MEDIA to listOf(media, art),
        Kind.STAT to listOf(stats),
        Kind.GRAPH to listOf(stats),
        Kind.PROCESSES to listOf(processes),
        Kind.DRIVES to listOf(drives),
        Kind.MIXER to listOf(sound, peaks),
        Kind.SONAR to listOf(sonar),
        Kind.ROUTING to listOf(sonar),
        Kind.AGENTS to listOf(agents),
        Kind.LIMITS to listOf(plans),
    )

private val DeckKey.topic
    get(): (Topics.() -> String)? = when (action) {
        is KeyAction.SonarMute, is KeyAction.SonarSwap -> ({ sonar.key })
        is KeyAction.WindowsMute -> ({ sound.key })
        is KeyAction.Media -> ({ media.key })
        else -> null
    }

fun Topics.plan(tiles: List<Tile>, slow: Boolean): Map<String, Int> {
    val wanted = tiles.flatMap { tile -> byKind[tile.kind].orEmpty().map { it.key } + tile.keys.mapNotNull { key -> key.topic?.invoke(this) } }
    val keys = wanted.toSet() + pc.key + batteries.key - if (slow) setOf(peaks.key) else emptySet()
    return keys.associateWith { key ->
        when (key) {
            peaks.key -> 66
            weather.key -> 900_000
            batteries.key, drives.key, plans.key -> if (slow) 180_000 else 60_000
            processes.key -> if (slow) 5_000 else 2_000
            else -> if (slow) 3_000 else 1_000
        }
    }
}
