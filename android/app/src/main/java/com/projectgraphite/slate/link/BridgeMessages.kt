package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable

@Serializable
data class Dictation(val running: Boolean = false)

class BridgeTopics : TopicFamily() {
    val dictation = Topic("dictation", Dictation.serializer())
    override val all: List<Topic<*>> = listOf(dictation)
    override val shownBy = emptyMap<Kind, List<Topic<*>>>()
    override val pace = mapOf<Topic<*>, Int>(dictation to 1_000)
}
