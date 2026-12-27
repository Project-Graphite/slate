package com.projectgraphite.slate.link

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
data class Player(val id: String, val app: String = "", val title: String = "", val artist: String = "", val playing: Boolean = false)

@Serializable
data class Entry(
    @SerialName("Kind") val kind: String = "track",
    @SerialName("Uri") val uri: String = "",
    @SerialName("Uid") val uid: String = "",
    @SerialName("Title") val title: String = "",
    @SerialName("Sub") val sub: String = "",
    @SerialName("Cover") val cover: String = "",
    @SerialName("Active") val active: Boolean = false,
)

@Serializable
data class Listing(
    @SerialName("Items") val items: List<Entry> = emptyList(),
    @SerialName("Next") val next: Int = 0,
    @SerialName("Play") val play: String? = null,
)

@Serializable
data class Spotify(
    val full: Boolean = false,
    val own: Boolean = false,
    val title: String = "",
    val cover: String = "",
    val liked: Boolean = false,
    val uri: String = "",
    val volume: Int = 0,
    val savedIn: List<String>? = null,
    val queue: List<Entry> = emptyList(),
    val why: String? = null,
    val fix: Fix? = null,
) {
    val reached get() = why == null
}

@Serializable
data class LyricLine(val text: String = "", val at: Long = 0)

@Serializable
data class Lyrics(val song: String = "", val status: String = "", val synced: Boolean = false, val lines: List<LyricLine> = emptyList())

fun Sound.playerOf(app: String) = apps.firstOrNull { it.name.equals(app, ignoreCase = true) || it.name.endsWith(" $app", ignoreCase = true) }

fun volumeOf(app: String, sound: Sound?, spotify: Spotify?) = spotify?.takeIf { it.full && app == "Spotify" }?.volume ?: sound?.playerOf(app)?.volume

fun savedLabel(playlists: List<String>) = when (playlists.size) {
    0 -> "Add to playlist"
    1 -> playlists.single()
    else -> "${playlists.size} playlists"
}

fun Lyrics.lineAt(position: Long) = if (synced) lines.indexOfLast { it.at <= position } else -1
