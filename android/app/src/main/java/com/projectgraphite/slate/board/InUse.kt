package com.projectgraphite.slate.board

import androidx.compose.runtime.mutableStateMapOf
import com.projectgraphite.slate.link.Topic
import com.projectgraphite.slate.link.Topics
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged

enum class Use { SPARE, OPEN, BUSY }

data class Candidate(val tile: Tile, val use: Use)

data class Seat(val column: Int, val row: Int, val rows: Int)

val shownInUse = mutableStateMapOf<String, List<Tile>>()

private fun Board.own(kind: Kind, with: Map<String, String> = emptyMap(), fits: (Tile) -> Boolean = { tile -> with.all { (key, value) -> tile.options[key] == value } }) =
    tiles.firstOrNull { it.kind == kind && fits(it) } ?: Tile(id = "in-use-$kind${with.values.joinToString("") { "-$it" }}", kind = kind, x = 0, y = 0, options = with)

private fun Topics.clock(board: Board): Tile? {
    val clocks = pad.timers.value.value ?: return null
    val timer = clocks.timers.firstOrNull { it.running }
    return when {
        timer != null -> board.tileOf(timer.id) ?: Tile(id = timer.id, kind = Kind.TIMER, x = 0, y = 0)
        clocks.pomodoro.running -> board.own(Kind.TIMER, mapOf(TIMER_SHOWS.key to "pomodoro"))
        clocks.stopwatch.running -> board.own(Kind.TIMER, mapOf(TIMER_SHOWS.key to "stopwatch"))
        else -> clocks.meetings.entries.firstOrNull { it.value.running }?.let { board.tileOf(it.key) }
    }
}

private val Board.ofMods get() = tiles.filter { it.kind == Kind.MOD && '/' in it[MOD_WIDGET] }.distinctBy { it[MOD_WIDGET] }

fun Topics.deciding(board: Board): List<Topic<*>> =
    listOf(off, discord, studio.obs, pad.timers, capture, games, privacy, studio.players, media, front, sound, house.home) + board.ofMods.map { view(it[MOD_WIDGET]) }

fun Topics.decides(board: Board, shown: List<Tile>, dropped: Page, slow: Boolean): Map<String, Int> = when {
    shown.any { it.visible().kind == Kind.IN_USE } -> deciding(board).associate { it.key to if (slow) 10_000 else 2_000 }
    dropped.tiles.any { it.kind == Kind.IN_USE } -> listOf(discord, studio.obs).associate { it.key to 15_000 }
    else -> emptyMap()
}

fun Topics.candidates(board: Board): List<Candidate> = buildList {
    val discord = discord.value.value?.takeIf { it.ready }
    val obs = studio.obs.value.value?.takeIf { it.connected }
    val capture = capture.value.value?.takeIf { it.running }
    val media = media.value.value?.takeIf { it.title.isNotEmpty() }
    val keys = board.own(Kind.APP_KEYS)
    val program = front.value.value?.program.orEmpty()
    val apps = sound.value.value?.apps.orEmpty()
    fun offer(tile: Tile, busy: Boolean, open: Boolean = busy, spare: Boolean = false) {
        val use = if (busy) Use.BUSY else if (open) Use.OPEN else if (spare) Use.SPARE else return
        if (offers(tile.kind, off.value.value)) add(Candidate(tile, use))
    }
    clock(board)?.let { offer(it, true) }
    offer(board.own(Kind.DISCORD), discord?.call != null, discord != null)
    offer(board.own(Kind.OBS), obs != null && (obs.record.on || obs.stream.on), obs != null)
    offer(Tile(id = "in-use-capture", kind = Kind.KEYS, x = 0, y = 0, keys = recordingKeys), capture != null && (capture.recording || games.value.value?.running != null))
    offer(board.own(Kind.VOICE), discord?.call == null && privacy.value.value?.listening(board.preferences.quietApps).orEmpty().isNotEmpty())
    board.ofMods.forEach { offer(it, view(it[MOD_WIDGET]).value.value?.now == true) }
    offer(board.own(Kind.MEDIA), media?.playing == true, media != null)
    offer(board.own(Kind.RADIO), studio.players.value.value?.radios.orEmpty().any { it.playing })
    offer(keys, false, keySetOf(program, keys.keys).let { it.isNotEmpty() && (it != "discord" || discord == null) })
    offer(board.own(Kind.MIXER) { it[ONE_APP].isBlank() }.let { it.copy(options = it.options + (COMPACT.key to "yes")) }, false, apps.count { it.recent && it.name != "System sounds" } > 1, true)
    board.tiles.firstOrNull { it.kind == Kind.HOME_ASSISTANT }?.let { offer(it, false, house.home.value.value?.entities.orEmpty().isNotEmpty()) }
    offer(board.own(Kind.WINDOWS), false, spare = true)
}

fun Topics.inUse(board: Board): Flow<List<Candidate>> = combine(deciding(board).map { it.value }) { candidates(board) }.distinctUntilChanged()

class InUseRow {
    private var shown = emptyList<Tile>()

    fun show(found: List<Candidate>, columns: Int, room: Int, kept: Boolean, touched: Boolean): List<Tile> {
        if (touched) return shown
        val before = if (kept) shown.map(Tile::id) else emptyList()
        val best = found.sortedWith(compareByDescending<Candidate> { it.use == Use.BUSY }.thenByDescending { it.tile.id in before }.thenByDescending { it.use })
            .take(room).filterIndexed { at, one -> at < maxOf(columns, 2) || one.use != Use.SPARE || one.tile.id in before }.map(Candidate::tile)
        shown = best.sortedBy { tile -> before.indexOf(tile.id).takeIf { it >= 0 } ?: before.size }
        return shown
    }
}

fun seat(at: Int, count: Int, columns: Int): Seat {
    fun column(card: Int) = if (card < columns) card else columns - 1 - card % columns
    return Seat(column(at), at / columns, (0..<count).count { column(it) == column(at) })
}
