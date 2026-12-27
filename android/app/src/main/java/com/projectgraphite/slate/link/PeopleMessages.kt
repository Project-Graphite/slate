package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable

@Serializable
data class SteamFriend(
    val id: String,
    val name: String = "",
    val state: Int = 0,
    val game: String? = null,
    val picture: String? = null,
    val seen: String? = null,
    val join: Boolean = false,
    val tell: Boolean = false,
)

@Serializable
data class SteamEvent(val id: String, val name: String = "", val kind: String = "", val game: String? = null, val at: String)

@Serializable
data class Steam(
    val state: String = "",
    val error: String? = null,
    val asking: Boolean = false,
    val total: Int = 0,
    val online: Int = 0,
    val friends: List<SteamFriend> = emptyList(),
    val activity: List<SteamEvent> = emptyList(),
)

@Serializable
data class SteamGame(val name: String = "", val minutes: Int = 0)

class PeopleTopics : TopicFamily() {
    val steam = Topic("steam", Steam.serializer())

    override val all = listOf(steam)
    override val shownBy = mapOf<Kind, List<Topic<*>>>(
        Kind.FRIENDS to listOf(steam),
    )
    override val pace = mapOf<Topic<*>, Int>(steam to 60_000)
}
