package com.projectgraphite.slate.library

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Rect
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.PcStep
import com.projectgraphite.slate.link.UNREADABLE
import com.projectgraphite.slate.link.VoiceAnswer
import com.projectgraphite.slate.link.VoicePiece
import com.projectgraphite.slate.link.read
import com.projectgraphite.slate.link.understood
import com.projectgraphite.slate.readingTime
import com.projectgraphite.slate.ui.SETTINGS_PIN
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.add
import kotlinx.serialization.json.addJsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import java.time.ZoneId

private const val UNANSWERED = 6_000L
private const val UNHEARD = "Nothing was heard"
const val ANSWERABLE = 12_000L
const val MENDABLE = 8_000L
private const val WRITES = 900L
private val NUMBER = Regex("\\d+")

val Hearing.listening get() = this is Hearing.Listening || this is Hearing.Answered && listens
val Hearing.commanded get() = if (this is Hearing.Listening && (dictates || learns)) Hearing.Quiet else this

sealed interface Hearing {
    data object Quiet : Hearing
    data class Listening(
        val words: String = "",
        val dictates: Boolean = false,
        val learns: Boolean = false,
        val typed: List<VoicePiece> = emptyList(),
        val writes: Boolean = false,
    ) : Hearing {
        fun heard(words: String, typed: List<VoicePiece>?) = if (typed == null) copy(words = words, writes = writes && words.isEmpty()) else copy(words = "", typed = typed, writes = true)
    }
    data class Typed(val said: List<VoicePiece>) : Hearing
    data class Working(val words: String) : Hearing
    data class Done(val words: String, val did: String) : Hearing {
        val news = did.takeIf { NUMBER.findAll(it).any { number -> number.value.trimStart('0') !in words } }
    }

    sealed interface Open : Hearing {
        val lasts get() = ANSWERABLE
    }
    data object Barred : Open
    data object Missing : Open
    data class Answered(val answer: VoiceAnswer, val listens: Boolean = false, val words: String = "") : Open {
        override val lasts get() = if (answer.waits || answer.unknown || answer.maybe.isNotEmpty()) ANSWERABLE else maxOf(readingTime(answer.told, null), answer.speaks)
    }
}

class Voice(private val slate: Slate) {
    private val now = MutableStateFlow<Hearing>(Hearing.Quiet)
    val hearing: StateFlow<Hearing> = now
    private val volume = MutableStateFlow(0f)
    val loudness: StateFlow<Float> = volume
    private val asked = MutableSharedFlow<List<PcStep>>(extraBufferCapacity = 4)
    val steps: SharedFlow<List<PcStep>> = asked
    private val offered = MutableStateFlow(emptyList<String>())
    val suggestions: StateFlow<List<String>> = offered
    var button by mutableStateOf(Rect.Zero)
    var typingButton by mutableStateOf(Rect.Zero)
    private val permitted = MutableStateFlow(slate.mayRecord())
    private val refusal = MutableStateFlow<String?>(null)
    val ready = combine(slate.link.state, permitted, refusal) { state, permitted, refusal -> state is LinkState.Connected && permitted && refusal == null }
    private var held = false
    private var pressed = false
    private var ends = false
    private var began = Hearing.Listening()
    val dictates get() = began.dictates
    private var work: Job? = null
    private var closing: Job? = null

    fun start() {
        slate.scope.launch {
            combine(slate.link.state, slate.link.connections, slate.store.board) { state, connection, board -> (connection to board.pages.map { it.id to it.name }).takeIf { state is LinkState.Connected } }
                .distinctUntilChanged().collect { if (it != null) near() else if (now.value is Hearing.Listening) hush(Hearing.Quiet) else unhear() }
        }
        slate.scope.launch {
            combine(slate.link.state, slate.bridge.inView, slate.link.topics.off.value, permitted) { state, inView, off, permitted ->
                state is LinkState.Connected && inView && permitted && off?.topics?.contains("voice") == false
            }.distinctUntilChanged().collectLatest { if (it) slate.tabletSound.forVoice({ refusal.value = it }) { level -> volume.value = if (now.value.listening) level else 0f } }
        }
    }

    fun refresh() {
        permitted.value = slate.mayRecord()
        near()
    }

    private fun near() = slate.link.send("voice.near") {
        put("hears", permitted.value)
        put("guarded", slate.kiosk.guards(SETTINGS_PIN))
        put("zone", ZoneId.systemDefault().id)
        putPages()
    }

    private fun JsonObjectBuilder.putPages() = putJsonArray("pages") {
        slate.store.board.value.pages.forEach {
            addJsonObject {
                put("id", it.id)
                put("name", it.name)
            }
        }
    }

    fun receive(message: JsonObject) {
        fun says(key: String) = (message[key] as? JsonPrimitive)?.booleanOrNull
        fun tells(key: String) = (message[key] as? JsonPrimitive)?.contentOrNull
        if (says("hold") == true) {
            began = Hearing.Listening(dictates = says("dictates") == true, learns = says("learns") == true)
            if (now.value !is Hearing.Listening) pressed = false
            slate.bridge.light()
            begin()
        }
        val waits = now.value is Hearing.Working
        if (says("hold") == false && !waits) unhear()
        if (says("missing") == true) hush(Hearing.Missing)
        if (says("barred") == true) hush(Hearing.Barred)
        tells("words")?.takeUnless { waits }?.let { words ->
            hush((now.value as? Hearing.Answered)?.copy(listens = true, words = words) ?: (now.value as? Hearing.Listening ?: began).heard(words, message["typed"]?.understood()).let { if (ends) it.copy(writes = true) else it })
        }
        message["then"]?.understood<List<PcStep>>()?.let(asked::tryEmit)
        message["answer"]?.let {
            work?.cancel()
            val answer = it.understood<VoiceAnswer>() ?: return fail(UNREADABLE)
            slate.scope.launch { answered(answer, heard = true) }
        }
        tells("failed")?.let { if (it != UNHEARD) fail(it) else if (!waits) unhear() }
    }

