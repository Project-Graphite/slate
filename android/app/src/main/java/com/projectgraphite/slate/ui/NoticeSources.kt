package com.projectgraphite.slate.ui

import android.Manifest
import android.os.Build
import android.os.SystemClock
import androidx.activity.compose.LocalActivity
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.Section
import com.projectgraphite.slate.calendar.callLink
import com.projectgraphite.slate.calendar.countdown
import com.projectgraphite.slate.library.Hearing
import com.projectgraphite.slate.link.LeavingNow
import com.projectgraphite.slate.link.ModNotice
import com.projectgraphite.slate.link.VoiceCommand
import com.projectgraphite.slate.link.VoiceGuess
import com.projectgraphite.slate.tools.CardButton
import com.projectgraphite.slate.tools.CardEvent
import com.projectgraphite.slate.tools.CardTone
import com.projectgraphite.slate.tools.NoticeCard
import com.projectgraphite.slate.tools.Ring
import com.projectgraphite.slate.tools.written
import com.projectgraphite.slate.widgets.clockFormat
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.put
import java.time.Instant
import java.time.ZoneId

private const val ANSWERED = 4_000L
private const val LATE = 5L
private const val COUNTED = 100L

@Composable
fun NoticeSources(connected: Boolean) {
    Requests(connected)
    Rings()
    Leaving(connected)
    Reminded()
    Answers()
}

fun ModNotice.card(from: String) = NoticeCard(
    title.take(300), text.take(300), if (buttons.isEmpty()) CardTone.NEWS else CardTone.ASKS, "ask:$name", from, icon,
    opens = open != null, lasts = true, wakes = !quiet,
    buttons = buttons.map { CardButton(it.title.ifEmpty { spokenIcon(it.icon) }, it.hold, it.replies && it.press != null) }, choices = choices,
)

private fun Slate.answer(notice: ModNotice, with: JsonElement, text: String?) {
    putAside.update { it + notice.name }
    scope.launch {
        val reply = press(notice.mod, with, text)
        reply?.view?.let { sheets.open(ViewSheet(notice.mod, null, notice.title, it)) }
        if (reply != null) delay(ANSWERED)
        putAside.update { it - notice.name }
    }
}

private fun Slate.heard(notice: ModNotice, event: CardEvent): Boolean {
    when (event) {
        CardEvent.Closed -> {
            putAside.update { it + notice.name }
            notice.away?.let { scope.launch { press(notice.mod, it) } }
        }
        CardEvent.Opened -> notice.open?.let { sheets.open(ViewSheet(notice.mod, it, notice.title)) }
        is CardEvent.Pressed -> notice.buttons[event.button].run {
            val go = { press?.let { answer(notice, it, event.reply.ifEmpty { null }) } ?: open?.let { sheets.open(ViewSheet(notice.mod, it, title)) } ?: Unit }
            confirm?.let { sheets.open(ConfirmSheet(it, title, danger, go)) } ?: go()
        }
    }
    return event == CardEvent.Closed
}

@Composable
private fun Requests(connected: Boolean) {
    val slate = LocalSlate.current
    val asked by slate.link.topics.asking.value.collectAsStateWithLifecycle()
    val aside by slate.putAside.collectAsStateWithLifecycle()
    val mods by slate.link.topics.mods.value.collectAsStateWithLifecycle()
    val notices = remember(asked) { asked?.notices.orEmpty() }
    val now = if (notices.all { it.until == null }) 0L else rememberTick(1_000)
    val waiting = notices.filter { connected && it.name !in aside && (it.until == null || it.until > now) }
        .associateBy { it.card(mods?.of(it.mod)?.name?.ifEmpty { null } ?: it.mod.replace('-', ' ').replaceFirstChar(Char::uppercase)) }
    LaunchedEffect(waiting) { slate.cards.keep("ask", waiting.mapValues { (_, notice) -> { event: CardEvent -> slate.heard(notice, event) } }) }
}

