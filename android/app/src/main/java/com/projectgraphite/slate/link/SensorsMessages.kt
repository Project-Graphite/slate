package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable

@Serializable
data class Fan(val name: String = "Fan", val rpm: Int = 0)

@Serializable
data class Cpu(
    val temp: Int? = null,
    val hottest: Int? = null,
    val watts: Int? = null,
    val fans: List<Fan> = emptyList(),
    val from: List<String> = emptyList(),
    val note: String? = null,
)

class SensorsTopics : TopicFamily() {
    val cpu = Topic("sensors", Cpu.serializer())
    override val all = listOf(cpu)
    override val shownBy = emptyMap<Kind, List<Topic<*>>>()
}