    private fun begin() {
        ends = false
        hush(began)
        if (!began.dictates && !began.learns) suggest()
    }

    fun press(dictating: Boolean = false, learning: Boolean = false) {
        began = Hearing.Listening(dictates = dictating, learns = learning)
        if (slate.link.topics.off.value.value?.topics?.contains("voice") == true) return fail("Voice commands are switched off. Switch them on under Settings, Automations")
        if (slate.link.state.value !is LinkState.Connected) return fail("This needs the PC")
        refresh()
        if (!permitted.value) return hush(Hearing.Barred)
        refusal.value?.let { return fail(it) }
        held = true
        pressed = true
        slate.link.send("voice.hold") {
            put("on", true)
            put("dictates", dictating)
            put("learns", learning)
        }
        begin()
        work = slate.scope.launch {
            delay(UNANSWERED)
            fail("The PC did not answer. Try again")
        }
    }

    fun release(tap: Boolean) {
        if (!held) return
        held = false
        letGo(tap)
    }

    private fun letGo(tap: Boolean) {
        slate.link.send("voice.hold") {
            put("on", false)
            put("tap", tap)
        }
        ends = !tap
        (now.value as? Hearing.Listening)?.let { if (ends && it.dictates) show(it.copy(writes = true)) }
    }

    fun listen(dictating: Boolean = false, learning: Boolean = false) {
        press(dictating, learning)
        release(tap = true)
    }

    fun retry() = listen(began.dictates, began.learns)

    fun tap(dictating: Boolean = false) = if (now.value.listening) letGo(tap = false) else listen(dictating)

    fun close() {
        held = false
        if (((now.value as? Hearing.Answered)?.answer?.speaks ?: 0) > 0) slate.link.send("voice.mind") { put("do", "hush") }
        drop()
        hush(Hearing.Quiet)
    }

    private fun drop() = slate.link.send("voice.hold") {
        put("on", false)
        put("drop", true)
    }

    fun say(text: String, sure: Boolean = false) = converse(text, "voice.heard") {
        put("sure", sure)
        putJsonArray("texts") { add(text) }
        putPages()
    }

    fun deny() {
        say("no")
        pressed = false
    }

    fun undo() = mind("") { put("do", "undo") }

    fun meant(text: String, id: String) = mind(text) {
        put("do", "meant")
        put("text", text)
        put("id", id)
    }

    private fun mind(text: String, build: JsonObjectBuilder.() -> Unit) {
        if (now.value.listening) drop()
        converse(text, "voice.mind", build)
    }

    fun suggest() {
        slate.scope.launch {
            offered.value = try {
                slate.link.act("voice.mind") { put("do", "examples") }.read<List<String>>()
            } catch (_: ActionFailed) {
                emptyList()
            }
        }
    }

    private fun converse(text: String, action: String, build: JsonObjectBuilder.() -> Unit) {
        pressed = true
        hush(Hearing.Working(text))
        work = slate.scope.launch {
            try {
                answered(slate.link.act(action, build).read<VoiceAnswer>())
            } catch (error: ActionFailed) {
                fail(error.message.orEmpty())
            }
        }
    }

    private suspend fun answered(answer: VoiceAnswer, heard: Boolean = false) {
        asked.emit(answer.then)
        answer.told.ifEmpty { null }?.let { slate.note(it, !answer.unknown) }
        when {
            answer.whole -> show(Hearing.Answered(answer, listens = heard && answer.waits))
            answer.did != null -> show(Hearing.Done(answer.text, answer.did))
            pressed -> fail("That is not one of your commands")
            else -> show(Hearing.Quiet)
        }
    }

    private fun unhear() = hush(
        when (val before = now.value) {
            is Hearing.Answered -> before.copy(listens = false, words = "")
            is Hearing.Listening -> before.typed.ifEmpty { null }?.let(Hearing::Typed) ?: Hearing.Quiet
            else -> Hearing.Quiet
        },
    )

    private fun fail(why: String) {
        hush(Hearing.Quiet)
        slate.notify(why, false)
    }

    private fun hush(next: Hearing) {
        work?.cancel()
        show(next)
    }

    private fun show(next: Hearing) {
        now.value = next
        closing?.cancel()
        val stays = when (next) {
            is Hearing.Quiet, is Hearing.Working -> return
            is Hearing.Listening -> if (next.writes && !ends) WRITES else return
            is Hearing.Typed -> MENDABLE
            is Hearing.Done -> next.news?.let { readingTime(it, true) } ?: 2_500L
            is Hearing.Answered -> if (next.listens) return else next.lasts
            is Hearing.Open -> next.lasts
        }
        closing = slate.scope.launch {
            delay(stays)
            now.value = (next as? Hearing.Listening)?.copy(writes = false) ?: Hearing.Quiet
        }
    }
}