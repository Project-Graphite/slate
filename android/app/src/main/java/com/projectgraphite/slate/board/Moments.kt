package com.projectgraphite.slate.board

import com.projectgraphite.slate.link.Topics

const val MOST_MOMENTS = 5

enum class Moment(val title: String, val icon: String) {
    ANSWER("Answer", "question"),
    MUTE("Mute", "mic"),
    LEAVE("Leave call", "callEnd"),
    FILM("Play or pause", "play"),
    COUCH("Couch remote", "couch"),
    CLIP("Save clip", "replay"),
    DRIVE("Eject", "eject"),
    DOWNLOAD("Open download", "download"),
    GAME_PAGE("Game page", "game"),
    GUIDE("Game guides", "guide"),
}

enum class GameView { NONE, SHOWN, WAITING }

private fun String.letters() = lowercase().filter(Char::isLetterOrDigit)

fun String.sameNameAs(other: String) = letters().let { it.isNotEmpty() && it == other.letters() }

val Topics.calling: Boolean get() = now(discord)?.call != null || now(privacy)?.mic.orEmpty().isNotEmpty()

fun Topics.moments(needs: List<Need>, page: GameView, opened: Set<String> = emptySet()): List<Moment> {
    val matters = needs.map(Need::matter).toSet()
    val inCall = Matter.CALL in matters || Matter.LISTENING in matters && now(calls.going).orEmpty().any { it.sure }
    val playing = Matter.GAME in matters
    return Moment.entries.filter { moment ->
        when (moment) {
            Moment.ANSWER -> Matter.REQUEST in matters
            Moment.MUTE, Moment.LEAVE -> inCall && page != GameView.SHOWN
            Moment.FILM, Moment.COUCH -> Matter.COUCH in matters
            Moment.CLIP -> playing && page != GameView.SHOWN && now(capture)?.run { running && replay } == true
            Moment.DRIVE -> Matter.DRIVE in matters
            Moment.DOWNLOAD -> Matter.DOWNLOADS in matters && arrivals.any { it.opens && it.id !in opened }
            Moment.GAME_PAGE -> playing && page == GameView.WAITING
            Moment.GUIDE -> playing && now(games)?.running?.id != null
        }
    }
}

fun Topics.following(dock: Boolean, page: Boolean, slow: Boolean): Map<String, Int> {
    if (!dock && !page) return emptyMap()
    val playing = now(games)?.running != null
    return buildMap {
        put(games.key, 5_000)
        if (dock) listOf(front, privacy, discord, downloads, plugged).forEach { put(it.key, 2_000) }
        if (dock && calling) listOf(calls.going, sound).forEach { put(it.key, 2_000) }
        if (dock && now(front)?.full == true) put(film.key, 1_000)
        if (playing) put(capture.key, 2_000)
        if (playing && page) {
            listOf(front, privacy, discord, stats, calls.going).forEach { put(it.key, 2_000) }
            put(sound.key, 500)
            put(people.steam.key, 60_000)
        }
    }.mapValues { (_, every) -> if (slow) every * 2 else every }
}
