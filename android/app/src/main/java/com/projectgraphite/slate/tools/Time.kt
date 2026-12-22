package com.projectgraphite.slate.tools

import com.projectgraphite.slate.board.KeyAction
import kotlinx.serialization.Serializable
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalTime
import java.time.ZoneId
import java.time.ZonedDateTime
import java.util.Locale

@Serializable
data class Countdown(
    val id: String,
    val name: String = "",
    val millis: Long = 25 * 60_000L,
    val endsAt: Long = 0,
    val left: Long = 0,
    val sound: Boolean = true,
    val tell: Boolean = false,
    val then: KeyAction? = null,
) {
    val running get() = endsAt > 0
    val idle get() = endsAt == 0L && left == 0L

    fun remaining(now: Long) = if (running) (endsAt - now).coerceAtLeast(0) else if (left > 0) left else millis

    fun start(now: Long) = copy(endsAt = now + remaining(now), left = 0)

    fun pause(now: Long) = if (running) copy(endsAt = 0, left = remaining(now)) else this

    fun reset() = copy(endsAt = 0, left = 0)
}

enum class Phase(val title: String) { WORK("Focus"), BREAK("Short break"), REST("Long break") }

@Serializable
data class Pomodoro(
    val work: Int = 25,
    val pause: Int = 5,
    val rest: Int = 15,
    val rounds: Int = 4,
    val phase: Phase = Phase.WORK,
    val round: Int = 1,
    val endsAt: Long = 0,
    val left: Long = 0,
) {
    val running get() = endsAt > 0
    val idle get() = endsAt == 0L && left == 0L

    fun length(of: Phase = phase) = 60_000L * when (of) {
        Phase.WORK -> work
        Phase.BREAK -> pause
        Phase.REST -> rest
    }

    fun remaining(now: Long) = if (running) (endsAt - now).coerceAtLeast(0) else if (left > 0) left else length()

    fun start(now: Long) = copy(endsAt = now + remaining(now), left = 0)

    fun halt(now: Long) = if (running) copy(endsAt = 0, left = remaining(now)) else this

    fun reset() = copy(phase = Phase.WORK, round = 1, endsAt = 0, left = 0)

    fun next(from: Long): Pomodoro = when (phase) {
        Phase.WORK -> (if (round >= rounds) Phase.REST else Phase.BREAK).let { copy(phase = it, endsAt = from + length(it), left = 0) }
        Phase.BREAK -> copy(phase = Phase.WORK, round = round + 1, endsAt = from + length(Phase.WORK), left = 0)
        Phase.REST -> reset()
    }
}

@Serializable
data class Stopwatch(val since: Long = 0, val before: Long = 0, val laps: List<Long> = emptyList()) {
    val running get() = since > 0

    fun total(now: Long) = before + if (running) now - since else 0

    fun start(now: Long) = copy(since = now)

    fun stop(now: Long) = copy(since = 0, before = total(now))

    fun lap(now: Long) = copy(laps = laps + total(now))
}

@Serializable
data class Alarm(val id: String, val hour: Int = 7, val minute: Int = 0, val days: Set<DayOfWeek> = emptySet(), val name: String = "", val at: Long = 0) {
    val on get() = at > 0

    fun after(now: Long, zone: ZoneId): Long {
        val from = Instant.ofEpochMilli(now).atZone(zone)
        val time = LocalTime.of(hour, minute)
        return (0L..7L).map { ZonedDateTime.of(from.toLocalDate().plusDays(it), time, zone) }
            .first { it.toInstant().toEpochMilli() > now && (days.isEmpty() || it.dayOfWeek in days) }
            .toInstant().toEpochMilli()
    }
}

@Serializable
data class Until(val id: String, val name: String, val day: Long)

@Serializable
data class Item(val id: String, val text: String, val done: Boolean = false)

@Serializable
data class Note(
    val id: String,
    val name: String,
    val text: String = "",
    val checklist: Boolean = false,
    val items: List<Item> = emptyList(),
    val daily: Boolean = false,
    val day: Long = 0,
) {
    fun on(today: Long) = if (daily && day != today) copy(items = items.map { it.copy(done = false) }, day = today) else this
}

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

@Serializable
data class Tools(
    val timers: List<Countdown> = emptyList(),
    val pomodoro: Pomodoro = Pomodoro(),
    val stopwatch: Stopwatch = Stopwatch(),
    val alarms: List<Alarm> = emptyList(),
    val dates: List<Until> = emptyList(),
    val notes: List<Note> = emptyList(),
    val rules: List<Rule> = emptyList(),
    val comeBack: Boolean = true,
    val on: List<KeyAction> = emptyList(),
) {
    fun next(): Long? = (timers.map { it.endsAt } + pomodoro.endsAt + alarms.map { it.at }).filter { it > 0 }.minOrNull()

    fun with(timer: Countdown) = copy(timers = if (timers.any { it.id == timer.id }) timers.map { if (it.id == timer.id) timer else it } else timers + timer)

    fun with(note: Note) = copy(notes = if (notes.any { it.id == note.id }) notes.map { if (it.id == note.id) note else it } else notes + note)

    fun with(alarm: Alarm) = copy(alarms = if (alarms.any { it.id == alarm.id }) alarms.map { if (it.id == alarm.id) alarm else it } else alarms + alarm)
}

data class Ring(val title: String, val text: String, val insists: Boolean = false, val sound: Boolean = true, val tell: Boolean = false, val then: KeyAction? = null)

fun Tools.due(now: Long, zone: ZoneId): Pair<Tools, List<Ring>> {
    val rings = mutableListOf<Ring>()
    val counted = timers.map { timer ->
        if (!timer.running || timer.endsAt > now) return@map timer
        rings += Ring(timer.name.ifEmpty { "Timer" }, "Time is up", sound = timer.sound, tell = timer.tell, then = timer.then)
        timer.reset()
    }
    var session = pomodoro
    if (session.running && session.endsAt <= now) {
        while (session.running && session.endsAt <= now) session = session.next(session.endsAt)
        rings += Ring("Pomodoro", if (session.running) "${session.phase.title} now" else "All rounds are done")
    }
    val woken = alarms.map { alarm ->
        if (!alarm.on || alarm.at > now) return@map alarm
        rings += Ring(alarm.name.ifEmpty { "Alarm" }, String.format(Locale.ROOT, "%02d:%02d", alarm.hour, alarm.minute), insists = true)
        alarm.copy(at = if (alarm.days.isEmpty()) 0 else alarm.after(now, zone))
    }
    return copy(timers = counted, pomodoro = session, alarms = woken) to rings
}

fun span(millis: Long): String {
    val seconds = millis / 1_000
    return if (seconds < 3_600) String.format(Locale.ROOT, "%d:%02d", seconds / 60, seconds % 60)
    else String.format(Locale.ROOT, "%d:%02d:%02d", seconds / 3_600, seconds / 60 % 60, seconds % 60)
}
