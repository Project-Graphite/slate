package com.projectgraphite.slate.link

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull

@Serializable
data class ModFilter(val key: String, val title: String = "", val all: String = "All", val choices: List<List<String>> = emptyList())

@Serializable
data class ModWidgetKind(val id: String, val name: String = "", val about: String = "", val icon: String = "", val width: Int = 4, val height: Int = 4, val filters: List<ModFilter> = emptyList())

@Serializable
data class LiveMod(val id: String, val name: String = "", val icon: String = "", val widgets: List<ModWidgetKind> = emptyList())

@Serializable
data class Mods(val mods: List<LiveMod> = emptyList()) {
    fun of(id: String) = mods.firstOrNull { it.id == id }
}

@Serializable
data class ModButton(
    val title: String,
    val icon: String = "",
    val press: JsonElement? = null,
    val open: JsonElement? = null,
    val strong: Boolean = false,
    val danger: Boolean = false,
    val hold: Boolean = false,
    val confirm: String? = null,
    val replies: Boolean = false,
)

sealed interface ModRow {
    val of: Map<String, String>?
}

@Serializable
data class HeadRow(val head: String, val note: String = "", override val of: Map<String, String>? = null) : ModRow

@Serializable
data class LineRow(
    val title: String,
    val sub: String = "",
    val note: String = "",
    val value: String = "",
    val icon: String = "",
    val tone: String = "",
    val bar: Float? = null,
    val mark: Float? = null,
    val open: JsonElement? = null,
    val press: JsonElement? = null,
    val buttons: List<ModButton> = emptyList(),
    override val of: Map<String, String>? = null,
) : ModRow

@Serializable
data class TextRow(val text: String, @SerialName("as") val look: String = "plain", override val of: Map<String, String>? = null) : ModRow

@Serializable
data class ModNumber(val name: String = "", val value: JsonPrimitive? = null)

@Serializable
data class NumbersRow(val numbers: List<ModNumber>, override val of: Map<String, String>? = null) : ModRow

@Serializable
data class ModBar(val name: String = "", val value: Double = 0.0, val said: String = "", val open: JsonElement? = null)

@Serializable
data class BarsRow(val bars: List<ModBar>, override val of: Map<String, String>? = null) : ModRow

@Serializable
data class ModWrite(val hint: String = "", val lines: Int = 1, val send: String = "Send", val press: JsonElement? = null)

@Serializable
data class WriteRow(val write: ModWrite, override val of: Map<String, String>? = null) : ModRow

@Serializable
data class ModPick(val id: String, val title: String = "", val sub: String = "")

@Serializable
data class ModChoose(val id: String, val many: Boolean = false, val from: List<ModPick> = emptyList(), val own: Boolean = false)

@Serializable
data class ChooseRow(val choose: ModChoose, override val of: Map<String, String>? = null) : ModRow

private val rowShapes: List<Pair<String, (JsonObject) -> ModRow?>> = listOf(
    "head" to { it.understood<HeadRow>() },
    "title" to { it.understood<LineRow>() },
    "text" to { it.understood<TextRow>() },
    "numbers" to { it.understood<NumbersRow>() },
    "bars" to { it.understood<BarsRow>() },
    "write" to { it.understood<WriteRow>() },
    "choose" to { it.understood<ChooseRow>() },
)

private fun row(element: JsonElement): ModRow? = (element as? JsonObject)?.let { found -> rowShapes.firstOrNull { it.first in found }?.second?.invoke(found) }

@Serializable
data class ModView(
    val title: String? = null,
    val note: String = "",
    val empty: String = "",
    val problem: String? = null,
    val again: Long? = null,
    val rows: List<JsonElement> = emptyList(),
    val buttons: List<ModButton> = emptyList(),
    val now: Boolean = false,
) {
    fun shown(filters: Map<String, String>): List<ModRow> {
        val kept = rows.mapNotNull(::row).filter { row -> filters.all { (key, value) -> row.of?.let { it[key] == value } ?: true } }
        return kept.filterIndexed { at, row -> row !is HeadRow || kept.getOrNull(at + 1).let { it != null && it !is HeadRow } }
    }
}

@Serializable
data class ModNotice(
    val id: JsonPrimitive,
    val mod: String,
    val title: String = "",
    val text: String = "",
    val icon: String = "",
    val until: Long? = null,
    val open: JsonElement? = null,
    val buttons: List<ModButton> = emptyList(),
    val away: JsonElement? = null,
    val choices: List<String> = emptyList(),
    val quiet: Boolean = false,
) {
    val name get() = "$mod/${id.content}"
}

@Serializable
data class Asking(val asking: List<JsonElement> = emptyList()) {
    val notices get() = asking.mapNotNull { it.understood<ModNotice>() }
}

class PressReply(val say: String? = null, val view: ModView? = null, val close: Boolean = false)

fun pressReply(done: JsonElement) = if (done !is JsonObject) PressReply() else PressReply(
    (done["say"] as? JsonPrimitive)?.contentOrNull?.ifEmpty { null },
    done["view"]?.understood<ModView>(),
    (done["close"] as? JsonPrimitive)?.booleanOrNull == true,
)

fun filtersOf(written: String) = written.split('&').mapNotNull { pair ->
    pair.split('=', limit = 2).takeIf { it.size == 2 && it[1].isNotEmpty() }?.let { it[0] to it[1] }
}.toMap()

fun written(filters: Map<String, String>) = filters.entries.joinToString("&") { "${it.key}=${it.value}" }
