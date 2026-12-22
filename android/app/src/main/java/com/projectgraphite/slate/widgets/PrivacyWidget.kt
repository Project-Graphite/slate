package com.projectgraphite.slate.widgets

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.PRIVACY_NAMES
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.Privacy
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.PrivacySheet
import com.projectgraphite.slate.ui.Type
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.put

private val muteMicrophone = does("audio.mute", "side" to JsonPrimitive("input"))

private val nothing = KeyAction.Page("")

val privacyKeys = listOf(
    Ready("Privacy", "Microphone in use", "mic", muteMicrophone, topics = { listOf(privacy) }) {
        val privacy by link.topics.privacy.value.collectAsStateWithLifecycle()
        val board by store.board.collectAsStateWithLifecycle()
        privacy?.let { known ->
            val apps = known.listening(board.preferences.quietApps)
            Face(
                on = known.heard(board.preferences.quietApps),
                label = apps.firstOrNull(),
                icon = if (known.muted == true) "micOff" else "mic",
                note = if (known.muted == true) "Muted" else if (apps.isEmpty()) "Not in use" else "Listening",
            )
        }
    },
    Ready("Privacy", "Camera in use", "camera", does("privacy.show"), held = muteMicrophone, topics = { listOf(privacy) }) {
        val privacy by link.topics.privacy.value.collectAsStateWithLifecycle()
        val apps = privacy?.camera
        val app = apps?.firstOrNull()
        Face(
            on = app != null,
            label = app,
            note = if (apps == null) "Cannot tell" else if (app == null) "Not in use" else "Watching",
            tap = app?.let { does("privacy.show", "app" to JsonPrimitive(it)) } ?: nothing,
        )
    },
)

@Composable
fun PrivacySign() {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val privacy by slate.link.topics.privacy.value.collectAsStateWithLifecycle()
    val board by slate.store.board.collectAsStateWithLifecycle()
    val known = privacy ?: return
    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        if (known.listening(board.preferences.quietApps).isNotEmpty()) {
            GlyphButton(if (known.muted == true) "micOff" else "mic", "The microphone is in use", active = known.muted != true) { sheets.open(PrivacySheet()) }
        }
        if (!known.camera.isNullOrEmpty()) GlyphButton("camera", "The camera is in use", active = true) { sheets.open(PrivacySheet()) }
    }
}

@Composable
fun PrivacyWidget(tile: Tile) {
    val slate = LocalSlate.current
    val privacy by slate.link.topics.privacy.value.collectAsStateWithLifecycle()
    val board by slate.store.board.collectAsStateWithLifecycle()
    Card(title = "Microphone and camera", detail = PrivacySheet()) {
        val known = privacy ?: return@Card Hint("Waiting for the PC")
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val listening = known.listening(board.preferences.quietApps)
            val mic = @Composable { named: Boolean -> Sign(known, listening, named) }
            val camera = @Composable { named: Boolean -> CameraSign(known.camera, named) }
            val wide = maxWidth > 320.dp
            val roomy = maxWidth > 200.dp
            if (maxHeight < 96.dp) {
                Row(Modifier.fillMaxSize(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                    Box(Modifier.weight(1f)) { mic(wide && tile.shows(PRIVACY_NAMES)) }
                    Box(Modifier.weight(1f)) { camera(wide && tile.shows(PRIVACY_NAMES)) }
                }
            } else {
                Column(Modifier.fillMaxSize(), Arrangement.spacedBy(10.dp, Alignment.CenterVertically)) {
                    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                        Box(Modifier.weight(1f)) { mic(tile.shows(PRIVACY_NAMES)) }
                        if (known.muted != null && roomy) {
                            GlyphButton(
                                if (known.muted) "micOff" else "mic",
                                if (known.muted) "Unmute the microphone" else "Mute the microphone",
                                active = known.muted,
                            ) { slate.act("audio.mute") { put("side", "input") } }
                        }
                    }
                    camera(tile.shows(PRIVACY_NAMES))
                }
            }
        }
    }
}

@Composable
private fun Sign(privacy: Privacy, listening: List<String>, named: Boolean) = Sign(
    if (privacy.muted == true) "micOff" else "mic",
    privacy.muted != true && listening.isNotEmpty(),
    if (privacy.muted == true) "Muted" else if (listening.isEmpty()) "Not in use" else listening.joinToString(", "),
    "Microphone",
    named,
)

@Composable
private fun CameraSign(apps: List<String>?, named: Boolean) = Sign(
    "camera",
    !apps.isNullOrEmpty(),
    if (apps == null) "Cannot tell" else if (apps.isEmpty()) "Not in use" else apps.joinToString(", "),
    "Camera",
    named,
)

@Composable
private fun Sign(icon: String, on: Boolean, state: String, what: String, named: Boolean) {
    val palette = LocalPalette.current
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Box(Modifier.size(36.dp).clip(CircleShape).background(if (on) palette.accent else palette.raised), Alignment.Center) {
            Glyph(icon, tint = if (on) palette.onInk else palette.muted, size = 20.dp, description = "$what: $state")
        }
        if (named) Line(state, Modifier.weight(1f), Type.label, if (on) palette.ink else palette.muted)
    }
}
