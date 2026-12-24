package com.projectgraphite.slate.widgets

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.changedToUp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.library.Hearing
import com.projectgraphite.slate.library.Voice
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.CardShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Text
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.VoiceCommandsSheet

private const val TAPPED = 300L

private fun Modifier.held(voice: Voice) = pointerInput(voice) {
    awaitEachGesture {
        val down = awaitFirstDown()
        voice.press()
        while (true) {
            val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: return@awaitEachGesture voice.close()
            val brief = change.uptimeMillis - down.uptimeMillis < TAPPED
            if (change.changedToUp()) {
                change.consume()
                return@awaitEachGesture voice.release(tap = brief)
            }
            if (change.isConsumed || brief && (change.position - down.position).getDistance() > viewConfiguration.touchSlop) return@awaitEachGesture voice.close()
            if (change.positionChanged()) change.consume()
        }
    }
}

@Composable
fun VoiceCommandsWidget() {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val state by slate.link.topics.voice.state.value.collectAsStateWithLifecycle()
    val hearing by slate.voice.hearing.collectAsStateWithLifecycle()
    val loudness by slate.voice.loudness.collectAsStateWithLifecycle()
    val listening = hearing is Hearing.Listening
    val (words, under) = when (val now = hearing) {
        is Hearing.Listening -> now.words.ifEmpty { "Listening" } to "Let go when you are done"
        is Hearing.Working -> if (now.words.isEmpty()) "One moment" to "" else now.words to "One moment"
        is Hearing.Done -> now.did to "“${now.words}”"
        else -> if (state?.model?.ready == false) "Get the speech model" to "Tap to download it to the PC once" else "Hold and speak" to (state?.keyword?.ifEmpty { null }?.let { "Or say “$it” and a command" } ?: state?.shortcut?.let { "Or hold $it on the PC" } ?: "Or tap, and stop talking when you are done")
    }
    DisposableEffect(Unit) { onDispose { slate.voice.button = Rect.Zero } }
    Card(title = "Voice commands", detail = VoiceCommandsSheet()) {
        BoxWithConstraints(
            Modifier.fillMaxSize().clip(CardShape).background(if (listening) palette.accent.copy(alpha = 0.16f) else palette.raised)
                .onGloballyPositioned { slate.voice.button = it.boundsInWindow() }
                .held(slate.voice)
                .semantics {
                    contentDescription = "Speak"
                    onClick {
                        slate.voice.tap()
                        true
                    }
                },
            Alignment.Center,
        ) {
            val tall = maxHeight > 110.dp && maxWidth > 110.dp
            val roomy = tall && maxHeight > 170.dp
            val round = (if (tall) maxHeight * 0.4f else minOf(maxHeight, maxWidth) - 12.dp).coerceIn(28.dp, 96.dp)
            Column(Modifier.padding(8.dp), Arrangement.spacedBy(8.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
                Box(contentAlignment = Alignment.Center) {
                    if (listening) Box(
                        Modifier.size(round).graphicsLayer {
                            val scale = 1f + loudness * 0.35f
                            scaleX = scale
                            scaleY = scale
                        }.clip(CircleShape).background(palette.accent.copy(alpha = 0.3f)),
                    )
                    Box(Modifier.size(round).clip(CircleShape).background(if (listening) palette.accent else palette.surface), Alignment.Center) {
                        Glyph(if (hearing is Hearing.Done) "check" else "mic", tint = if (listening) palette.onInk else palette.ink, size = round * 0.45f)
                    }
                }
                if (tall) {
                    Text(words, style = Type.title, textAlign = TextAlign.Center, maxLines = 2)
                    if (roomy) Text(under, color = palette.muted, style = Type.small, textAlign = TextAlign.Center, maxLines = 2)
                }
            }
        }
    }
}
