package com.projectgraphite.slate.link

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import com.projectgraphite.slate.board.STYLES
import com.projectgraphite.slate.board.COMMON
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Option
import com.projectgraphite.slate.board.PAGE_LOOKS
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.READING
import com.projectgraphite.slate.board.Reading
import com.projectgraphite.slate.board.Way
import com.projectgraphite.slate.board.neededActions
import com.projectgraphite.slate.board.defaultBoard
import com.projectgraphite.slate.board.defaultKeySet
import com.projectgraphite.slate.board.deskSettings
import com.projectgraphite.slate.board.keySets
import com.projectgraphite.slate.board.needs
import com.projectgraphite.slate.board.screenSizes
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.board.templates
import com.projectgraphite.slate.board.uses
import com.projectgraphite.slate.ui.Icons
import com.projectgraphite.slate.ui.paletteFor
import com.projectgraphite.slate.widgets.Ready
import com.projectgraphite.slate.widgets.catalogue
import com.projectgraphite.slate.widgets.cityName
import com.projectgraphite.slate.widgets.appThere
import com.projectgraphite.slate.widgets.stagehandKeys
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.addJsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject
import java.util.Locale
import java.util.TimeZone

private val whole = Json { encodeDefaults = true }

fun zoneIds(): List<String> = TimeZone.getAvailableIDs().filter { '/' in it && !it.startsWith("Etc/") && !it.startsWith("SystemV/") }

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
    if (option.typed != null) put("typed", option.typed)
    else put("choices", pairs(option.choices.map { (value, label) -> (if (option === READING) stored(Reading.valueOf(value)) else value) to label }))
}

private fun stored(reading: Reading) = (wire.encodeToJsonElement(reading) as JsonPrimitive).content

private fun fields(kind: Kind, zones: List<Pair<String, String>>) = JsonArray(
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

private fun unnamed(element: JsonElement): JsonElement = when (element) {
    is JsonObject -> {
        val owned = "kind" in element || "action" in element || "tiles" in element
        JsonObject(element.filterKeys { !owned || it != "id" }.mapValues { unnamed(it.value) })
    }
    is JsonArray -> JsonArray(element.map(::unnamed))
    else -> element
}

private fun ready(ready: Ready, topics: Topics) = buildJsonObject {
    put("group", ready.group)
    put("label", ready.label)
    put("icon", ready.icon)
    put("action", wire.encodeToJsonElement(ready.action))
    put("uses", JsonArray(topics.uses(ready).map(::JsonPrimitive)))
}

fun readyKeys(keys: List<Ready>, topics: Topics = Topics()) = JsonArray(keys.map { ready(it, topics) })

private val Color.css get() = toArgb().let { "#%06x%02x".format(Locale.ROOT, it and 0xFFFFFF, it ushr 24) }

fun catalogue(zoneIds: List<String>): JsonObject = buildJsonObject {
    val zones = zoneIds.map { it to cityName(it) }
    val topics = Topics()
    putJsonArray("kinds") {
        Kind.entries.forEach { kind ->
            addJsonObject {
                put("kind", kind.name)
                put("title", kind.title)
                put("uses", JsonArray(topics.uses(kind).map(::JsonPrimitive)))
                put("about", kind.about)
                put("group", kind.group.title)
                put("icon", kind.icon)
                put("width", kind.width)
                put("height", kind.height)
                put("minWidth", kind.minWidth)
                put("minHeight", kind.minHeight)
                put("keys", kind == Kind.KEYS || kind == Kind.APP_KEYS)
                put("sets", kind == Kind.APP_KEYS)
                topics.shows(kind).firstOrNull()?.let { put("topic", it.key) }
                neededActions[kind]?.let { put("action", it) }
                put("wants", JsonArray(needs(kind).map(::JsonPrimitive)))
                put("options", fields(kind, zones))
            }
        }
    }
    putJsonArray("settings") {
        deskSettings.forEach { setting ->
            addJsonObject {
                put("group", setting.part.area)
                put("part", setting.part.title)
                put("key", setting.key)
                put("title", setting.title)
                put("choices", pairs(setting.choices))
                setting.typed?.let { put("typed", it) }
                put("way", setting.way.name.lowercase())
                if (setting.only.isNotEmpty()) put("only", JsonArray(setting.only.map(::JsonPrimitive)))
                setting.together?.let { put("together", it) }
                if (setting.way == Way.THEME || setting.way == Way.ACCENT) putJsonObject("colours") {
                    setting.choices.forEach { (id) ->
                        val look = paletteFor(setting.write(Preferences(), id))
                        put(id, JsonArray(listOf(look.background, look.surface, look.ink, look.accent).map { JsonPrimitive(it.css) }))
                    }
                }
            }
        }
    }
    put("preferences", whole.encodeToJsonElement(Preferences()))
    put("looks", JsonArray(PAGE_LOOKS.map { JsonPrimitive(it.key) }))
    putJsonArray("styles") {
        STYLES.forEach { (title, look) ->
            addJsonObject {
                put("title", title)
                put("set", JsonObject(look.mapValues { JsonPrimitive(it.value) }))
            }
        }
    }
    putJsonArray("templates") {
        templates.forEach { template ->
            addJsonObject {
                put("id", template.id)
                put("title", template.title)
                put("about", template.about)
                put("icon", template.icon)
                put("needs", JsonArray(template.needs.map(::JsonPrimitive)))
                put("tiles", unnamed(wire.encodeToJsonElement(template.tiles)))
            }
        }
    }
    putJsonObject("defaults") {
        put("wide", unnamed(wire.encodeToJsonElement(defaultBoard().pages)))
        put("phone", unnamed(wire.encodeToJsonElement(defaultBoard(phone = true).pages)))
    }
    putJsonArray("sets") {
        (listOf(defaultKeySet) + keySets).forEach { set ->
            addJsonObject {
                put("id", set.id)
                put("name", set.name)
                put("keys", unnamed(wire.encodeToJsonElement(set.keys)))
            }
        }
    }
    putJsonArray("sizes") {
        screenSizes.forEach { size ->
            addJsonObject {
                put("name", size.name)
                put("width", size.width)
                put("height", size.height)
            }
        }
    }
    putJsonObject("icons") { Icons.names.forEach { put(it, Icons.path(it)) } }
    put("ready", readyKeys(catalogue.filter { it !in stagehandKeys && appThere(it.action, null, null) }, topics))
}
