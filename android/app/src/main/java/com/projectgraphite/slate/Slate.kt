package com.projectgraphite.slate

import kotlinx.serialization.json.JsonElement
import android.Manifest
import android.content.pm.PackageManager
import android.app.Application
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.Route
import com.projectgraphite.slate.link.keepPad
import com.projectgraphite.slate.tools.padAdopted
import com.projectgraphite.slate.tools.padOffer
import com.projectgraphite.slate.tools.attempt
import com.projectgraphite.slate.tools.runs
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import android.os.SystemClock
import android.provider.MediaStore
import androidx.compose.runtime.staticCompositionLocalOf
import com.projectgraphite.slate.board.Buzz
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.BoardStore
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.Tone
import com.projectgraphite.slate.link.Region
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.tools.CardTone
import com.projectgraphite.slate.tools.Cards
import com.projectgraphite.slate.tools.Couch
import com.projectgraphite.slate.tools.Held
import com.projectgraphite.slate.tools.NoticeCard
import com.projectgraphite.slate.tools.buzz
import com.projectgraphite.slate.tools.follow
import com.projectgraphite.slate.tools.play
import com.projectgraphite.slate.tools.whileFocused
import com.projectgraphite.slate.tools.written
import com.projectgraphite.slate.ui.Pictures
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Rect
import java.io.File
import com.projectgraphite.slate.board.Results
import com.projectgraphite.slate.calendar.Reminders
import com.projectgraphite.slate.library.AppUpdate
import com.projectgraphite.slate.library.ExtraScreen
import com.projectgraphite.slate.library.TabletSound
import com.projectgraphite.slate.library.Understanding
import com.projectgraphite.slate.library.Voice
import com.projectgraphite.slate.sense.Senses
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Battery
import com.projectgraphite.slate.link.batteryNews
import com.projectgraphite.slate.link.Link
import com.projectgraphite.slate.link.Stats
import com.projectgraphite.slate.link.trend
import com.projectgraphite.slate.ui.AppIcons
import com.projectgraphite.slate.ui.CoverArt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.filterIsInstance
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.mapNotNull
import kotlinx.coroutines.flow.distinctUntilChanged
import com.projectgraphite.slate.ui.Sheets
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put

val LocalSlate = staticCompositionLocalOf<Slate> { error("Slate is not provided") }

const val HISTORY_MILLIS = 180_000L
const val CHANGES_NEED_THE_PC = "Connect to the PC to make changes"
private const val REPEAT = 10_000L

class App : Application() {
    val slate by lazy { Slate(this, MainScope()) }
}

data class Notice(val text: String, val worked: Boolean?, val popped: Boolean = false, val at: Long = System.currentTimeMillis()) {
    fun pops(results: Results, said: List<Notice>, up: List<Notice>) =
        (worked != true || results == Results.TABLET || results == Results.BOTH) && up.none { it.text == text } && said.none { it.popped && it.text == text && at - it.at < REPEAT }
}

fun readingTime(text: String, worked: Boolean?, least: Int = 0) =
    maxOf(2_000L + text.length * 60L, if (worked == true) 3_000L else 6_000L, least * 1_000L).coerceAtMost(15_000L)

data class Sample(val at: Long, val stats: Stats)

enum class Wish { REST, DARKEN }

class Slate(context: Context, val scope: CoroutineScope) {
    private val app = context.applicationContext
    val link = Link(context, scope)
    val store: BoardStore = BoardStore(context.filesDir, scope) { sync.put(it) }
    val icons = AppIcons(context.cacheDir, link)
    val sheets = Sheets()
    val reverting = mutableMapOf<KeyAction.Toggle, Job>()
    val kiosk = Kiosk(context)
    val reminders = Reminders(scope, link.reminders, ::hear) {
        chime()
        ding()
    }
    val bridge = Bridge(context, this)
    val tabletSound = TabletSound(link)
    val extraScreen = ExtraScreen(context, scope, link, ::notify)
    val understanding = Understanding(context)
    val senses = Senses(context, this)
    val voice = Voice(this)
    val appUpdate = AppUpdate(context, this)
    val pictures = Pictures(File(context.filesDir, "pictures"))
    val sync = BoardSync(context, this)
    var touchedAt = SystemClock.uptimeMillis()
    @Volatile var pressedAt = 0L
    var unlockedAt = 0L
    val wishes = MutableSharedFlow<Wish>(extraBufferCapacity = 1)
    var lit by mutableStateOf<Int?>(null)
    var lamp by mutableStateOf(false)
    var lampButton = Rect.Zero
    var dock by mutableStateOf(Rect.Zero)
    var momentDock by mutableStateOf(Rect.Zero)
    var playing by mutableStateOf(false)
    var opened by mutableStateOf(emptySet<String>())
    var copiedTile by mutableStateOf<Tile?>(null)
    var copiedKey by mutableStateOf<DeckKey?>(null)
    private val regionFile = File(context.filesDir, "region.json")
    val region = MutableStateFlow(regionFile.takeIf { it.exists() }?.let { wire.decodeFromString<Region>(it.readText()) })
    private val hushed = MutableStateFlow(emptySet<String>())
    private val held = Held(File(context.filesDir, "focus-news.json"))
    val couch = MutableStateFlow(Couch())
    val couching = combine(couch, link.topics.film.value) { remote, film -> remote.open && film != null }.stateIn(scope, SharingStarted.Eagerly, false)

