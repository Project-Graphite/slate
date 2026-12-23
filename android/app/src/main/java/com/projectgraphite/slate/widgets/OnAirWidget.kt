package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.ui.Hint
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.AIR_LOOK
import com.projectgraphite.slate.board.AIR_PUSHED
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.link.Capture
import com.projectgraphite.slate.link.Obs
import com.projectgraphite.slate.link.Privacy
import com.projectgraphite.slate.link.PushedValue
import com.projectgraphite.slate.link.lit
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Type
import kotlinx.serialization.json.JsonPrimitive

data class Light(val name: String, val icon: String, val on: Boolean)

fun lights(privacy: Privacy?, quiet: List<String>, capture: Capture?, obs: Obs?, pushed: Map<String, PushedValue>?, name: String): List<Light> {
    val recording = capture?.recording == true || obs?.record?.on == true
    return listOfNotNull(
        Light("Mic", "mic", privacy?.heard(quiet) == true),
        Light("Camera", "camera", !privacy?.camera.isNullOrEmpty()),
        Light("Recording", "record", recording),
        Light("Live", "send", obs?.stream?.on == true),
        name.trim().takeIf(String::isNotEmpty)?.let { Light(it, "bolt", lit(pushed?.get(it)?.value)) },
    )
}

@Composable
private fun known(name: String, quiet: List<String>): List<Light>? {
    val topics = LocalSlate.current.link.topics
    val privacy by topics.privacy.value.collectAsStateWithLifecycle()
    val capture by topics.capture.value.collectAsStateWithLifecycle()
    val obs by topics.studio.obs.value.collectAsStateWithLifecycle()
    val pushed by topics.studio.pushed.value.collectAsStateWithLifecycle()
    return if (privacy == null && capture == null && obs == null && pushed == null) null else lights(privacy, quiet, capture, obs, pushed, name)
}

val onAirKey = Ready("Studio", "On air", "camera", does("device.dark", "from" to JsonPrimitive("onair")), careful = true, topics = { listOf(studio.obs, studio.pushed, privacy, capture) }) {
    val board by store.board.collectAsStateWithLifecycle()
    val on = (known("", board.preferences.quietApps) ?: return@Ready null).filter(Light::on)
    Face(on = on.isNotEmpty(), note = on.joinToString(", ") { it.name }.ifEmpty { "Off" })
}

@Composable
fun OnAirWidget(tile: Tile, quiet: List<String>) {
    val palette = LocalPalette.current
    Card(padding = 8.dp) {
        val all = known(tile[AIR_PUSHED], quiet) ?: return@Card Hint("Waiting for the PC")
        val on = all.filter(Light::on)
        if (tile[AIR_LOOK] == "lights") {
            BoxWithConstraints(Modifier.fillMaxSize()) {
                val named = maxHeight > 72.dp
                Row(Modifier.fillMaxSize(), Arrangement.spacedBy(6.dp)) {
                    all.forEach { light ->
                        val ink = if (light.on) palette.onInk else palette.faint
                        Column(
                            Modifier.weight(1f).fillMaxHeight().clip(ControlShape).background(if (light.on) palette.danger else palette.raised),
                            Arrangement.Center,
                            Alignment.CenterHorizontally,
                        ) {
                            Glyph(light.icon, tint = ink, size = 26.dp, description = "${light.name} ${if (light.on) "on" else "off"}")
                            if (named) Line(light.name, style = Type.small, color = ink)
                        }
                    }
                }
            }
        } else {
            val lit = on.isNotEmpty()
            Box(Modifier.fillMaxSize().clip(ControlShape).background(if (lit) palette.danger else palette.raised).padding(8.dp), Alignment.Center) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Line(if (lit) "On air" else "Off air", style = Type.headline, color = if (lit) palette.onInk else palette.muted)
                    if (lit) Line(on.joinToString(", ") { it.name }, style = Type.small, color = palette.onInk)
                }
            }
        }
    }
}
