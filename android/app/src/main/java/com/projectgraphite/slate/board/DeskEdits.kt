package com.projectgraphite.slate.board

import com.projectgraphite.slate.link.wire
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.intOrNull

class Refused(message: String) : Exception(message)

val deskSettings = settings + Setting("Lock to Slate", "kiosk", "Lock to Slate", listOf("true" to "On", "false" to "Off"), { "${it.kiosk}" }) { copy(kiosk = it.toBoolean()) }

const val STACK_LIMIT = 12
private const val GONE = "That is no longer on the board"
private const val NO_FIT = "It does not fit there"

fun JsonObject.text(key: String): String = (this[key] as? JsonPrimitive)?.contentOrNull ?: throw Refused("The change is missing its $key")

private fun JsonObject.number(key: String): Int = (this[key] as? JsonPrimitive)?.intOrNull ?: throw Refused("The change is missing its $key")

private fun Board.page(id: String) = pages.firstOrNull { it.id == id } ?: throw Refused(GONE)

private fun Board.edited(id: String, edit: (Tile) -> Tile) = if (tileOf(id) == null) throw Refused(GONE) else changeTile(id, edit)

private fun <T> List<T>.moved(from: Int, to: Int) = toMutableList().apply { add(to.coerceIn(0, lastIndex), removeAt(from)) }

private fun Tile.changed(key: String, value: kotlinx.serialization.json.JsonElement?): Tile {
    if (key == "stack" && kind == Kind.STACK) return copy(stack = restacked(stack, value))
    if (key == "zones" && (kind == Kind.WORLD_CLOCK || kind == Kind.DIAL)) {
        val zones = (value as? JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.contentOrNull } ?: throw Refused("Choose cities from the list")
        return copy(zones = zones.distinct())
    }
    val chosen = (value as? JsonPrimitive)?.contentOrNull ?: throw Refused("That choice does not exist")
    return when {
        key == "name" -> copy(name = chosen.trim())
        key == "note" && (kind == Kind.NOTE || kind == Kind.QUOTE) -> copy(text = chosen)
        else -> {
            val option = (kind.options + COMMON).firstOrNull { it.key == key && (it.typed != null || it.choices.any { choice -> choice.first == chosen }) }
                ?: throw Refused("That choice does not exist")
            with(option, chosen)
        }
    }
}

private fun restacked(known: List<Tile>, value: kotlinx.serialization.json.JsonElement?): List<Tile> {
    val names = (value as? JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.contentOrNull } ?: throw Refused("Choose widgets from the list")
    if (names.size > STACK_LIMIT) throw Refused("A stack holds $STACK_LIMIT widgets")
    val left = known.toMutableList()
    return names.map { name ->
        val kind = Kind.entries.firstOrNull { it.name == name && it != Kind.STACK } ?: throw Refused("This tablet has no such widget")
        left.firstOrNull { it.kind == kind }?.also(left::remove) ?: Tile(kind = kind, x = 0, y = 0)
    }
}

fun Board.apply(op: JsonObject): Board = when (op.text("op")) {
    "setting" -> {
        val value = op.text("value")
        val setting = deskSettings.firstOrNull { it.key == op.text("key") && it.choices.any { choice -> choice.first == value } }
            ?: throw Refused("That setting does not exist on this tablet")
        copy(preferences = setting.write(preferences, value))
    }

    "option" -> edited(op.text("tile")) { it.changed(op.text("key"), op["value"]) }

    "add" -> {
        val page = page(op.text("page"))
        val kind = Kind.entries.firstOrNull { it.name == op.text("kind") } ?: throw Refused("This tablet has no such widget")
        page.roomFor(kind)?.let { update(page.with(it)) } ?: insert(Page(name = kind.title, tiles = listOf(Tile(kind = kind, x = 0, y = 0))), page.id)
    }

    "move" -> {
        val page = page(op.text("page"))
        val tile = page.tiles.firstOrNull { it.id == op.text("tile") } ?: throw Refused(GONE)
        update(page.move(tile, op.number("x"), op.number("y")) ?: throw Refused(NO_FIT))
    }

    "resize" -> {
        val page = page(op.text("page"))
        val tile = page.tiles.firstOrNull { it.id == op.text("tile") } ?: throw Refused(GONE)
        val sized = tile.copy(w = op.number("w"), h = op.number("h"))
        if (!page.accepts(sized)) throw Refused(NO_FIT)
        update(page.with(sized))
    }

    "delete" -> {
        val page = page(op.text("page"))
        update(page.copy(tiles = page.tiles.filter { it.id != op.text("tile") }))
    }

    "page.add" -> insert(Page(name = op.text("name")), page(op.text("after")).id)

    "page.rename" -> update(page(op.text("page")).copy(name = op.text("name").trim().ifEmpty { throw Refused("Give the page a name") }))

    "page.icon" -> update(page(op.text("page")).copy(icon = op.text("icon")))

    "page.move" -> copy(pages = pages.moved(pages.indexOf(page(op.text("page"))), op.number("to")))

    "page.duplicate" -> {
        val page = page(op.text("page"))
        insert(page.copy(id = newId(), name = "${page.name} copy", tiles = page.tiles.map(Tile::renewed)), page.id)
    }

    "reset" -> copy(pages = defaultBoard().pages)

    "page.delete" -> {
        if (pages.size < 2) throw Refused("The last page stays")
        val page = page(op.text("page"))
        copy(pages = pages - page)
    }

    "key.put" -> {
        val key = try {
            wire.decodeFromJsonElement<DeckKey>(op["key"] ?: throw Refused("The change is missing its key"))
        } catch (_: SerializationException) {
            throw Refused("The key is not complete")
        }
        edited(op.text("tile")) { tile ->
            if (tile.keys.any { it.id == key.id }) tile.copy(keys = tile.keys.map { if (it.id == key.id) key else it })
            else tile.copy(keys = tile.keys + key)
        }
    }

    "keys.customise" -> edited(op.text("tile")) { it.copy(keys = customised(it.keys, op.text("set"))) }

    "key.move" -> edited(op.text("tile")) { tile ->
        val from = tile.keys.indexOfFirst { it.id == op.text("key") }
        if (from < 0) throw Refused(GONE)
        tile.copy(keys = tile.keys.moved(from, op.number("to")))
    }

    "key.delete" -> edited(op.text("tile")) { tile -> tile.copy(keys = tile.keys.filter { it.id != op.text("key") }) }

    else -> throw Refused("Update Slate on the tablet to make this change")
}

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
