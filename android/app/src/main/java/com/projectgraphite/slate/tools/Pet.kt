package com.projectgraphite.slate.tools

import com.projectgraphite.slate.board.Kind

enum class Mood(val caption: String) {
    IDLE("Just here"),
    HAPPY("Happy"),
    WAITING("An agent needs you"),
    SAD("A check is failing"),
    TIRED("A plan is almost used up"),
    HOT("The PC is working hard"),
    BUSY("Agents are working"),
    MUSIC("Listening"),
    SLEEPY("Asleep"),
}

data class PetSignals(
    val touched: Boolean = false,
    val waiting: Boolean = false,
    val failing: Boolean = false,
    val hot: Boolean = false,
    val busy: Boolean = false,
    val quota: Boolean = false,
    val music: Boolean = false,
    val justDone: Boolean = false,
    val quiet: Boolean = false,
)

fun mood(signals: PetSignals) = when {
    signals.touched -> Mood.HAPPY
    signals.waiting -> Mood.WAITING
    signals.failing -> Mood.SAD
    signals.hot -> Mood.HOT
    signals.busy -> Mood.BUSY
    signals.quota -> Mood.TIRED
    signals.music -> Mood.MUSIC
    signals.justDone -> Mood.HAPPY
    signals.quiet -> Mood.SLEEPY
    else -> Mood.IDLE
}

data class StackSignals(
    val waiting: Boolean = false,
    val eventSoon: Boolean = false,
    val timing: Boolean = false,
    val playing: Boolean = false,
    val failing: Boolean = false,
    val batteryLow: Boolean = false,
)

fun mattering(kinds: List<Kind>, signals: StackSignals): Int? = listOf(
    signals.waiting to setOf(Kind.AGENTS),
    signals.eventSoon to setOf(Kind.NEXT_UP, Kind.AGENDA),
    signals.timing to setOf(Kind.TIMER),
    signals.playing to setOf(Kind.MEDIA, Kind.LYRICS),
    signals.failing to setOf(Kind.GITHUB),
    signals.batteryLow to setOf(Kind.BATTERIES),
).filter { it.first }.firstNotNullOfOrNull { (_, wanted) -> kinds.indexOfFirst { it in wanted }.takeIf { it >= 0 } }
