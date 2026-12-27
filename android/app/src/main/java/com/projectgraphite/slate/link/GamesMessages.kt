package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable

@Serializable
data class Game(val id: String, val name: String, val source: String = "", val played: Long = 0, val gb: Double = 0.0, val ready: Boolean = true)

@Serializable
data class RunningGame(
    val id: String? = null,
    val name: String = "",
    val since: Long? = null,
    val programs: List<String> = emptyList(),
    val sounds: List<String> = emptyList(),
) {
    val run get() = "$name $since"
}

@Serializable
data class Games(val scanning: Boolean = false, val running: RunningGame? = null, val games: List<Game> = emptyList())
