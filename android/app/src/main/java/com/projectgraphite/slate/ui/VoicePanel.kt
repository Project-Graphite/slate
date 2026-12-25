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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.library.ANSWERABLE
import com.projectgraphite.slate.library.Hearing
import com.projectgraphite.slate.link.VoiceCommand

@Composable
fun VoicePanel() {
    val slate = LocalSlate.current
    val hearing by slate.voice.hearing.collectAsStateWithLifecycle()
    when (val now = hearing) {
        Hearing.Quiet -> Unit
        is Hearing.Open -> VoiceQuestion(now)
        else -> if (slate.voice.button.isEmpty || slate.sheets.stack.isNotEmpty()) VoicePill(now)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun VoiceQuestion(now: Hearing.Open) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val countdown = remember(now) { Countdown(ANSWERABLE) }
    LaunchedEffect(countdown) { countdown.run() }
    val (asks, under) = when (now) {
        Hearing.Barred -> "Slate may not use the microphone yet" to "What you say goes only to your PC, and the sound is not kept."
        Hearing.Missing -> "Voice needs its speech model first" to "It is downloaded to the PC once. After that it works without the internet."
        is Hearing.Asking -> "${now.what}?" to null
        is Hearing.Unsure -> "Did you mean one of these?" to null
    }
    Floating(countdown, palette.accent, palette.surface, Modifier.widthIn(max = 440.dp).fillMaxWidth()) {
        Column(Modifier.padding(12.dp), Arrangement.spacedBy(10.dp)) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Glyph(if (now is Hearing.Barred) "micOff" else "mic", size = 20.dp)
                Column(Modifier.weight(1f)) {
                    Text(asks, style = Type.strong)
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
                is Hearing.Asking -> Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                    TextButton("No", Modifier.weight(1f), onClick = slate.voice::close)
                    TextButton("Yes, do it", Modifier.weight(1f), strong = true) { slate.voice.say(listOf(now.words), sure = true) }
                }
                is Hearing.Unsure -> FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) {
                    now.maybe.forEach { near -> Choice(if (near.whole) near.name else "${near.name}: “${near.say}”", null) { if (near.whole) slate.voice.say(listOf(near.say)) else slate.voice.listen() } }
                    Choice("Make it a command", null) {
                        slate.voice.close()
                        slate.sheets.open(VoiceCommandSheet(VoiceCommand(say = listOf(now.words))))
                    }
                }
            }
        }
    }
}

@Composable
fun VoiceBubble(small: Boolean = false) {
    val slate = LocalSlate.current
    val off by slate.link.topics.off.value.collectAsStateWithLifecycle()
    if (off?.topics?.contains("voice") == true) return
    val hearing by slate.voice.hearing.collectAsStateWithLifecycle()
    Bubble("Voice command", "mic", small = small, active = hearing is Hearing.Listening) { slate.voice.tap() }
}

@Composable
private fun VoicePill(now: Hearing) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val loudness by slate.voice.loudness.collectAsStateWithLifecycle()
    val listening = now is Hearing.Listening
    Capsule {
        Box(Modifier.size(40.dp).clip(CircleShape).clickable(enabled = listening, onClickLabel = "Done speaking") { slate.voice.tap() }, Alignment.Center) {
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
        (now as? Hearing.Done)?.news?.let { Text(it, Modifier.padding(end = 14.dp), style = Type.strong) }
    }
}
