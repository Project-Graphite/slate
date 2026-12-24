package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.ui.expecting
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.library.Hearing
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Text
import com.projectgraphite.slate.ui.Type
import kotlinx.serialization.json.put

@Composable
fun DictationWidget() = Card(padding = 12.dp) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val dictation by slate.link.topics.bridge.dictation.value.collectAsStateWithLifecycle()
    val (running, expect) = expecting(dictation?.running == true)
    val hearing by slate.voice.hearing.collectAsStateWithLifecycle()
    val words = (hearing as? Hearing.Listening)?.takeIf { it.dictates }?.words?.ifEmpty { null } ?: if (running) "Speak, and the PC types it" else "Speak, and the PC types it into the window in front"
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val toggle = @Composable { size: Int ->
            GlyphButton(if (running) "micOff" else "mic", if (running) "Stop voice typing" else "Start voice typing", size = size.dp, glyph = (size / 2).dp, active = running) { expect(!running) { slate.perform("dictation.toggle") } }
        }
        if (maxHeight < 150.dp) Row(Modifier.fillMaxSize(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            toggle(56)
            Text(words, Modifier.weight(1f), color = palette.muted, style = Type.small, maxLines = 4, overflow = TextOverflow.Ellipsis)
        }
        else Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
            Text(words, Modifier.weight(1f).fillMaxWidth(), color = palette.muted, style = Type.body, textAlign = TextAlign.Center, overflow = TextOverflow.Ellipsis)
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                GlyphButton("undo", "Undo") { slate.act("input.press") { put("keys", "ctrl+z") } }
                toggle(72)
                GlyphButton("check", "Press Enter") { slate.act("input.press") { put("keys", "enter") } }
            }
        }
    }
}
