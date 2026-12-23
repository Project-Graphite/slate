package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable

@Serializable
data class Sensing(
    val wants: Set<String> = emptySet(),
    val tuned: Map<String, Int> = emptyMap(),
    val holding: List<Holding> = emptyList(),
    val rules: List<PcRule> = emptyList(),
)

@Serializable
data class Automation(
    val id: String,
    val group: String,
    val name: String,
    val about: String = "",
    val needs: List<String> = emptyList(),
    val on: Boolean = false,
    val held: Boolean = false,
    val ran: RuleRan? = null,
    val blocked: String? = null,
)

@Serializable
data class SenseSensor(val id: String, val title: String, val tuned: Int = 3)

@Serializable
data class SenseHeard(val title: String, val detail: String = "", val at: Long)

@Serializable
data class SenseNow(
    val here: Boolean? = null,
    val gone: Long = 0,
    val seated: Long = 0,
    val lux: Double? = null,
    val noise: Double? = null,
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
    val automations: List<Automation> = emptyList(),
    val sensors: List<SenseSensor> = emptyList(),
    val heard: List<SenseHeard> = emptyList(),
    val now: SenseNow = SenseNow(),
    val looking: Set<String> = emptySet(),
)

class SensesTopics : TopicFamily() {
    val state = Topic("senses", SensesState.serializer())
    val sensing = Topic("sensing", Sensing.serializer())

    override val all = listOf(state, sensing)
    override val shownBy = mapOf(Kind.SENSES to listOf(state))
    override val pace = mapOf<Topic<*>, Int>(state to 2_000, sensing to 1_000)
}