fun Ring.card() = NoticeCard(
    title, text, tag = "ring:$id", lasts = true, urgent = true,
    buttons = listOf(CardButton("Stop")) + when (from) {
        "alarm" -> listOf(CardButton("Snooze for 10 minutes"))
        "timer" -> listOf(CardButton("Start again"))
        else -> emptyList()
    },
)

@Composable
private fun Rings() {
    val slate = LocalSlate.current
    val rings by slate.rings.collectAsStateWithLifecycle()
    LaunchedEffect(rings) {
        slate.cards.keep("ring", rings.associate { ring ->
            ring.card() to { event: CardEvent ->
                slate.pad(if (event != CardEvent.Pressed(1)) "ring.stop" else if (ring.from == "alarm") "ring.snooze" else "ring.again") { put("id", ring.id) }
                slate.hush(ring.id)
                true
            }
        })
    }
    val activity = LocalActivity.current
    if (rings.isNotEmpty() && Build.VERSION.SDK_INT >= 27) DisposableEffect(activity) {
        activity?.setShowWhenLocked(true)
        activity?.setTurnScreenOn(true)
        onDispose {
            activity?.setShowWhenLocked(false)
            activity?.setTurnScreenOn(false)
        }
    }
}

fun LeavingNow.card(at: Long) = NoticeCard(
    ends?.let { "Leaving in ${((it - at + 999) / 1_000).coerceIn(1, 5)}" } ?: "Now you would be away",
    listOfNotNull(does, if (!trial) null else if (ends != null) "This is a try. Nothing is done." else blocked?.let { "But nobody would notice it. $it" } ?: "Nothing was done.").joinToString("\n"),
    if (ends != null) CardTone.ASKS else if (blocked != null) CardTone.PROBLEM else CardTone.DONE, "leaving:", "When you leave", "leave",
    lasts = true, urgent = true, whole = true, buttons = if (ends == null) emptyList() else listOf(CardButton("Stay")),
)

@Composable
private fun Leaving(connected: Boolean) {
    val slate = LocalSlate.current
    val told by slate.link.topics.senses.leaving.value.collectAsStateWithLifecycle()
    val now = told.takeIf { connected }
    var stays by remember(now) { mutableStateOf(false) }
    val at by produceState(slate.link.pcNow(), now) {
        val began = SystemClock.uptimeMillis()
        while (now?.ends != null) {
            value = slate.link.pcNow()
            if (!now.trial && slate.pressedAt > began) {
                stays = true
                return@produceState slate.senses.stay()
            }
            delay(COUNTED)
        }
    }
    val card = now?.takeIf { !stays }?.card(at)
    LaunchedEffect(card) {
        slate.cards.keep("leaving", if (card == null) emptyMap() else mapOf(card to { _: CardEvent ->
            stays = true
            slate.senses.stay()
            true
        }))
    }
}

@Composable
private fun Reminded() {
    val slate = LocalSlate.current
    val clock = clockFormat()
    val ringing by slate.reminders.ringing.collectAsStateWithLifecycle()
    val now = if (ringing.isEmpty()) return LaunchedEffect(Unit) { slate.cards.keep("event", emptyMap()) } else Instant.ofEpochMilli(rememberTick(15_000)).atZone(ZoneId.systemDefault())
    val coming = ringing.filter { it.starts.plusMinutes(LATE) > now }.associate { event ->
        key(event) {
            val call = event.callLink(rememberDetails(event))
            NoticeCard(
                event.title, listOfNotNull(countdown(event, now), clock.format(event.starts), event.location).joinToString(", "), tag = "event:${event.starts} ${event.title}", from = "Calendar", icon = "calendar",
                lasts = true, wakes = true, buttons = if (call == null) emptyList() else listOf(CardButton("Join on the PC")),
            ) to { heard: CardEvent ->
                if (heard is CardEvent.Pressed) slate.act("link") { put("url", call) }
                slate.reminders.dismiss(event)
                true
            }
        }
    }
    LaunchedEffect(coming.keys) { slate.cards.keep("event", coming) }
}

