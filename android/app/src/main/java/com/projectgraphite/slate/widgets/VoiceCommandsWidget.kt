package com.projectgraphite.slate.widgets

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.library.Hearing
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Text
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.VoiceCommandsSheet

@Composable
fun VoiceCommandsWidget() {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val state by slate.link.topics.voice.state.value.collectAsStateWithLifecycle()
    val hearing by slate.voice.hearing.collectAsStateWithLifecycle()
    val listening = hearing is Hearing.Listening
    Card(title = "Voice commands", detail = VoiceCommandsSheet()) {
        BoxWithConstraints(Modifier.fillMaxSize().clip(CircleShape).clickable(onClickLabel = "Speak", onClick = slate.voice::tap)) {
            val tall = maxHeight > 96.dp
            val round = (if (tall) maxHeight - 52.dp else maxHeight).coerceIn(32.dp, 88.dp)
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
                Box(Modifier.size(round).clip(CircleShape).background(if (listening) palette.accent else palette.raised), Alignment.Center) {
                    Glyph("mic", tint = if (listening) palette.onInk else palette.ink, size = round * 0.45f, description = "Speak")
                }
                if (tall) Text(
                    if (listening) "Listening" else state?.heard?.firstOrNull()?.let { "“${it.text}”" } ?: "Tap and speak",
                    color = palette.muted, style = Type.small, textAlign = TextAlign.Center, maxLines = 2,
                )
            }
        }
    }
}
