package com.projectgraphite.slate.widgets

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Listing
import com.projectgraphite.slate.link.volumeOf
import com.projectgraphite.slate.link.wire
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.decodeFromJsonElement

private fun volumeKey(label: String, icon: String, step: Int) = Ready("Music", label, icon, does("media.nudge", "step" to JsonPrimitive(step)), topics = { listOf(media, sound, spotify) }) {
    val media by link.topics.media.value.collectAsStateWithLifecycle()
    val sound by link.topics.sound.value.collectAsStateWithLifecycle()
    val spotify by link.topics.spotify.value.collectAsStateWithLifecycle()
    media?.let { volumeOf(it.app, sound, spotify) }?.let { Face(note = "$it%") }
}

val playerKeys = listOf(
    Ready("Music", "Like this song", "heart", does("spotify.like"), topics = { listOf(spotify) }) {
        val spotify by link.topics.spotify.value.collectAsStateWithLifecycle()
        spotify?.let { if (it.liked) Face(on = true, label = "Liked", note = it.title) else Face(note = it.title) }
    },
    Ready("Music", "Shuffle", "shuffle", does("media.shuffle"), topics = { listOf(media) }) {
        val media by link.topics.media.value.collectAsStateWithLifecycle()
        media?.shuffle?.let { Face(on = it, note = if (it) "On" else "Off") }
    },
    Ready("Music", "Repeat", "repeat", does("media.repeat"), topics = { listOf(media) }) {
        val media by link.topics.media.value.collectAsStateWithLifecycle()
        when (media?.repeat) {
            "track" -> Face(on = true, icon = "repeatOne", note = "This song")
            "list" -> Face(on = true, note = "All")
            "none" -> Face(note = "Off")
            else -> null
        }
    },
    volumeKey("Player louder", "volumeUp", 5),
    volumeKey("Player quieter", "volumeDown", -5),
)

@Composable
fun playlistKeys(): List<Ready> {
    val slate = LocalSlate.current
    val keys by produceState(emptyList<Ready>()) {
        value = try {
            wire.decodeFromJsonElement<Listing>(slate.link.act("spotify.playlists")).items
                .map { Ready("Play a playlist", it.title, "music", does("spotify.play", "uri" to JsonPrimitive(it.uri))) }
        } catch (_: ActionFailed) {
            emptyList()
        }
    }
    return keys
}
