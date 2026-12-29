package com.projectgraphite.slate.widgets

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Section
import com.projectgraphite.slate.library.Hearing
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.LocalStill
import com.projectgraphite.slate.ui.SettingsSheet
import com.projectgraphite.slate.ui.rememberPress

@Composable
fun DictationWidget() = Card(padding = 0.dp) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val hearing by slate.voice.hearing.collectAsStateWithLifecycle()
    val state by slate.link.topics.voice.state.value.collectAsStateWithLifecycle()
    val reaches by slate.voice.ready.collectAsStateWithLifecycle(true)
    val possible = reaches && state?.model?.ready != false
    val turn = (hearing as? Hearing.Listening)?.takeIf { it.dictates }
    val still = LocalStill.current
    if (!still) DisposableEffect(Unit) { onDispose { slate.voice.typingButton = Rect.Zero } }
    BoxWithConstraints(
        Modifier.fillMaxSize().background(palette.accent.copy(alpha = if (turn == null) 0f else 0.16f))
            .onGloballyPositioned { if (!still) slate.voice.typingButton = it.boundsInWindow() }
            .held(slate.voice, dictating = true)
            .semantics {
                contentDescription = "Voice typing"
                stateDescription = if (turn != null) (if (turn.writes) "Typing" else "Listening") else if (possible) "Ready" else "Unavailable"
                onClick {
                    slate.voice.tap(dictating = true)
                    true
                }
            },
        Alignment.Center,
    ) {
        val side = minOf(maxWidth, maxHeight)
        VoiceMark(if (turn?.writes == true) "keyboard" else "dictate", side * 0.74f, turn != null, possible)
        if (side > 140.dp) Box(
            Modifier.align(Alignment.TopEnd).size(48.dp).clip(CircleShape).clickable(onClickLabel = "Your words", onClick = rememberPress { sheets.open(SettingsSheet(Section.VOICE, typing = true)) }),
            Alignment.Center,
        ) { Glyph("more", tint = palette.faint, size = 16.dp) }
    }
}
