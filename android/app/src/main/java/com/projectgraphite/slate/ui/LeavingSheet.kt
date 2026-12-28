package com.projectgraphite.slate.ui

import android.Manifest
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import kotlinx.serialization.json.put

private const val WATCHED = 10

class LeavingSheet : Sheet("When you leave") {
    override val topics = listOf("senses")

    @OptIn(ExperimentalLayoutApi::class)
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val state by slate.link.topics.senses.state.value.collectAsStateWithLifecycle()
        if (sensesOff()) return
        val leaving = state?.leaving ?: return Text("Waiting for the PC", color = palette.muted)
        SwitchRow("Enable when I leave", "Tap the device during the countdown to cancel.", leaving.on, Modifier.fillMaxWidth()) { on ->
            slate.act("senses.leaving") { put("on", on) }
        }
        if (leaving.on && allowed(Manifest.permission.CAMERA, "Allow the camera")) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            Glyph(if (leaving.blocked == null) "check" else "warning", tint = if (leaving.blocked == null) palette.positive else palette.warning, size = 18.dp)
            Text(leaving.blocked ?: "Ready. The camera recognises when you’re here.", Modifier.weight(1f), color = palette.muted, style = Type.small)
        }
        Heading("Delay after leaving")
        Segments(leaving.times.map { "${it.value}" to it.title }, "${leaving.after}") { chosen -> slate.act("senses.leaving") { put("after", chosen.toInt()) } }
        Text(if (leaving.after == WATCHED) "The front camera stays on while Slate is on screen." else "The front camera is active only when the PC is idle.", color = palette.muted, style = Type.small)
        Heading("What happens")
        FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp), maxItemsInEachRow = 2) {
            leaving.parts.forEach { part ->
                Choice(part.title, part.on, Modifier.weight(1f), icon = part.icon) {
                    slate.act("senses.leaving") {
                        put("part", part.id)
                        put("does", !part.on)
                    }
                }
            }
            if (leaving.parts.size % 2 == 1) Spacer(Modifier.weight(1f))
        }
        Text("When you return, Slate reverses these actions. Sign in to unlock the PC.", color = palette.muted, style = Type.small)
        Heading("Preview")
        TextButton("Preview now", Modifier.fillMaxWidth(), "play") { slate.act("senses.rehearse") }
        Text("Preview the countdown without running any actions.", color = palette.muted, style = Type.small)
    }
}
