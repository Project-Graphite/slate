package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

@Serializable
data class ServerPlayer(val id: String, val name: String = "", val product: String = "", val control: Boolean = false)

@Serializable
data class StreamChoice(val id: String, val title: String = "", val on: Boolean = false)

@Serializable
data class Queued(val id: String, val title: String = "", val sub: String = "", val art: String = "", val on: Boolean = false)

@Serializable
data class ServerPlaying(
    val player: String,
    val name: String = "",
    val user: String = "",
    val state: String = "",
    val title: String = "",
    val sub: String = "",
    val item: String = "",
    val art: String = "",
    val position: Long = 0,
    val duration: Long = 0,
    val at: Long? = null,
    val control: Boolean = false,
    val volume: Int? = null,
    val audio: List<StreamChoice> = emptyList(),
    val subtitles: List<StreamChoice> = emptyList(),
    val queue: List<Queued> = emptyList(),
)

@Serializable
data class ServerItem(
    val id: String,
    val title: String = "",
    val sub: String = "",
    val art: String = "",
    val open: Boolean = false,
    val play: Boolean = false,
    val progress: Double? = null,
)

@Serializable
data class MediaServer(
    val ready: Boolean = false,
    val why: String = "",
    val players: List<ServerPlayer> = emptyList(),
    val playing: List<ServerPlaying> = emptyList(),
    val continuing: List<ServerItem> = emptyList(),
    val next: List<ServerItem> = emptyList(),
    val latest: List<ServerItem> = emptyList(),
)

@Serializable
data class CameraSource(val id: String, val name: String = "", val moves: Boolean = false)

fun MediaServer.shownPlaying(chosen: String): ServerPlaying? =
    playing.firstOrNull { it.player == chosen }
        ?: playing.firstOrNull { it.name.equals(chosen, ignoreCase = true) }
        ?: playing.firstOrNull { it.state == "playing" }
        ?: playing.firstOrNull()

fun ServerPlaying.positionAt(pcNow: Long): Long {
    val moved = if (state == "playing" && at != null) (pcNow - at).coerceAtLeast(0) else 0
    return if (duration > 0) (position + moved).coerceIn(0, duration) else position + moved
}

@Serializable
data class SleepTimer(val ends: Long? = null)

class LibraryTopics : TopicFamily() {
    val sleep = Topic("sleeptimer", SleepTimer.serializer())
    val plex = Topic("plex", MediaServer.serializer())
    val jellyfin = Topic("jellyfin", MediaServer.serializer())
    val cameras = Topic("cameras", ListSerializer(CameraSource.serializer()))
    override val all = listOf(plex, jellyfin, cameras, sleep)
    override val shownBy = mapOf(Kind.PLEX to listOf(plex), Kind.JELLYFIN to listOf(jellyfin), Kind.CAMERA to listOf(cameras))
    override val pace: Map<Topic<*>, Int> = mapOf(plex to 2_000, jellyfin to 2_000, cameras to 10_000)
}
