package com.projectgraphite.slate.library

import android.content.ComponentName
import android.content.Context
import android.graphics.Bitmap
import android.media.MediaMetadata
import android.media.session.MediaController
import android.media.session.MediaSession
import android.media.session.MediaSessionManager
import android.media.session.PlaybackState
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.service.notification.NotificationListenerService
import androidx.core.app.NotificationManagerCompat
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow

class MediaAccess : NotificationListenerService()

data class QueuedSong(val id: Long, val title: String, val sub: String, val playing: Boolean)

data class TabletSong(
    val app: String,
    val title: String,
    val artist: String,
    val art: Bitmap?,
    val playing: Boolean,
    val position: Long,
    val since: Long,
    val speed: Float,
    val duration: Long,
    val actions: Long,
    val queue: List<QueuedSong>,
    val controls: MediaController.TransportControls?,
) {
    fun can(action: Long) = actions and action != 0L

    fun positionAt(now: Long): Long {
        val moved = if (playing) ((now - since).coerceAtLeast(0) * speed).toLong() else 0
        return if (duration > 0) (position + moved).coerceIn(0, duration) else (position + moved).coerceAtLeast(0)
    }
}

fun <T> chosenSession(sessions: List<T>, own: String, app: (T) -> String, playing: (T) -> Boolean): T? {
    val others = sessions.filter { app(it) != own }
    return others.firstOrNull(playing) ?: others.firstOrNull()
}

fun mayReadPlayers(context: Context) = context.packageName in NotificationManagerCompat.getEnabledListenerPackages(context)

private val MediaController.isPlaying get() = playbackState?.state == PlaybackState.STATE_PLAYING

private fun song(context: Context, controller: MediaController): TabletSong {
    val about = controller.metadata
    val state = controller.playbackState
    val packages = context.packageManager
    val app = packages.getApplicationLabel(packages.getApplicationInfo(controller.packageName, 0)).toString()
    return TabletSong(
        app,
        about?.getString(MediaMetadata.METADATA_KEY_TITLE).orEmpty(),
        about?.getString(MediaMetadata.METADATA_KEY_ARTIST).orEmpty(),
        about?.getBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART) ?: about?.getBitmap(MediaMetadata.METADATA_KEY_ART),
        controller.isPlaying,
        state?.position ?: 0,
        state?.lastPositionUpdateTime?.takeIf { it > 0 } ?: SystemClock.elapsedRealtime(),
        state?.playbackSpeed ?: 1f,
        about?.getLong(MediaMetadata.METADATA_KEY_DURATION) ?: 0,
        state?.actions ?: 0,
        controller.queue.orEmpty().map { item: MediaSession.QueueItem ->
            QueuedSong(item.queueId, item.description.title?.toString().orEmpty(), item.description.subtitle?.toString().orEmpty(), item.queueId == state?.activeQueueItemId)
        },
        controller.transportControls,
    )
}

fun tabletSongs(context: Context): Flow<TabletSong?> = callbackFlow {
    val manager = context.getSystemService(MediaSessionManager::class.java)
    val listener = ComponentName(context, MediaAccess::class.java)
    val handler = Handler(Looper.getMainLooper())
    var watched = emptyList<MediaController>()
    lateinit var watcher: MediaController.Callback
    fun tell() {
        trySend(chosenSession(watched, context.packageName, { it.packageName }, { it.isPlaying })?.let { song(context, it) })
    }
    fun follow(sessions: List<MediaController>) {
        watched.forEach { it.unregisterCallback(watcher) }
        watched = sessions
        watched.forEach { it.registerCallback(watcher, handler) }
        tell()
    }
    watcher = object : MediaController.Callback() {
        override fun onPlaybackStateChanged(state: PlaybackState?) = tell()
        override fun onMetadataChanged(metadata: MediaMetadata?) = tell()
        override fun onQueueChanged(queue: MutableList<MediaSession.QueueItem>?) = tell()
        override fun onSessionDestroyed() = follow(manager.getActiveSessions(listener))
    }
    val changes = MediaSessionManager.OnActiveSessionsChangedListener { follow(it.orEmpty()) }
    manager.addOnActiveSessionsChangedListener(changes, listener, handler)
    follow(manager.getActiveSessions(listener))
    awaitClose {
        manager.removeOnActiveSessionsChangedListener(changes)
        watched.forEach { it.unregisterCallback(watcher) }
    }
}
