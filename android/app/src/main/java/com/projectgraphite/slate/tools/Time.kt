package com.projectgraphite.slate.tools

import com.projectgraphite.slate.board.KeyAction
import kotlinx.serialization.Serializable
import java.time.DayOfWeek
import java.util.Locale

@Serializable
data class Countdown(
    val id: String,
    val name: String = "",
    val millis: Long = 25 * 60_000L,
    val endsAt: Long = 0,
    val left: Long = 0,
    val sound: Boolean = true,
    val then: KeyAction? = null,
) {
    val running get() = endsAt > 0
    val idle get() = endsAt == 0L && left == 0L

    fun remaining(now: Long) = if (running) (endsAt - now).coerceAtLeast(0) else if (left > 0) left else millis
}

enum class Phase { WORK, BREAK, REST }

@Serializable
data class Pomodoro(
    val work: Int = 25,
    val pause: Int = 5,
    val rest: Int = 15,
    val rounds: Int = 4,
    val phase: Phase = Phase.WORK,
    val round: Int = 1,
    val sequence: String = "",
    val step: Int = 0,
    val endsAt: Long = 0,
    val since: Long = 0,
    val left: Long = 0,
    val length: Long = 25 * 60_000L,
    val title: String = "Focus",
    val breaks: Boolean = false,
) {
    val running get() = endsAt > 0 || since > 0
    val idle get() = !running && left == 0L
    val open get() = length == 0L

    fun remaining(now: Long) = if (running) (endsAt - now).coerceAtLeast(0) else if (left > 0) left else length

    fun passed(now: Long) = if (!open) length - remaining(now) else if (running) (now - since).coerceAtLeast(0) else left

    fun quiet(now: Long) = phase == Phase.WORK && (since > 0 || endsAt > now)

    fun reading(now: Long) = span(if (open) passed(now) else remaining(now) + 999)

    fun begun(minutes: Int, now: Long) = (minutes * 60_000L).let { ended().copy(work = minutes, length = it, endsAt = if (it > 0) now + it else 0, since = if (it > 0) 0 else now) }

    fun ended() = copy(phase = Phase.WORK, round = 1, step = 0, endsAt = 0, since = 0, left = 0)
}

@Serializable
data class Quiet(val discord: Boolean = true, val music: String? = null, val deafened: Boolean = false, val started: Boolean = false, val why: Map<String, String> = emptyMap())

@Serializable
data class Stopwatch(val since: Long = 0, val before: Long = 0, val laps: List<Long> = emptyList()) {
    val running get() = since > 0

    fun total(now: Long) = before + if (running) now - since else 0
}

@Serializable
data class Alarm(val id: String, val hour: Int = 7, val minute: Int = 0, val days: Set<DayOfWeek> = emptySet(), val name: String = "", val at: Long = 0) {
    val on get() = at > 0
}

@Serializable
data class Until(val id: String, val name: String, val day: Long)

@Serializable
data class Item(val id: String, val text: String, val done: Boolean = false)

@Serializable
data class Note(
    val id: String,
    val name: String = "",
    val text: String = "",
    val checklist: Boolean = false,
    val items: List<Item> = emptyList(),
    val daily: Boolean = false,
)

@Serializable
data class Ring(val id: String, val from: String, val title: String, val text: String = "", val sound: Boolean = true, val insists: Boolean = false, val then: KeyAction? = null)

@Serializable
data class Rule(val program: String, val title: String, val page: String)

const val ANY_FULL_SCREEN = "*"

data class Shown(val from: String, val to: String)

data class Turn(val goTo: String?, val shown: Shown?)

fun turn(rules: List<Rule>, program: String, full: Boolean, here: String, shown: Shown?, comeBack: Boolean): Turn {
    val rule = rules.firstOrNull { it.program == program } ?: rules.firstOrNull { it.program == ANY_FULL_SCREEN && full }
    val ours = shown?.takeIf { it.to == here }
    return when {
        rule == null -> Turn(ours?.from?.takeIf { comeBack }, null)
        rule.page == here -> Turn(null, ours)
        else -> Turn(rule.page, Shown(ours?.from ?: here, rule.page))
    }
}

fun span(millis: Long): String {
    val seconds = millis / 1_000
    return if (seconds < 3_600) String.format(Locale.ROOT, "%d:%02d", seconds / 60, seconds % 60)
    else String.format(Locale.ROOT, "%d:%02d:%02d", seconds / 3_600, seconds / 60 % 60, seconds % 60)
}
