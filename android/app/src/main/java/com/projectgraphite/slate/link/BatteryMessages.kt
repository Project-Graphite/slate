package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable

@Serializable
data class BatteryPoint(val at: Long, val level: Int, val charging: Boolean = false)

@Serializable
data class BatteryHistory(val points: List<BatteryPoint> = emptyList())

val Battery.title get() = label ?: name

fun Battery.warnsAt(usual: Int) = warn ?: usual

fun Battery.isLow(usual: Int) = charging != true && level <= warnsAt(usual)

fun batteryNews(before: List<Battery>, after: List<Battery>, usual: Int): List<String> = after.filter { !it.away && !it.hidden }.mapNotNull { now ->
    val was = before.firstOrNull { it.name == now.name } ?: return@mapNotNull null
    when {
        now.isLow(usual) && !was.isLow(usual) -> "${now.title} is down to ${now.level}%"
        now.charging == true && now.level == 100 && was.level < 100 -> "${now.title} is full"
        else -> null
    }
}
