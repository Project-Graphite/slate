package com.projectgraphite.slate.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.json.put

private fun Slate.muteMicrophone() = act("audio.mute") { put("side", "input") }

@Composable
private fun AppRow(app: String, detail: String) {
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(onClick = rememberPress { sheets.open(PrivacyAppSheet(app)) }),
        Arrangement.spacedBy(14.dp),
        Alignment.CenterVertically,
    ) {
        AppIcon("program", app, Modifier.size(32.dp), LocalSlate.current.store.board.collectAsStateWithLifecycle().value.preferences.colour)
        Column(Modifier.weight(1f)) {
            Line(app, style = Type.strong)
            Line(detail, style = Type.small, color = palette.muted)
        }
        Glyph("more", tint = palette.faint, size = 16.dp)
    }
}

class PrivacySheet : Sheet("Microphone and camera") {
    override val topics = listOf("privacy")
    override val kind = Kind.PRIVACY

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val privacy by slate.link.topics.privacy.value.collectAsStateWithLifecycle()
        val board by slate.store.board.collectAsStateWithLifecycle()
        val known = privacy ?: return Text("Waiting for the PC", color = palette.muted)
        Heading("Microphone")
        if (known.muted == null) Text("This PC has no microphone.", color = palette.muted)
        else TextButton(if (known.muted) "Unmute the microphone" else "Mute the microphone", Modifier.fillMaxWidth(), if (known.muted) "micOff" else "mic", strong = known.muted) { slate.muteMicrophone() }
        val listening = known.listening(board.preferences.quietApps)
        if (listening.isEmpty()) Text("No app is using it.", color = palette.muted)
        listening.forEach { AppRow(it, if (known.muted == true) "In use, muted" else "Listening now") }
        Heading("Camera")
        val watching = known.camera
        if (watching == null) Text("Slate cannot tell whether the camera is in use.", color = palette.muted)
        else if (watching.isEmpty()) Text("No app is using it.", color = palette.muted)
        watching?.forEach { AppRow(it, "Watching now") }
    }
}

class PrivacyAppSheet(private val app: String) : Sheet(app) {
    override val topics = listOf("privacy")
    override val kind = Kind.PRIVACY

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val privacy by slate.link.topics.privacy.value.collectAsStateWithLifecycle()
        val known = privacy ?: return Text("Waiting for the PC", color = palette.muted)
        val uses = listOfNotNull("microphone".takeIf { app in known.mic }, "camera".takeIf { app in known.camera.orEmpty() })
        Text(if (uses.isEmpty()) "Not using the microphone or camera now." else "Using the ${uses.joinToString(" and the ")}.", color = palette.muted)
        TextButton("Bring window to front", Modifier.fillMaxWidth(), "monitor") { slate.act("privacy.show") { put("app", app) } }
        if (app in known.mic && known.muted != null) {
            TextButton(if (known.muted) "Unmute the microphone" else "Mute the microphone", Modifier.fillMaxWidth(), if (known.muted) "micOff" else "mic") { slate.muteMicrophone() }
        }
    }
}
