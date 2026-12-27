package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable

@Serializable
data class Sensing(
    val wants: Set<String> = emptySet(),
    val signs: Set<String> = emptySet(),
    val glance: Boolean = false,
    val leaving: Boolean = false,
    val open: Boolean = false,
    val used: Long = 0,
    val tuned: Map<String, Int> = emptyMap(),
    val record: Boolean = false,
    val holding: List<Holding> = emptyList(),
    val rules: List<PcRule> = emptyList(),
)

@Serializable
data class LeavingNow(val ends: Long? = null, val trial: Boolean = false, val does: String = "", val blocked: String? = null)

@Serializable
data class LeavingTime(val value: Int, val title: String)

@Serializable
data class LeavingPart(val id: String, val title: String, val icon: String = "", val on: Boolean = false)

@Serializable
data class Leaving(
    val on: Boolean = false,
    val after: Int = 0,
    val times: List<LeavingTime> = emptyList(),
    val parts: List<LeavingPart> = emptyList(),
    val blocked: String? = null,
) {
    val words get() = "After ${times.firstOrNull { it.value == after }?.title.orEmpty()}: ${parts.filter { it.on }.joinToString(" · ") { it.title }.ifEmpty { "nothing is chosen" }}"
}

@Serializable
data class SenseChoice(val value: String, val title: String)

@Serializable
data class SenseSetting(val id: String, val title: String, val value: String, val choices: List<SenseChoice>)

@Serializable
data class Automation(
    val id: String,
    val group: String,
    val name: String,
    val about: String = "",
    val needs: List<String> = emptyList(),
    val on: Boolean = false,
    val covered: Boolean = false,
    val held: Boolean = false,
    val ran: RuleRan? = null,
    val blocked: String? = null,
    val settings: List<SenseSetting> = emptyList(),
)

@Serializable
data class SenseSensor(val id: String, val title: String, val tuned: Int = 3)

@Serializable
data class SenseHeard(val title: String, val at: Long)

@Serializable
data class SenseNow(
    val here: Boolean? = null,
    val gone: Long = 0,
    val seated: Long = 0,
    val states: List<String> = emptyList(),
) {
    val words get() = when (here) {
        null -> "Nobody is known to be at the desk"
        true -> "At the desk for ${seated / 60} min"
        false -> "Away for ${gone / 60} min"
    }
}

@Serializable
data class SensesState(
    val leaving: Leaving = Leaving(),
    val automations: List<Automation> = emptyList(),
    val sensors: List<SenseSensor> = emptyList(),
    val heard: List<SenseHeard> = emptyList(),
    val now: SenseNow = SenseNow(),
    val looking: Set<String> = emptySet(),
    val record: Boolean? = null,
)

class SensesTopics : TopicFamily() {
    val state = Topic("senses", SensesState.serializer())
    val sensing = Topic("sensing", Sensing.serializer())
    val leaving = Topic("leaving", LeavingNow.serializer())

    override val all = listOf(state, sensing, leaving)
    override val shownBy = mapOf(Kind.SENSES to listOf(state))
    override val pace = mapOf<Topic<*>, Int>(state to 2_000, sensing to 1_000, leaving to 250)
}
