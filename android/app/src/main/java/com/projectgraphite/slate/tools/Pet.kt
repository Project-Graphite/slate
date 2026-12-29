package com.projectgraphite.slate.tools

import com.projectgraphite.slate.board.Kind

enum class Mood(val caption: String) {
    IDLE("Just here"),
    HAPPY("Happy"),
    HOT("PC working hard"),
    MUSIC("Listening"),
    SLEEPY("Asleep"),
}

data class PetSignals(
    val touched: Boolean = false,
    val hot: Boolean = false,
    val music: Boolean = false,
    val quiet: Boolean = false,
)

fun mood(signals: PetSignals) = when {
    signals.touched -> Mood.HAPPY
    signals.hot -> Mood.HOT
    signals.music -> Mood.MUSIC
    signals.quiet -> Mood.SLEEPY
    else -> Mood.IDLE
}

data class StackSignals(
    val eventSoon: Boolean = false,
    val timing: Boolean = false,
    val calling: Boolean = false,
    val playing: Boolean = false,
    val batteryLow: Boolean = false,
)

fun mattering(kinds: List<Kind>, signals: StackSignals): Int? = listOf(
    signals.eventSoon to setOf(Kind.AGENDA),
    signals.timing to setOf(Kind.TIMER, Kind.FOCUS),
    signals.calling to setOf(Kind.CHAT),
    signals.calling to setOf(Kind.DISCORD),
    signals.playing to setOf(Kind.MEDIA, Kind.LYRICS),
    signals.batteryLow to setOf(Kind.BATTERIES),
).filter { it.first }.firstNotNullOfOrNull { (_, wanted) -> kinds.indexOfFirst { it in wanted }.takeIf { it >= 0 } }
