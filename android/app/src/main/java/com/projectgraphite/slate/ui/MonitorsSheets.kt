package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.widgets.MonitorLevel
import kotlinx.serialization.json.put

class MonitorsSheet : Sheet("Monitors") {
    override val topics = listOf("monitors", "personal")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val state by slate.link.topics.monitors.value.collectAsStateWithLifecycle()
        val personal by slate.link.topics.personal.value.collectAsStateWithLifecycle()
        val all = state?.monitors ?: return Text("Reading the monitors. This takes a few seconds.", color = palette.muted)
        if (all.isEmpty()) Text("No monitor found.", color = palette.muted)
        all.forEach { screen ->
            key(screen.id) {
                Heading("${screen.name}, ${if (screen.primary) "main screen" else "screen ${screen.number}"}")
                val power = personal?.keys?.firstOrNull { it.monitor == screen.id }
                if (screen.brightness == null && screen.contrast == null && power == null) {
                    Text("This screen cannot be changed from the PC.", color = palette.muted)
                }
                screen.brightness?.let { MonitorLevel(screen, "brightness", it, "Brightness") }
                screen.contrast?.let { MonitorLevel(screen, "contrast", it, "Contrast") }
                when (power?.on) {
                    true -> HoldButton("Hold to turn this screen off", Modifier.fillMaxWidth(), "power") { slate.act(power.act) { put("on", false) } }
                    false -> TextButton("Turn this screen on", Modifier.fillMaxWidth(), "power", strong = true) { slate.act(power.act) { put("on", true) } }
                    null -> {}
                }
            }
        }
    }
}
