package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.serializer

@Serializable
data class NewsItem(
    val id: String = "",
    val source: String = "",
    val group: String = "",
    val kind: String = "",
    val title: String = "",
    val at: Long = 0,
    val meta: String = "",
    val picture: Boolean = false,
    val link: Boolean = false,
    val read: Boolean = false,
)

@Serializable
data class News(val setup: Boolean = false, val items: List<NewsItem> = emptyList(), val errors: List<String> = emptyList())

@Serializable
data class Article(
    val title: String = "",
    val source: String = "",
    val at: Long = 0,
    val meta: String = "",
    val paragraphs: List<String> = emptyList(),
    val why: String? = null,
)

@Serializable
data class Snapshot(val jpeg: String = "")

class WebTopics : TopicFamily() {
    val news = Topic("news", News.serializer())

    override val all = listOf<Topic<*>>(news)
    override val shownBy = mapOf<Kind, List<Topic<*>>>(
        Kind.NEWS to listOf(news),
    )
    override val pace = mapOf<Topic<*>, Int>(news to 30_000)
    override val kept = setOf<Topic<*>>(news)
}
