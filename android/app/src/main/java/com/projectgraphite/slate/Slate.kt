package com.projectgraphite.slate

import android.app.Application
import android.content.Context
import android.media.RingtoneManager
import android.os.SystemClock
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.staticCompositionLocalOf
import com.projectgraphite.slate.board.BoardStore
import com.projectgraphite.slate.calendar.Reminders
import com.projectgraphite.slate.calendar.TabletCalendar
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Battery
import com.projectgraphite.slate.link.batteryNews
import com.projectgraphite.slate.link.Link
import com.projectgraphite.slate.link.Stats
import com.projectgraphite.slate.link.trend
import com.projectgraphite.slate.ui.AppIcons
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

val LocalSlate = staticCompositionLocalOf<Slate> { error("Slate is not provided") }

const val HISTORY_MILLIS = 180_000L

class App : Application() {
    val slate by lazy { Slate(this, MainScope()) }
}

data class Sample(val at: Long, val stats: Stats)

data class Countdown(val endsAt: Long, val left: Long, val running: Boolean)

class Slate(context: Context, private val scope: CoroutineScope) {
    val link = Link(context, scope)
    val store = BoardStore(context.filesDir, scope)
    val icons = AppIcons(context.cacheDir, link)
    val timers = Timers(context, scope)
    val calendar = TabletCalendar(context, scope)
    val reminders = Reminders(context, scope, calendar, link.topics.calendar.value)

    private val samples = MutableStateFlow<List<Sample>>(emptyList())
    val history: StateFlow<List<Sample>> = samples
    val trend = link.topics.stats.value.trend(scope)
    private val noticed = MutableStateFlow<String?>(null)
    val notice: StateFlow<String?> = noticed

    init {
        scope.launch {
            var known = emptyList<Battery>()
            link.topics.batteries.value.filterNotNull().collect { batteries ->
                batteryNews(known, batteries, store.board.value.preferences.lowBattery).takeIf { it.isNotEmpty() }?.let { notify(it.joinToString(". ")) }
                known = batteries
            }
        }
        scope.launch {
            link.topics.stats.value.filterNotNull().collect { stats ->
                val now = SystemClock.elapsedRealtime()
                samples.update { known -> known.dropWhile { now - it.at > HISTORY_MILLIS } + Sample(now, stats) }
            }
        }
    }

    fun act(action: String, build: JsonObjectBuilder.() -> Unit = {}) {
        scope.launch {
            try {
                (link.act(action, build) as? JsonPrimitive)?.contentOrNull?.let(::notify)
            } catch (error: ActionFailed) {
                notify(error.message)
            }
        }
    }

    fun tell(work: suspend () -> String) {
        scope.launch { notify(work()) }
    }

    fun notify(text: String?) {
        noticed.value = text
    }
}

class Timers(private val context: Context, private val scope: CoroutineScope) {
    private val running = mutableStateMapOf<String, Countdown>()
    private val jobs = mutableMapOf<String, Job>()

    operator fun get(id: String): Countdown? = running[id]

    fun nextEnd(): Long? = running.values.filter { it.running }.minOfOrNull { System.currentTimeMillis() + it.endsAt - SystemClock.elapsedRealtime() }

    fun start(id: String, millis: Long) {
        running[id] = Countdown(SystemClock.elapsedRealtime() + millis, millis, true)
        jobs.put(id, scope.launch {
            delay(millis)
            running.remove(id)
            RingtoneManager.getRingtone(context, RingtoneManager.getDefaultUri(RingtoneManager.TYPE_NOTIFICATION))?.play()
        })?.cancel()
    }

    fun pause(id: String) {
        val countdown = running[id] ?: return
        jobs.remove(id)?.cancel()
        running[id] = countdown.copy(left = countdown.endsAt - SystemClock.elapsedRealtime(), running = false)
    }

    fun clear(id: String) {
        jobs.remove(id)?.cancel()
        running.remove(id)
    }
}
