package com.projectgraphite.slate.link

import androidx.compose.ui.geometry.Rect
import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject

@Serializable
data class PcCondition(
    val kind: String = "",
    val name: String = "",
    val op: String = "",
    val value: Double? = null,
    val release: Double? = null,
    val arg: String = "",
    val not: Boolean = false,
    val of: List<PcCondition> = emptyList(),
) {
    val group get() = kind == "all" || kind == "any"

    fun isAbout(game: RunningGame, full: Boolean): Boolean = !not && when (kind) {
        "all", "any" -> of.any { it.isAbout(game, full) }
        "game" -> game.name.contains(name.trim(), ignoreCase = true)
        "app", "running" -> name.split('|').any { wanted -> game.programs.any { it.removeSuffix(".exe").equals(wanted.trim().lowercase().removeSuffix(".exe"), ignoreCase = true) } }
        "fullscreen" -> full
        else -> false
    }
}

@Serializable
data class PcStep(
    val kind: String = "",
    val label: String = "",
    val text: String = "",
    val level: String = "",
    val page: String = "",
    val device: String = "",
    val run: JsonElement? = null,
    val key: JsonElement? = null,
) {
    val words get() = when (kind) {
        "page" -> "Turn to ${label.ifEmpty { "a page" }}"
        "message" -> "Show “$text”"
        "notify" -> "Show in Windows “$text”"
        "dim" -> "Dim"
        "sound" -> "Play a sound"
        else -> label
    }
}

@Serializable
data class PcRule(
    val id: String = "",
    val name: String = "",
    val on: Boolean = true,
    val `when`: PcCondition? = null,
    val then: List<PcStep> = emptyList(),
    val after: List<PcStep> = emptyList(),
    val hold: Long = 0,
    val keep: Long? = null,
    val rest: Long = 0,
    val back: Boolean = true,
    val says: String = "",
    val blocked: String? = null,
    val ran: RuleRan? = null,
)

@Serializable
data class RuleRan(val at: Long, val why: String = "", val failed: String? = null)

@Serializable
data class RuleDevice(val id: String, val name: String)

@Serializable
data class Holding(val id: String, val since: Long, val fired: Long = 0, val detail: String = "")

@Serializable
data class RulesState(
    val paused: Long? = null,
    val devices: List<RuleDevice> = emptyList(),
    val wants: List<String> = emptyList(),
    val holding: List<Holding> = emptyList(),
    val rules: List<PcRule> = emptyList(),
) {
    val held get() = rules.filter { rule -> holding.any { it.id == rule.id } }

    fun turnFor(game: RunningGame, full: Boolean, mine: (PcStep) -> Boolean) =
        paused == null && rules.any { rule -> rule.on && rule.then.any { it.kind == "page" && mine(it) } && rule.`when`?.isAbout(game, full) == true }
}

@Serializable
data class ConditionKind(
    val id: String,
    val title: String,
    val name: String = "",
    val unit: String = "",
    val value: Double? = null,
    val ops: List<String> = emptyList(),
    val arg: String = "",
)

@Serializable
data class CommandState(
    val name: String,
    val confirm: Boolean = false,
    val terminal: Boolean = false,
    val range: List<Double>? = null,
    val value: Double? = null,
    val on: Boolean? = null,
    val running: Boolean = false,
    val ok: Boolean? = null,
    val at: Long = 0,
    val lines: List<String> = emptyList(),
)

@Serializable
data class Outputs(val commands: List<CommandState> = emptyList())

@Serializable
data class WindowSpot(
    val app: String,
    val screen: Int = 0,
    val part: List<Double> = emptyList(),
    val minimised: Boolean = false,
    val maximised: Boolean = false,
    val from: Int? = null,
)

fun WindowSpot.within(area: Rect): Rect {
    if (minimised) return Rect(area.bottomCenter, 0f)
    if (maximised || part.size < 4) return area
    val (x, y, wide, high) = part.map(Double::toFloat)
    return Rect(area.left + x * area.width, area.top + y * area.height, area.left + (x + wide) * area.width, area.top + (y + high) * area.height).intersect(area)
}

@Serializable
data class NamedLayout(val name: String, val windows: Int = 0, val places: List<WindowSpot> = emptyList())

@Serializable
data class ScreenShown(val name: String = "", val width: Int = 0, val height: Int = 0, val hertz: Int = 0, val scale: Int? = null, val x: Int = 0, val y: Int = 0)

@Serializable
data class ScreenProfile(val name: String, val screens: List<ScreenShown> = emptyList(), val now: Boolean = false)

@Serializable
data class PowerScheme(val id: String, val name: String, val active: Boolean = false, val strength: Int? = null) {
    val title get() = strength?.let(listOf("Saves power", "Balanced", "Fast", "Fastest")::getOrNull) ?: name
}

@Serializable
data class Desktops(val at: Int, val count: Int)

@Serializable
data class Profiles(
    val layouts: List<NamedLayout> = emptyList(),
    val displays: List<ScreenProfile> = emptyList(),
    val trial: Long? = null,
    val plans: List<PowerScheme> = emptyList(),
    val desktop: Desktops? = null,
    val areas: List<List<Int>> = emptyList(),
    val now: List<WindowSpot> = emptyList(),
)

@Serializable
data class PcChoice(val group: String, val label: String, val icon: String, val act: String, val with: JsonObject = JsonObject(emptyMap()))

class RoutinesTopics : TopicFamily() {
    val rules = Topic("rules", RulesState.serializer())
    val outputs = Topic("outputs", Outputs.serializer())
    val profiles = Topic("profiles", Profiles.serializer())

    override val all = listOf(rules, outputs, profiles)
    override val shownBy = mapOf(
        Kind.RULES to listOf(rules),
    )
    override val pace = mapOf<Topic<*>, Int>(rules to 1_000, outputs to 1_000, profiles to 3_000)
    override val kept = setOf<Topic<*>>(rules)
}