@Composable
private fun Answers() {
    val slate = LocalSlate.current
    val voice = slate.voice
    val hearing by voice.hearing.collectAsStateWithLifecycle()
    val (granted, ask) = rememberAllowed(Manifest.permission.RECORD_AUDIO)
    val now = hearing
    LaunchedEffect(granted) { if (granted && voice.hearing.value == Hearing.Barred) voice.retry() }
    val answer = (now as? Hearing.Answered)?.answer
    var wrong by remember(answer) { mutableStateOf(false) }
    val buttons = buildList<Pair<String, () -> Unit>> {
        if (now == Hearing.Barred) add("Allow the microphone" to ask)
        if (now == Hearing.Missing) add("Get it" to {
            slate.act("voice.model")
            voice.close()
            slate.sheets.open(SettingsSheet(Section.VOICE, typing = voice.dictates))
        })
        if (answer == null) return@buildList
        if (answer.sure != null) {
            add("No" to { voice.deny() })
            add("Yes, do it" to { voice.say(answer.text.ifEmpty { "yes" }, sure = true) })
            return@buildList
        }
        val meant = { near: VoiceGuess ->
            when {
                near.id.isNotEmpty() -> voice.meant(answer.text, near.id)
                near.whole -> voice.say(near.say)
                else -> voice.listen()
            }
        }
        answer.choices.forEach { one -> add(one to { voice.say(one) }) }
        answer.maybe.forEach { near -> add((if (near.whole || near.id.isNotEmpty()) near.name.ifEmpty { near.say } else "${near.name}: “${near.say}”") to { meant(near) }) }
        if (answer.unknown || answer.maybe.isNotEmpty()) add("Make it a command" to {
            voice.close()
            slate.sheets.open(VoiceCommandSheet(VoiceCommand(say = listOf(answer.text))))
        })
        if (answer.undo && !wrong) add("Undo" to { voice.undo() })
        if (wrong) answer.others.forEach { near -> add(near.name to { meant(near) }) }
        else if (answer.others.isNotEmpty()) add("No, I meant…" to { wrong = true })
    }
    val said = when (now) {
        Hearing.Barred -> NoticeCard("Slate may not use the microphone yet", "What you say goes only to your PC, and the sound is not kept.", CardTone.PROBLEM, from = "Voice")
        Hearing.Missing -> NoticeCard("Voice needs its speech model first", "It is downloaded to the PC once. After that it works without the internet.", CardTone.PROBLEM, from = "Voice")
        is Hearing.Answered -> with(now.answer) {
            val asks = this.ask ?: sure?.let { if (it.endsWith('?')) it else "$it?" } ?: "Did you mean one of these?".takeIf { maybe.isNotEmpty() }
            val (title, rest) = written(listOfNotNull(told.ifEmpty { null }, asks).joinToString("\n"))
            NoticeCard(
                title, listOfNotNull(rest.ifEmpty { null }, "From memory, so it can be wrong".takeIf { memory }, now.words.ifEmpty { "Still listening" }.takeIf { now.listens }).joinToString("\n"),
                if (asks != null) CardTone.ASKS else if (did != null) CardTone.DONE else CardTone.NEWS, from = if (text.isEmpty()) "Voice" else "“$text”", whole = true,
            )
        }
        else -> null
    }
    val card = said?.copy(tag = "voice:", icon = "mic", lasts = true, buttons = buttons.map { CardButton(it.first) })
    LaunchedEffect(card, answer) {
        slate.cards.keep("voice", if (card == null) emptyMap() else mapOf(card to { event: CardEvent ->
            if (event is CardEvent.Pressed) buttons[event.button].second() else voice.close()
            false
        }))
    }
}
