package com.projectgraphite.slate.ui

import android.Manifest
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.library.Hearing
import com.projectgraphite.slate.link.VoiceCommand

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun VoicePanel() {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val hearing by slate.voice.hearing.collectAsStateWithLifecycle()
    val simple = hearing is Hearing.Listening || hearing is Hearing.Working || hearing is Hearing.Done
    if (simple && !slate.voice.button.isEmpty && sheets.stack.isEmpty()) return
    val (words, under) = when (val now = hearing) {
        Hearing.Quiet -> return
        Hearing.Barred -> "Slate may not use the microphone yet" to "What you say goes only to your PC, and nothing of it is kept."
        Hearing.Missing -> "Voice needs its speech model first" to "It is downloaded to the PC once. After that it works without the internet."
        is Hearing.Listening -> now.words.ifEmpty { "Listening" } to if (now.dictates) "It is typed into the window in front. Say “new line”, “scratch that” or “stop dictating”" else "Try “volume 30”, “open Chrome”, “timer 10 minutes” or “help”"
        is Hearing.Working -> if (now.words.isEmpty()) "One moment" to "" else now.words to "One moment"
        is Hearing.Done -> now.did to "“${now.words}”"
        is Hearing.Asking -> "${now.what}?" to "“${now.words}”"
        is Hearing.Unsure -> "“${now.words}”" to if (now.maybe.isEmpty()) "Not one of your commands" else "Not one of your commands. Close to it:"
        is Hearing.Failed -> now.why to ""
    }
    Box(Modifier.fillMaxSize().padding(16.dp), Alignment.BottomCenter) {
        Column(
            Modifier.widthIn(max = 620.dp).fillMaxWidth().clip(CardShape).background(palette.surface).border(1.dp, palette.outline, CardShape).padding(16.dp),
            Arrangement.spacedBy(12.dp),
        ) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
                Ear(hearing)
                Column(Modifier.weight(1f), Arrangement.spacedBy(4.dp)) {
                    Text(words, style = Type.title, maxLines = 3)
                    if (under.isNotEmpty()) Text(under, color = palette.muted, style = Type.small)
                }
                GlyphButton("close", "Stop listening", onClick = slate.voice::close)
            }
            when (val now = hearing) {
                Hearing.Barred -> if (allowed(Manifest.permission.RECORD_AUDIO, "Allow the microphone")) LaunchedEffect(Unit) { slate.voice.listen() }
                Hearing.Missing -> TextButton("Get it", Modifier.fillMaxWidth(), "download", strong = true) {
                    slate.act("voice.model")
                    slate.voice.close()
                    sheets.open(VoiceCommandsSheet())
                }
                is Hearing.Asking -> Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                    TextButton("No", Modifier.weight(1f), onClick = slate.voice::close)
                    TextButton("Yes, do it", Modifier.weight(1f), strong = true) { slate.voice.say(listOf(now.words), sure = true) }
                }
                is Hearing.Unsure -> FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) {
                    now.maybe.forEach { near -> Choice(if (near.whole) near.name else "${near.name}: “${near.say}”", null) { if (near.whole) slate.voice.say(listOf(near.say)) else slate.voice.listen() } }
                    Choice("Make it a command", null) {
                        slate.voice.close()
                        sheets.open(VoiceCommandSheet(VoiceCommand(say = listOf(now.words))))
                    }
                    Choice("Try again", null) { slate.voice.listen() }
                }
                is Hearing.Failed -> TextButton("Try again", Modifier.fillMaxWidth(), "mic") { slate.voice.listen() }
                else -> Unit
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
private fun Ear(hearing: Hearing) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val loudness by slate.voice.loudness.collectAsStateWithLifecycle()
    val listening = hearing is Hearing.Listening
    Box(Modifier.size(56.dp).clickable(enabled = listening, onClickLabel = "Done speaking") { slate.voice.tap() }, Alignment.Center) {
        if (listening) Box(
            Modifier.size(40.dp).graphicsLayer {
                val scale = 1f + loudness * 0.4f
                scaleX = scale
                scaleY = scale
            }.clip(CircleShape).background(palette.accent.copy(alpha = 0.25f)),
        )
        Box(Modifier.size(40.dp).clip(CircleShape).background(if (listening) palette.accent else palette.raised), Alignment.Center) {
            Glyph(
                when (hearing) {
                    is Hearing.Done -> "check"
                    is Hearing.Barred -> "micOff"
                    else -> "mic"
                },
                tint = if (listening) palette.onInk else palette.ink,
            )
        }
    }
}
