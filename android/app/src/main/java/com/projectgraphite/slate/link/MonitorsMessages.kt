package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable
import kotlin.math.roundToInt

@Serializable
data class InputChoice(val value: Int, val name: String)

@Serializable
data class MonitorInput(val value: Int, val name: String, val choices: List<InputChoice> = emptyList()) {
    fun next() = choices.getOrNull((choices.indexOfFirst { it.value == value } + 1) % choices.size.coerceAtLeast(1))?.takeIf { it.value != value }
}

@Serializable
data class Monitor(
    val id: String,
    val name: String = "",
    val number: Int = 0,
    val primary: Boolean = false,
    val brightness: Int? = null,
    val contrast: Int? = null,
    val input: MonitorInput? = null,
    val on: Boolean? = null,
)

@Serializable
data class Monitors(val monitors: List<Monitor> = emptyList())

fun List<Monitor>.shared(level: (Monitor) -> Int?): Int? = mapNotNull(level).takeIf { it.isNotEmpty() }?.average()?.roundToInt()
