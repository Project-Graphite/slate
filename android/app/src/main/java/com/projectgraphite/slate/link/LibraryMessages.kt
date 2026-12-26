package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable

@Serializable
data class SleepTimer(val ends: Long? = null)

class LibraryTopics : TopicFamily() {
    val sleep = Topic("sleeptimer", SleepTimer.serializer())
    override val all = listOf(sleep)
    override val shownBy = emptyMap<Kind, List<Topic<*>>>()
}
