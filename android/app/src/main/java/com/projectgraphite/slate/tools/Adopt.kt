package com.projectgraphite.slate.tools

import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.TIMER_SHOWS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.link.wire
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject

private val RULES = setOf("rules", "comeBack")

private val MOVED = mapOf(
    Kind.WATER to setOf("goal", "glass", "remind", "sound"),
    Kind.PRAYER to setOf("method", "asr", "highLat", "notice", "at", "seen"),
    Kind.FOCUS to setOf("goal"),
    Kind.COUNTER to setOf("daily"),
)

private val Tile.moved get() = MOVED[kind].orEmpty().filter { it in options }

private val ON_PC = mapOf("pomodoro.toggle" to "pad.pomodoro.toggle", "stopwatch.toggle" to "pad.stopwatch.toggle", "water.add" to "pad.water.drink")

fun KeyAction.runs(wait: Int = 0): List<JsonObject>? = if (this is KeyAction.Steps) {
    steps.map { it.action.runs(it.wait) ?: return null }.flatten()
} else (request() ?: (this as? KeyAction.Tool)?.let { ON_PC[it.what] }?.let { KeyAction.Do(it) })?.let {
    listOf(buildJsonObject {
        put("act", it.act)
        put("with", it.with)
        put("wait", wait)
    })
}

fun Board.padOffer(now: Long): JsonObject? {
    val kept = tools.orEmpty().filterKeys { it !in RULES }
    if (kept.isEmpty() && tiles.none { it.moved.isNotEmpty() }) return null
    return buildJsonObject {
        put("now", now)
        put("tools", JsonObject(kept))
        putJsonObject("runs") {
            kept["timers"]?.jsonArray?.forEach { entry ->
                val timer = entry.jsonObject
                val then = timer["then"]?.let { wire.decodeFromJsonElement<KeyAction>(it) } ?: return@forEach
                then.runs()?.let { put((timer.getValue("id") as JsonPrimitive).content, JsonArray(it)) }
            }
        }
        chosen(Kind.WATER)?.let { options ->
            putJsonObject("water") {
                options["goal"]?.toIntOrNull()?.let { put("goal", it) }
                options["glass"]?.toIntOrNull()?.let { put("glass", it) }
                options["remind"]?.toIntOrNull()?.let { put("remind", it) }
                options["sound"]?.let { put("sound", it == "yes") }
            }
        }
        chosen(Kind.PRAYER)?.let { options ->
            putJsonObject("prayer") {
                options["method"]?.let { put("method", it) }
                options["asr"]?.let { put("asr", it) }
                options["highLat"]?.let { put("high", it) }
                options["notice"]?.let { put("notice", it) }
                options["at"]?.let { put("place", it) }
            }
        }
        chosen(Kind.FOCUS)?.get("goal")?.toIntOrNull()?.let { put("focusGoal", it) }
        putJsonObject("counters") {
            tiles.filter { it.kind == Kind.COUNTER }.forEach { put(it.id, it.options["daily"] != "no") }
        }
        putJsonObject("meetings") {
            tiles.filter { it.kind == Kind.TIMER && it[TIMER_SHOWS] == "meeting" }.forEach {
                putJsonObject(it.id) {
                    put("minutes", it.minutes)
                    put("name", it.name)
                }
            }
        }
    }
}

private fun Board.chosen(kind: Kind) = tiles.firstOrNull { it.kind == kind && it.moved.isNotEmpty() }?.options

fun Board.padAdopted(): Board {
    val rules = tools?.takeIf { !it["rules"]?.jsonArray.isNullOrEmpty() }?.filterKeys { it in RULES }
    return copy(
        tools = rules?.let(::JsonObject),
        pages = pages.map { page -> page.copy(tiles = page.tiles.map { it.cleared().copy(stack = it.stack.map { child -> child.cleared() }) }) },
    )
}

private fun Tile.cleared() = copy(options = options - moved.toSet())
