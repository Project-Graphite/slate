package com.projectgraphite.slate.tools

import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.PRAYER_ASR
import com.projectgraphite.slate.board.PRAYER_HIGH
import com.projectgraphite.slate.board.PRAYER_METHOD
import com.projectgraphite.slate.board.PRAYER_NOTICE
import com.projectgraphite.slate.board.PRAYER_PLACE
import com.projectgraphite.slate.board.TIMER_SHOWS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.WATER_GOAL
import com.projectgraphite.slate.board.WATER_REMIND
import com.projectgraphite.slate.board.WATER_SOUND
import kotlinx.serialization.Serializable
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter

private const val DAYS_KEPT = 62
private const val LATE = 10 * 60_000L
const val SEEN_PLACE = "seen"

@Serializable
data class Count(val n: Int = 0, val day: Long = 0)

@Serializable
data class DeskState(
    val water: Map<Long, Int> = emptyMap(),
    val focus: Map<Long, Int> = emptyMap(),
    val counts: Map<String, Count> = emptyMap(),
    val meetings: Map<String, Stopwatch> = emptyMap(),
    val drank: Long = 0,
    val rang: Long = 0,
) {
    fun drink(millilitres: Int, day: Long, now: Long) = copy(water = water.added(day, millilitres), drank = now)

    fun focused(minutes: Int, day: Long) = copy(focus = focus.added(day, minutes))

    fun count(tile: String, today: Long, daily: Boolean) = counts[tile]?.takeIf { !daily || it.day == today }?.n ?: 0

    fun counted(tile: String, value: Int, today: Long) = copy(counts = counts + (tile to Count(value, today)))
}

private fun Map<Long, Int>.added(day: Long, amount: Int) =
    (this + (day to maxOf((this[day] ?: 0) + amount, 0))).filterKeys { it > day - DAYS_KEPT }

fun Tile.prayerPlace() = placeOf(this[PRAYER_PLACE]) ?: placeOf(options[SEEN_PLACE].orEmpty())

fun Tile.prayers(date: LocalDate, place: Place, zone: ZoneId) = prayerDay(date, place, zone, this[PRAYER_METHOD], this[PRAYER_ASR] == "hanafi", this[PRAYER_HIGH] == "midnight")

private fun time(at: ZonedDateTime) = DateTimeFormatter.ofPattern("HH:mm").format(at)

private fun Board.prayerNotices(after: Long, zone: ZoneId) = tiles.filter { it.kind == Kind.PRAYER && it[PRAYER_NOTICE] != "off" }.mapNotNull { tile ->
    val place = tile.prayerPlace() ?: return@mapNotNull null
    val today = Instant.ofEpochMilli(after).atZone(zone).toLocalDate()
    (-1L..1L).flatMap { tile.prayers(today.plusDays(it), place, zone).times.entries }
        .filter { it.key != Prayer.SUNRISE && it.value.toInstant().toEpochMilli() > after }
        .minByOrNull { it.value.toInstant() }
        ?.let { (prayer, at) -> at.toInstant().toEpochMilli() to Ring(prayer.title, "${prayer.title}, ${time(at)}", sound = tile[PRAYER_NOTICE] == "sound", sheet = false) }
}

private fun Board.meetingEnds(after: Long) = tiles.filter { it.kind == Kind.TIMER && it[TIMER_SHOWS] == "meeting" }.mapNotNull { tile ->
    val watch = tools.desk.meetings[tile.id]?.takeIf { it.running } ?: return@mapNotNull null
    val at = watch.since + tile.minutes * 60_000L - watch.before
    if (at <= after) null else at to Ring(tile.name.ifEmpty { "Meeting" }, "The meeting time is up", sheet = false)
}

private fun Board.waterReminder(after: Long, zone: ZoneId): Pair<Long, Ring>? {
    val tile = tiles.firstOrNull { it.kind == Kind.WATER && it[WATER_REMIND] != "0" } ?: return null
    val every = tile[WATER_REMIND].toLong() * 60_000
    val now = Instant.ofEpochMilli(after).atZone(zone)
    val morning = { date: LocalDate -> date.atTime(LocalTime.of(8, 0)).atZone(zone).toInstant().toEpochMilli() }
    val wanted = maxOf(maxOf(tools.desk.drank, morning(now.toLocalDate())) + every, after + 1)
    val day = Instant.ofEpochMilli(wanted).atZone(zone)
    val enough = (tools.desk.water[day.toLocalDate().toEpochDay()] ?: 0) >= tile[WATER_GOAL].toInt()
    val at = if (enough || day.hour >= 22) morning(day.toLocalDate().plusDays(1)) + every else wanted
    return at to Ring("Water", "Time to drink water", sound = tile[WATER_SOUND] == "yes", sheet = false)
}

private fun Board.reminder(after: Long, zone: ZoneId) =
    (prayerNotices(after, zone) + meetingEnds(after) + listOfNotNull(waterReminder(after, zone))).minByOrNull { it.first }

private fun Board.since(now: Long) = maxOf(tools.desk.rang, now - LATE)

fun Board.reminderAt(now: Long, zone: ZoneId = ZoneId.systemDefault()) = reminder(since(now), zone)?.first

fun Board.reminded(now: Long, zone: ZoneId): Pair<Board, List<Ring>> {
    val (at, ring) = reminder(since(now), zone)?.takeIf { it.first <= now } ?: return this to emptyList()
    val desk = tools.desk.copy(rang = at, drank = if (ring.title == "Water") now else tools.desk.drank)
    val (board, more) = copy(tools = tools.copy(desk = desk)).reminded(now, zone)
    return board to listOf(ring) + more
}
