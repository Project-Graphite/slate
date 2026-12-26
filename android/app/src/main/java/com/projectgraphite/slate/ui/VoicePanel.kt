package com.projectgraphite.slate.ui

import android.Manifest
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.library.Hearing
import com.projectgraphite.slate.library.listening
import com.projectgraphite.slate.link.VoiceAnswer
import com.projectgraphite.slate.link.VoiceCommand
import com.projectgraphite.slate.link.VoiceGuess
import kotlinx.coroutines.delay

private const val THINKING = 2_000L
private const val HINTS = 3

@Composable
fun VoicePanel() {
    val slate = LocalSlate.current
    val hearing by slate.voice.hearing.collectAsStateWithLifecycle()
    val now = hearing
    when {
        now == Hearing.Quiet -> return
        now is Hearing.Open -> VoiceCard(now)
        slate.voice.button.isEmpty || slate.sheets.stack.isNotEmpty() -> VoicePill(now)
    }
    if (now is Hearing.Listening && !now.dictates && now.words.isEmpty()) VoiceHints()
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun VoiceHints() {
    val slate = LocalSlate.current
    val suggestions by slate.voice.suggestions.collectAsStateWithLifecycle()
    val waited by produceState(false) {
        delay(THINKING)
        value = true
    }
    if (waited) FlowRow(Modifier.widthIn(max = 640.dp), Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Arrangement.spacedBy(8.dp)) {
        suggestions.take(HINTS).forEach { one -> Choice("“$one”", null) { slate.voice.say(one) } }
    }
}

@Composable
private fun VoiceCard(now: Hearing.Open) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val answered = now as? Hearing.Answered
    val countdown = remember(answered?.answer ?: now, answered?.listens) { Countdown(now.lasts) }
    if (answered?.listens != true) LaunchedEffect(countdown) { countdown.run() }
    val (over, main, under) = when (now) {
        Hearing.Barred -> Triple(null, "Slate may not use the microphone yet", "What you say goes only to your PC, and the sound is not kept.")
        Hearing.Missing -> Triple(null, "Voice needs its speech model first", "It is downloaded to the PC once. After that it works without the internet.")
        is Hearing.Answered -> with(now.answer) {
            val asks = ask ?: sure?.let { if (it.endsWith('?')) it else "$it?" } ?: "Did you mean one of these?".takeIf { maybe.isNotEmpty() }
            Triple(text.ifEmpty { null }?.let { "“$it”" }, listOfNotNull(told.ifEmpty { null }, asks).joinToString("\n"), null)
        }
    }
    Floating(countdown, palette.accent, palette.surface, Modifier.widthIn(max = 480.dp).fillMaxWidth()) {
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(12.dp), Arrangement.spacedBy(10.dp)) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Glyph(if (now == Hearing.Barred) "micOff" else if (answered?.answer?.did != null) "check" else "mic", size = 20.dp)
                Column(Modifier.weight(1f)) {
                    over?.let { Text(it, color = palette.muted, style = Type.small, maxLines = 2, overflow = TextOverflow.Ellipsis) }
                    Text(main, style = Type.strong)
                    under?.let { Text(it, color = palette.muted, style = Type.small) }
                }
                GlyphButton("close", "Close", size = 40.dp, onClick = slate.voice::close)
            }
            when (now) {
                Hearing.Barred -> if (allowed(Manifest.permission.RECORD_AUDIO, "Allow the microphone")) LaunchedEffect(Unit) { slate.voice.listen() }
                Hearing.Missing -> TextButton("Get it", Modifier.fillMaxWidth(), "download", strong = true) {
                    slate.act("voice.model")
                    slate.voice.close()
                    slate.sheets.open(VoiceCommandsSheet())
                }
                is Hearing.Answered -> {
                    VoiceReplies(now.answer)
                    if (now.listens) Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                        VoiceDot(20.dp)
                        Text(now.words.ifEmpty { "Still listening" }, color = palette.muted, style = Type.small, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun VoiceReplies(answer: VoiceAnswer) {
    val slate = LocalSlate.current
    var wrong by remember(answer) { mutableStateOf(false) }
    if (answer.sure != null) return Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        TextButton("No", Modifier.weight(1f), onClick = slate.voice::deny)
        TextButton("Yes, do it", Modifier.weight(1f), strong = true) { slate.voice.say(answer.text.ifEmpty { "yes" }, sure = true) }
    }
    val meant = { near: VoiceGuess ->
        when {
            near.id.isNotEmpty() -> slate.voice.meant(answer.text, near.id)
            near.whole -> slate.voice.say(near.say)
            else -> slate.voice.listen()
        }
    }
    FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) {
        answer.choices.forEach { one -> Choice(one, null) { slate.voice.say(one) } }
        answer.maybe.forEach { near -> Choice(if (near.whole || near.id.isNotEmpty()) near.name.ifEmpty { near.say } else "${near.name}: “${near.say}”", null) { meant(near) } }
        if (answer.maybe.isNotEmpty()) Choice("Make it a command", null) {
            slate.voice.close()
            slate.sheets.open(VoiceCommandSheet(VoiceCommand(say = listOf(answer.text))))
        }
        if (answer.undo && !wrong) Choice("Undo", null, onClick = slate.voice::undo)
        if (wrong) answer.others.forEach { near -> Choice(near.name, null) { meant(near) } }
        else if (answer.others.isNotEmpty()) Choice("No, I meant…", null) { wrong = true }
    }
}

@Composable
private fun VoiceDot(size: Dp) {
    val palette = LocalPalette.current
    val loudness by LocalSlate.current.voice.loudness.collectAsStateWithLifecycle()
    Box(Modifier.size(size), Alignment.Center) {
        Box(
            Modifier.size(size * 0.7f).graphicsLayer {
                val scale = 1f + loudness * 0.4f
                scaleX = scale
                scaleY = scale
            }.clip(CircleShape).background(palette.accent.copy(alpha = 0.25f)),
        )
        Box(Modifier.size(size * 0.4f).clip(CircleShape).background(palette.accent))
    }
}

@Composable
fun VoiceBubble(small: Boolean = false) {
    val slate = LocalSlate.current
    val off by slate.link.topics.off.value.collectAsStateWithLifecycle()
    if (off?.topics?.contains("voice") == true) return
    val hearing by slate.voice.hearing.collectAsStateWithLifecycle()
    Bubble("Voice command", "mic", small = small, active = hearing.listening) { slate.voice.tap() }
}

@Composable
private fun VoicePill(now: Hearing) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val loudness by slate.voice.loudness.collectAsStateWithLifecycle()
    val listening = now is Hearing.Listening
    Capsule {
        Box(
            Modifier.size(40.dp).clip(CircleShape).clickable(enabled = listening, onClickLabel = "Done speaking", role = Role.Button) { slate.voice.tap() }
                .semantics { contentDescription = "Voice command" },
            Alignment.Center,
        ) {
            if (listening) Box(
                Modifier.size(28.dp).graphicsLayer {
                    val scale = 1f + loudness * 0.4f
                    scaleX = scale
                    scaleY = scale
                }.clip(CircleShape).background(palette.accent.copy(alpha = 0.25f)),
            )
            Box(Modifier.size(28.dp).clip(CircleShape).background(if (listening) palette.accent else palette.raised), Alignment.Center) {
                Glyph(
                    if (now is Hearing.Done) "check" else if (now is Hearing.Listening && now.dictates) "keyboard" else "mic",
                    tint = if (listening) palette.onInk else palette.ink,
                    size = 18.dp,
                )
            }
        }
        if (listening) GlyphButton("close", "Stop listening", size = 40.dp, glyph = 18.dp, onClick = slate.voice::close)
        val words = when (now) {
            is Hearing.Done -> now.news
            is Hearing.Listening -> now.words
            is Hearing.Working -> now.words
            else -> null
        }
        words?.ifEmpty { null }?.let { Text(it, Modifier.widthIn(max = 420.dp).padding(end = 14.dp), style = Type.strong, maxLines = 2, overflow = TextOverflow.Ellipsis) }
    }
}
