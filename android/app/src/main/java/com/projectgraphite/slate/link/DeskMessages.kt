package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.COLUMNS
import com.projectgraphite.slate.board.COMMON
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Option
import com.projectgraphite.slate.board.ROWS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.deskSettings
import com.projectgraphite.slate.board.defaultKeySet
import com.projectgraphite.slate.board.keySets
import com.projectgraphite.slate.ui.Icons
import com.projectgraphite.slate.ui.glyph
import com.projectgraphite.slate.widgets.Ready
import com.projectgraphite.slate.widgets.cityName
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.add
import kotlinx.serialization.json.addJsonArray
import kotlinx.serialization.json.addJsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject
import java.util.TimeZone

data class DeskScreen(val width: Int, val height: Int, val left: Float, val top: Float, val gridWidth: Float, val gridHeight: Float)

private val zones by lazy {
    TimeZone.getAvailableIDs()
        .filter { '/' in it && !it.startsWith("Etc/") && !it.startsWith("SystemV/") }
        .map { it to cityName(it) }
}

private fun pairs(choices: List<Pair<String, String>>) = JsonArray(choices.map { (value, label) -> JsonArray(listOf(JsonPrimitive(value), JsonPrimitive(label))) })

private fun field(key: String, title: String, kind: String, choices: List<Pair<String, String>> = emptyList()): JsonElement = buildJsonObject {
    put("key", key)
    put("title", title)
    put(kind, true)
    if (choices.isNotEmpty()) put("choices", pairs(choices))
}

private fun chosen(option: Option): JsonElement = buildJsonObject {
    put("key", option.key)
    put("title", option.title)
    if (option.typed != null) put("typed", option.typed) else put("choices", pairs(option.choices.toList()))
}

private fun fields(kind: Kind) = JsonArray(
    buildList {
        if (kind == Kind.NOTE) add(field("note", "Note", "text"))
        if (kind == Kind.QUOTE) add(field("note", "Your quotes, one a line", "text"))
        if (kind == Kind.DIAL) add(field("zones", "Another city (the last one counts)", "many", zones))
        if (kind == Kind.STACK) add(field("stack", "Widgets in this stack", "many", Kind.entries.filter { it != Kind.STACK }.map { it.name to it.title }))
        if (kind == Kind.WORLD_CLOCK) add(field("zones", "Cities", "many", zones))
        (kind.options + COMMON).forEach { add(chosen(it)) }
        add(field("name", "Name", "line"))
    },
)

private fun values(tile: Tile) = buildJsonObject {
    (tile.kind.options + COMMON).forEach { put(it.key, tile[it]) }
    put("name", tile.name)
    if (tile.kind == Kind.NOTE || tile.kind == Kind.QUOTE) put("note", tile.text)
    if (tile.kind == Kind.WORLD_CLOCK || tile.kind == Kind.DIAL) put("zones", JsonArray(tile.zones.map(::JsonPrimitive)))
    if (tile.kind == Kind.STACK) put("stack", JsonArray(tile.stack.map { JsonPrimitive(it.kind.name) }))
}

private fun title(tile: Tile) = tile.name.ifEmpty { if (tile.kind == Kind.STAT || tile.kind == Kind.GRAPH) tile.reading.title else tile.kind.title }

fun deskDocument(board: Board, shown: String, undo: Boolean, screen: DeskScreen, ready: List<Ready>, off: Set<Kind>): JsonObject = buildJsonObject {
    put("columns", COLUMNS)
    put("rows", ROWS)
    putJsonObject("screen") {
        put("width", screen.width)
        put("height", screen.height)
    }
    putJsonObject("grid") {
        put("left", screen.left)
        put("top", screen.top)
        put("width", screen.gridWidth)
        put("height", screen.gridHeight)
    }
    put("shown", shown)
    put("undo", undo)
    putJsonArray("pages") {
        board.pages.forEach { page ->
            addJsonObject {
                put("id", page.id)
                put("name", page.name)
                put("icon", page.glyph())
                putJsonArray("tiles") {
                    page.tiles.forEach { tile ->
                        addJsonObject {
                            put("id", tile.id)
                            put("kind", tile.kind.name)
                            put("x", tile.x)
                            put("y", tile.y)
                            put("w", tile.w)
                            put("h", tile.h)
                            put("title", title(tile))
                            put("values", values(tile))
                            if (tile.kind == Kind.KEYS || tile.kind == Kind.APP_KEYS) put("keys", wire.encodeToJsonElement(tile.keys))
                        }
                    }
                }
            }
        }
    }
    putJsonArray("kinds") {
        Kind.entries.forEach { kind ->
            addJsonObject {
                put("kind", kind.name)
                put("off", kind in off)
                put("title", kind.title)
                put("about", kind.about)
                put("group", kind.group.title)
                put("icon", kind.icon)
                put("minWidth", kind.minWidth)
                put("minHeight", kind.minHeight)
                put("keys", kind == Kind.KEYS || kind == Kind.APP_KEYS)
                put("sets", kind == Kind.APP_KEYS)
                put("options", fields(kind))
            }
        }
    }
    putJsonArray("settings") {
        deskSettings.forEach { setting ->
            addJsonObject {
                put("group", setting.group)
                put("key", setting.key)
                put("title", setting.title)
                put("choices", pairs(setting.choices))
                put("value", setting.read(board.preferences))
            }
        }
    }
    putJsonArray("sets") {
        (listOf(defaultKeySet) + keySets).forEach { set -> add(JsonArray(listOf(JsonPrimitive(set.id), JsonPrimitive(set.name)))) }
    }
    putJsonArray("catalogue") {
        ready.forEach { ready ->
            addJsonObject {
                put("group", ready.group)
                put("label", ready.label)
                put("icon", ready.icon)
                put("action", wire.encodeToJsonElement(ready.action))
            }
        }
    }
    putJsonObject("icons") { Icons.names.forEach { put(it, Icons.path(it)) } }
}