    private val samples = MutableStateFlow<List<Sample>>(emptyList())
    val history: StateFlow<List<Sample>> = samples
    val trend = link.topics.stats.value.trend(scope)
    val cover = link.topics.art.value.map { it?.let(::CoverArt) }.flowOn(Dispatchers.Default).stateIn(scope, SharingStarted.Lazily, null)
    private val said = MutableStateFlow<List<Notice>>(emptyList())
    val notices: StateFlow<List<Notice>> = said
    val cards = Cards()
    val putAside = MutableStateFlow(emptySet<String>())
    private val ringing = link.topics.pad.timers.value.map { it?.ringing.orEmpty() }.distinctUntilChanged()
    val rings = combine(ringing, hushed) { rings, quiet -> rings.filter { it.id !in quiet } }.stateIn(scope, SharingStarted.Eagerly, emptyList())

    init {
        link.topics.keepPad(context.filesDir, scope)
        scope.launch {
            for (message in link.boardNews) sync.received(message)
        }
        scope.launch {
        }
        scope.launch {
            link.calls.collect {
                if (it["t"]?.jsonPrimitive?.contentOrNull != "update") return@collect
                it["newer"]?.jsonPrimitive?.contentOrNull?.let(appUpdate::offer) ?: appUpdate.start()
            }
        }
        scope.launch {
            var known = emptySet<String>()
            ringing.collect { rings ->
                rings.filter { it.id !in known }.forEach {
                    it.then?.takeIf { then -> then.runs() == null }?.let { then -> attempt(then) {} }
                    app.buzz(store.board.value.preferences.buzz)
                    bridge.light()
                }
                known = rings.map { it.id }.toSet()
            }
        }
        scope.launch {
            rings.map { rings -> rings.filter { it.sound } }.distinctUntilChanged().collectLatest { loud ->
                if (loud.isEmpty()) return@collectLatest
                val preferences = store.board.value.preferences
                var times = 0
                while (times++ < 3 || loud.any { it.insists }) {
                    play(preferences.toneTimer, preferences.volume, AudioAttributes.USAGE_ALARM)
                    delay(500)
                }
            }
        }
        scope.launch {
            var known = emptySet<String>()
            link.topics.asking.value.filterNotNull().collect { asked ->
                val notices = asked.notices
                val names = notices.map { it.name }.toSet()
                putAside.update { it intersect names }
                if (notices.any { !it.quiet && it.name !in known }) signal(store.board.value.preferences.toneAsking)
                known = names
            }
        }
        scope.launch {
            var known = emptyList<Battery>()
            link.topics.batteries.value.filterNotNull().collect { batteries ->
                batteryNews(known, batteries, store.board.value.preferences.lowBattery).takeIf { it.isNotEmpty() }?.let { news(it.joinToString(". ")) }
                known = batteries
            }
        }
        scope.launch {
            link.topics.pad.timers.value.mapNotNull { it?.pomodoro }.distinctUntilChanged().collectLatest { session ->
                val now = link.pcNow()
                if (session.quiet(now)) {
                    if (session.open) return@collectLatest
                    delay(session.endsAt - now)
                }
                whileFocused(held.take())?.let { pop(it, "${it.title}\n${it.text}") }
            }
        }
        scope.launch {
            store.board.map { it.preferences.couchOpens }.distinctUntilChanged().collectLatest { if (it) couch.follow(link.topics.film.value) }
        }
        scope.launch { store.board.map { it.preferences.extraAlways }.distinctUntilChanged().collect(extraScreen::always) }
        bridge.start()
        voice.start()
        scope.launch {
            var before: Route? = null
            link.state.filterIsInstance<LinkState.Connected>().collect {
                if (before != null && it.route != before) note("Now connected ${it.route.how}", true)
                before = it.route
            }
        }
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

    fun openCamera() {
        if (store.board.value.preferences.kiosk) return notify("Unlock device from Slate to open the camera app", false)
        try {
            app.startActivity(Intent(MediaStore.INTENT_ACTION_STILL_IMAGE_CAMERA).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } catch (_: ActivityNotFoundException) {
            notify("No camera app", false)
        }
    }

    fun hush(ring: String) = hushed.update { it + ring }

    private fun hear(text: String, sound: Boolean) = notify(text, sound = sound)

    suspend fun adopt() {
        val offer = store.board.value.padOffer(link.pcNow()) ?: return
        try {
            link.act("pad.adopt") { offer.forEach(::put) }
            store.change { it.padAdopted() }
        } catch (error: ActionFailed) {
            note(error.message.orEmpty(), false)
        }
    }

    fun pad(action: String, build: JsonObjectBuilder.() -> Unit = {}) {
        scope.launch {
            try {
                link.act("pad.$action") {
                    build()
                    put("pressed", true)
                }
            } catch (error: ActionFailed) {
                notify(if (link.state.value is LinkState.Connected) error.message.orEmpty() else CHANGES_NEED_THE_PC, false)
            }
        }
    }

    fun act(action: String, build: JsonObjectBuilder.() -> Unit = {}) {
        scope.launch { perform(action, build) }
    }

    suspend fun perform(action: String, build: JsonObjectBuilder.() -> Unit = {}) = did(action, build) != null

    suspend fun did(action: String, build: JsonObjectBuilder.() -> Unit = {}): JsonElement? {
        val preferences = store.board.value.preferences
        return try {
            val done = link.act(action) {
                build()
                put("pressed", true)
                if (preferences.results == Results.PC || preferences.results == Results.BOTH) put("tell", true)
            }
            (done as? JsonPrimitive)?.contentOrNull?.ifEmpty { null }?.let { notify(it, true) }
            done
        } catch (error: ActionFailed) {
            notify(error.message.orEmpty(), false)
            null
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

    private fun keep(notice: Notice) = said.update { known -> (known + notice).takeLast(50) }

    fun note(text: String, worked: Boolean) = keep(Notice(text, worked))

    fun notify(text: String, worked: Boolean? = null, sound: Boolean = true, urgent: Boolean = false) {
        val (title, rest) = written(text)
        pop(NoticeCard(title, rest, if (worked == null) CardTone.NEWS else if (worked) CardTone.DONE else CardTone.PROBLEM, tag = text, lasts = urgent, urgent = urgent), text, worked, sound)
    }

    fun waits(text: String): Boolean {
        val focused = link.topics.pad.timers.value.value?.pomodoro?.quiet(link.pcNow()) == true
        if (focused) held.keep(text)
        return focused
    }

    fun news(text: String, sound: Boolean = true) {
        if (!waits(text)) notify(text, sound = sound)
    }

    private fun pop(card: NoticeCard, text: String, worked: Boolean? = null, sound: Boolean = true) {
        val preferences = store.board.value.preferences
        val notice = Notice(text, worked).let { it.copy(popped = it.pops(preferences.results, said.value, cards.stack.value.all.map { up -> Notice(up.card.tag, null) })) }
        keep(notice)
        if (notice.popped) cards.say(card)
        if (worked == null) { if (sound && notice.popped) signal(preferences.toneMessage) }
        else if (sound && preferences.resultSound) scope.launch { play(if (worked) Tone.RISING else Tone.FALLING, preferences.volume) }
    }

    fun announce(text: String, level: String) {
        if (level != "urgent") return news(text, sound = level != "quiet")
        notify(text, worked = false, sound = false, urgent = true)
        app.buzz(Buzz.LONG)
        scope.launch { play(Tone.DINGDONG, store.board.value.preferences.volume) }
    }

    fun chime() = signal(store.board.value.preferences.toneMessage)

    fun ding() {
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
