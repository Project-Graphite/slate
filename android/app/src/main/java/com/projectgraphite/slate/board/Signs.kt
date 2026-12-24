package com.projectgraphite.slate.board

import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.library.Extra
import com.projectgraphite.slate.link.Topic
import com.projectgraphite.slate.link.Topics
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flowOf

private const val HOT_CPU = 90
private const val HOT_GPU = 85

enum class Sign(val caption: String) { ON("On now"), WORKS("Working"), MOUSE("The mouse is here"), CALLS("Needs you") }

class Signal<T : Any>(val source: StateFlow<T?>, val topic: String? = null, private val read: (T) -> Sign?) {
    val sign get() = source.value?.let(read)
}

private fun <T : Any> Topic<T>.tells(read: (T) -> Sign?) = listOf(Signal(value, key, read))

private fun on(holds: Boolean) = Sign.ON.takeIf { holds }

fun Topics.signals(kind: Kind): List<Signal<*>> = when (kind) {
    Kind.AGENTS -> agents.tells { known ->
        when {
            known.requests.isNotEmpty() || known.sessions.any { it.state.startsWith("needs_") && it.snoozedUntil == null } -> Sign.CALLS
            known.sessions.any { it.state == "working" || it.state == "starting" } -> Sign.WORKS
            else -> null
        }
    }
    Kind.TIMER -> pad.timers.tells { if (it.ringing.isNotEmpty()) Sign.CALLS else Sign.WORKS.takeIf { _ -> it.timing } }
    Kind.JOBS -> routines.jobs.tells { known -> Sign.WORKS.takeIf { known.jobs.any { it.running && !it.server } } }
    Kind.PRINTERS -> house.printers.tells { known -> if (known.printers.any { it.paused }) Sign.CALLS else Sign.WORKS.takeIf { known.printers.any { it.printing } } }
    Kind.GRAPH, Kind.PROCESSES -> stats.tells { Sign.CALLS.takeIf { _ -> (it.cpuTemp ?: 0) >= HOT_CPU || (it.gpu?.temp ?: 0) >= HOT_GPU } }
    Kind.MEDIA, Kind.LYRICS -> media.tells { on(it.playing) }
    Kind.PLEX -> library.plex.tells { known -> on(known.playing.any { it.state == "playing" }) }
    Kind.JELLYFIN -> library.jellyfin.tells { known -> on(known.playing.any { it.state == "playing" }) }
    Kind.DISCORD -> discord.tells { on(it.call != null) }
    Kind.OBS -> studio.obs.tells { on(it.record.on || it.stream.on) }
    Kind.PRIVACY -> privacy.tells { on(it.mic.isNotEmpty() || !it.camera.isNullOrEmpty()) }
    else -> emptyList()
}

private fun Slate.signals(page: Page): List<Signal<*>> = page.tiles.flatMap(Tile::withStacked).flatMap {
    when (it.kind) {
        Kind.EXTRA_SCREEN -> listOf(Signal(extraScreen.state) { now -> on(now is Extra.On) }, Signal(extraScreen.mouse) { here -> Sign.MOUSE.takeIf { here } })
        Kind.LISTEN -> listOf(Signal(tabletSound.listening, read = ::on))
        Kind.TABLET_MIC -> listOf(Signal(tabletSound.speaking, read = ::on))
        else -> link.topics.signals(it.kind)
    }
}

fun Slate.signs(pages: List<Page>): Flow<Map<String, Sign>> {
    val told = pages.associate { it.id to signals(it) }
    return combine(told.values.flatten().map { it.source } + flowOf(Unit)) {
        told.mapNotNull { (page, all) -> all.mapNotNull { it.sign }.maxOrNull()?.let { page to it } }.toMap()
    }
}
