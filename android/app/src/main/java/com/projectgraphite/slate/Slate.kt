package com.projectgraphite.slate

import android.Manifest
import android.content.pm.PackageManager
import android.app.Application
import android.content.Context
import android.os.SystemClock
import androidx.compose.runtime.staticCompositionLocalOf
import com.projectgraphite.slate.board.BoardStore
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.Tone
import com.projectgraphite.slate.board.defaultBoard
import com.projectgraphite.slate.link.Region
import com.projectgraphite.slate.link.PcApp
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.tools.buzz
import com.projectgraphite.slate.tools.play
import com.projectgraphite.slate.ui.Pictures
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Rect
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.serialization.json.decodeFromJsonElement
import java.io.File
import com.projectgraphite.slate.board.Results
import com.projectgraphite.slate.calendar.Reminders
import com.projectgraphite.slate.library.TabletSound
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Battery
import com.projectgraphite.slate.link.batteryNews
import com.projectgraphite.slate.link.Link
import com.projectgraphite.slate.link.Stats
import com.projectgraphite.slate.link.trend
import com.projectgraphite.slate.ui.AppIcons
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.mapNotNull
import kotlinx.coroutines.flow.distinctUntilChanged
import com.projectgraphite.slate.ui.Sheets
import com.projectgraphite.slate.ui.RingSheet
import com.projectgraphite.slate.tools.wakeAt
import com.projectgraphite.slate.tools.remindAt
import com.projectgraphite.slate.tools.reminderAt
import com.projectgraphite.slate.tools.Ring
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.put

val LocalSlate = staticCompositionLocalOf<Slate> { error("Slate is not provided") }

const val HISTORY_MILLIS = 180_000L

class App : Application() {
    val slate by lazy { Slate(this, MainScope()) }
}

data class Notice(val text: String, val worked: Boolean?, val at: Long = System.currentTimeMillis())

data class Sample(val at: Long, val stats: Stats)

class Slate(context: Context, val scope: CoroutineScope) {
    val link = Link(context, scope)
    val store = BoardStore(context.filesDir, scope)
    val icons = AppIcons(context.cacheDir, link)
    val sheets = Sheets()
    val kiosk = Kiosk(context)
    val reminders = Reminders(context, scope, link.reminders)
    val bridge = Bridge(context, this)
    val tabletSound = TabletSound(scope, link, ::notify)
    val pictures = Pictures(File(context.filesDir, "pictures"))
    val turns = MutableSharedFlow<Int>(extraBufferCapacity = 4)
    var touchedAt = SystemClock.uptimeMillis()
    var unlockedAt = 0L
    var lamp by mutableStateOf(false)
    var lampButton = Rect.Zero
    var copiedTile by mutableStateOf<Tile?>(null)
    var copiedKey by mutableStateOf<DeckKey?>(null)
    private val app = context.applicationContext
    private val regionFile = File(context.filesDir, "region.json")
    val region = MutableStateFlow(regionFile.takeIf { it.exists() }?.let { wire.decodeFromString<Region>(it.readText()) })

    private val samples = MutableStateFlow<List<Sample>>(emptyList())
    val history: StateFlow<List<Sample>> = samples
    val trend = link.topics.stats.value.trend(scope)
    private val said = MutableStateFlow<List<Notice>>(emptyList())
    val notices: StateFlow<List<Notice>> = said

    init {
        scope.launch {
            store.board.map { it.tools.next() }.distinctUntilChanged().collect(context::wakeAt)
        }
        scope.launch {
            store.board.map { it.reminderAt(System.currentTimeMillis()) }.distinctUntilChanged().collect(context::remindAt)
        }
        scope.launch {
            link.topics.pc.value.map { it?.abilities.orEmpty().toSet() }.distinctUntilChanged().collect { has ->
                if (has.isEmpty() || !store.board.value.fresh) return@collect
                val apps = try {
                    wire.decodeFromJsonElement<List<PcApp>>(link.act("apps"))
                } catch (_: ActionFailed) {
                    null
                }
                store.change { if (it.fresh) it.copy(pages = defaultBoard(has, apps, context.resources.configuration.smallestScreenWidthDp < 600).pages, fresh = false) else it }
            }
        }
        scope.launch {
            var asked = emptySet<Long>()
            combine(link.topics.agents.value, link.topics.approvals.value) { agents, approvals -> agents?.requests.orEmpty() + approvals?.requests.orEmpty() }.collect { requests ->
                val now = requests.map { it.id }.toSet()
                if ((now - asked).isNotEmpty()) signal(store.board.value.preferences.toneApproval)
                asked = now
            }
        }
        scope.launch {
            var known = emptyList<Battery>()
            link.topics.batteries.value.filterNotNull().collect { batteries ->
                batteryNews(known, batteries, store.board.value.preferences.lowBattery).takeIf { it.isNotEmpty() }?.let { notify(it.joinToString(". ")) }
                known = batteries
            }
        }
        bridge.start()
        scope.launch {
            link.topics.pc.value.mapNotNull { it?.region }.distinctUntilChanged().collect {
                region.value = it
                regionFile.writeText(wire.encodeToString(it))
            }
        }
        scope.launch {
            link.topics.stats.value.filterNotNull().collect { stats ->
                val now = SystemClock.elapsedRealtime()
                samples.update { known -> known.dropWhile { now - it.at > HISTORY_MILLIS } + Sample(now, stats) }
            }
        }
    }

    fun ringing(ring: Ring) = sheets.open(RingSheet(ring))

    fun act(action: String, build: JsonObjectBuilder.() -> Unit = {}) {
        scope.launch { perform(action, build) }
    }

    suspend fun perform(action: String, build: JsonObjectBuilder.() -> Unit = {}): Boolean {
        val preferences = store.board.value.preferences
        return try {
            val done = link.act(action) {
                build()
                if (preferences.results == Results.PC || preferences.results == Results.BOTH) put("tell", true)
            }
            (done as? JsonPrimitive)?.contentOrNull?.let { notify(it, true) }
            true
        } catch (error: ActionFailed) {
            notify(error.message.orEmpty(), false)
            false
        }
    }

    fun tell(work: suspend () -> String) {
        scope.launch {
            try {
                notify(work(), true)
            } catch (error: ActionFailed) {
                notify(error.message.orEmpty(), false)
            }
        }
    }

    fun notify(text: String, worked: Boolean? = null) {
        said.update { known -> (known + Notice(text, worked)).takeLast(50) }
        val preferences = store.board.value.preferences
        if (worked == null) signal(preferences.toneMessage)
        else if (preferences.resultSound) scope.launch { play(if (worked) preferences.toneDone else preferences.toneFailed, preferences.volume) }
    }

    fun chime() {
        val preferences = store.board.value.preferences
        if (preferences.toneMessage == Tone.OFF) scope.launch { play(Tone.DINGDONG, preferences.volume) }
    }

    private fun signal(tone: Tone) {
        val preferences = store.board.value.preferences
        app.buzz(preferences.buzz)
        scope.launch { play(tone, preferences.volume) }
    }

    fun mayRecord() = app.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

    fun abilities() = link.topics.pc.value.value?.abilities.orEmpty().toSet()
}
