package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable
import kotlin.math.roundToInt

@Serializable
data class Monitor(
    val id: String,
    val name: String = "",
    val number: Int = 0,
    val primary: Boolean = false,
    val brightness: Int? = null,
    val contrast: Int? = null,
)

@Serializable
data class Monitors(val monitors: List<Monitor> = emptyList())

fun List<Monitor>.shared(level: (Monitor) -> Int?): Int? = mapNotNull(level).takeIf { it.isNotEmpty() }?.average()?.roundToInt()
