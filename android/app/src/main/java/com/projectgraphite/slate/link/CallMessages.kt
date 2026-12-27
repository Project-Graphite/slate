package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

@Serializable
data class Call(val id: String, val name: String, val place: String? = null, val sure: Boolean = true)

class CallTopics : TopicFamily() {
    val going = Topic("call", ListSerializer(Call.serializer()))
    override val all: List<Topic<*>> = listOf(going)
    override val shownBy: Map<Kind, List<Topic<*>>> = mapOf(Kind.PRIVACY to all)
    override val pace: Map<Topic<*>, Int> = mapOf(going to 2_000)
}
