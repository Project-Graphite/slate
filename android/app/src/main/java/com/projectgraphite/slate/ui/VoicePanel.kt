package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Section
import com.projectgraphite.slate.library.Hearing
import com.projectgraphite.slate.library.SaidWord
import com.projectgraphite.slate.library.commanded
import com.projectgraphite.slate.library.listening
import com.projectgraphite.slate.library.words
import com.projectgraphite.slate.link.VoicePiece
import com.projectgraphite.slate.widgets.VoiceMark
import kotlinx.coroutines.delay
import kotlinx.serialization.json.put

private const val THINKING = 2_000L
private const val HINTS = 3

@Composable
fun VoicePanel() {
    val slate = LocalSlate.current
    val hearing by slate.voice.hearing.collectAsStateWithLifecycle()
    val now = hearing
    when {
        now == Hearing.Quiet || now is Hearing.Open -> return
        now is Hearing.Listening && now.dictates -> TypingCard(now, now.words, now.typed)
        now is Hearing.Typed -> TypingCard(now, "", now.said)
        now is Hearing.Listening && now.learns && slate.sheets.stack.lastOrNull() is VoiceWordSheet -> return
        slate.voice.button.isEmpty || slate.sheets.stack.isNotEmpty() -> VoicePill(now)
    }
    if (now is Hearing.Listening && !now.dictates && !now.learns && now.words.isEmpty()) VoiceHints()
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

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun TypingCard(now: Hearing, words: String, typed: List<VoicePiece>) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val turn = now as? Hearing.Listening
    val chips = @Composable {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Choice("Undo", null) { slate.act("input.press") { put("keys", "ctrl+z") } }
            Choice("Enter", null) { slate.act("input.press") { put("keys", "enter") } }
            Choice("Your words", null) { slate.sheets.open(SettingsSheet(Section.VOICE, typing = true)) }
        }
    }
    BoxWithConstraints(
        Modifier.widthIn(max = if (slate.sheets.stack.isEmpty()) 800.dp else 560.dp).fillMaxWidth().shadow(12.dp, CardShape).background(palette.surface).border(1.dp, palette.outline, CardShape).padding(12.dp),
    ) {
        val wide = maxWidth > 640.dp
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Box(Modifier.clip(CircleShape).clickable(enabled = turn != null, onClickLabel = "Done speaking", role = Role.Button) { slate.voice.tap() }) {
                    VoiceMark(if (turn == null) "check" else if (turn.writes) "keyboard" else "dictate", 40.dp, turn != null)
                }
                if (words.isEmpty() && typed.isNotEmpty()) VoiceSentence(typed, Modifier.weight(1f))
                else if (words.isEmpty()) Text("Speak to type on the PC", Modifier.weight(1f), palette.muted, style = Type.strong)
                else Text(AnnotatedString(words), Modifier.weight(1f), style = Type.strong, maxLines = 3, overflow = TextOverflow.Ellipsis)
                if (wide) chips()
                GlyphButton("close", if (turn == null) "Close" else "Stop listening", size = 40.dp, glyph = 18.dp, onClick = slate.voice::close)
            }
            if (!wide) chips()
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun VoiceSentence(said: List<VoicePiece>, modifier: Modifier = Modifier) {
    val sheets = LocalSheets.current
    val words = remember(said) { said.words() }
    FlowRow(modifier) {
        words.forEachIndexed { at, word -> VoiceSaid(word, false) { sheets.open(VoiceWordSheet(said = words, at = at)) } }
    }
}

@Composable
fun VoiceSaid(word: SaidWord, chosen: Boolean, onClick: () -> Unit) {
    val palette = LocalPalette.current
    val back = if (chosen) palette.accent else palette.accent.copy(alpha = 0f)
    Text(
        AnnotatedString(word.text),
        Modifier.clip(ControlShape).background(back).clickable(onClickLabel = "Correct it", role = Role.Button, onClick = rememberPress(onClick)).padding(horizontal = 2.dp, vertical = 5.dp),
        if (chosen) palette.onInk else palette.ink,
        style = Type.strong.copy(textDecoration = if (word.heard == null) null else TextDecoration.Underline),
    )
}

@Composable
fun VoiceBubble(small: Boolean = false) {
    val slate = LocalSlate.current
    val off by slate.link.topics.off.value.collectAsStateWithLifecycle()
    if (off?.topics?.contains("voice") == true) return
    val hearing by slate.voice.hearing.collectAsStateWithLifecycle()
    Bubble("Voice command", "mic", small = small, active = hearing.commanded.listening) { slate.voice.tap() }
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
                    if (now is Hearing.Done) "check" else "mic",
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
