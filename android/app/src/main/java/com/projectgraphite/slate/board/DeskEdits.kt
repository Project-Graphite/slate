package com.projectgraphite.slate.board

import kotlinx.serialization.SerializationException

class Refused(message: String) : Exception(message)

val deskSettings = settings + Setting(LOCKS, "kiosk", "Lock to Slate", listOf("true" to "On", "false" to "Off"), Way.SWITCH, read = { "${it.kiosk}" }) { copy(kiosk = it.toBoolean()) }

const val STACK_LIMIT = 12

fun importedBoard(text: String): Board {
    val board = try {
        decodeBoard(text)
    } catch (_: SerializationException) {
        throw Refused("That file is not a Slate layout")
    } catch (_: IllegalArgumentException) {
        throw Refused("That file is not a Slate layout")
    }
    val ids = board.pages.map { it.id } + board.tiles.map { it.id }
    if (board.pages.isEmpty() || ids.size != ids.toSet().size || board.pages.any { page -> !page.tiles.all(page::accepts) }) {
        throw Refused("That layout has widgets that do not fit the grid")
    }
    return board
}
