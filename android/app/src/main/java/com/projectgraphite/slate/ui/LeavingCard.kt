package com.projectgraphite.slate.ui

import android.Manifest
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.link.Front
import com.projectgraphite.slate.link.Leaving
import com.projectgraphite.slate.widgets.headline
import kotlinx.serialization.json.put

private const val WATCHED = 10

@Composable
fun LeavingCard(leaving: Leaving) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    Column(Modifier.fillMaxWidth().clip(CardShape).background(palette.raised).padding(16.dp), Arrangement.spacedBy(12.dp)) {
        Row(
            Modifier.fillMaxWidth().toggleable(leaving.on, role = Role.Switch) { on -> slate.act("senses.leaving") { put("on", on) } },
            Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
        ) {
            Glyph("leave", tint = palette.muted)
            Text("When you leave", Modifier.weight(1f), style = Type.headline)
            Knob(leaving.on, palette.surface)
        }
        if (!leaving.on || !allowed(Manifest.permission.CAMERA, "Allow the camera")) return@Column
        leaving.blocked?.let { blocked ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Glyph("warning", tint = palette.warning, size = 18.dp)
                Text(blocked, Modifier.weight(1f), color = palette.muted, style = Type.small)
            }
        }
        Stepped("Delay", leaving.times.map { "${it.value}" to it.title }, "${leaving.after}") { chosen -> slate.act("senses.leaving") { put("after", chosen.toInt()) } }
        Tiles(leaving.parts, 130.dp) { part, modifier ->
            val ink = if (part.on) palette.onInk else palette.ink
            Row(
                modifier.heightIn(min = 48.dp).clip(ControlShape).background(if (part.on) palette.accent else palette.surface).toggleable(part.on, role = Role.Checkbox) { on ->
                    slate.act("senses.leaving") {
                        put("part", part.id)
                        put("does", on)
                    }
                }.padding(horizontal = 12.dp, vertical = 8.dp),
                Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
            ) {
                Glyph(part.icon, tint = ink, size = 18.dp)
                Text(part.title, color = ink, style = Type.label, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        Row(
            Modifier.clip(ControlShape).clickable(role = Role.Button, onClick = rememberPress { slate.act("senses.rehearse") }).heightIn(min = 48.dp).padding(end = 12.dp),
            Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
        ) {
            Glyph("play", size = 20.dp)
            Column {
                Text("Preview", style = Type.label)
                Text(if (leaving.after == WATCHED) "Front camera stays on while Slate is on screen" else "Front camera active only when the PC is idle", color = palette.muted, style = Type.small)
            }
        }
    }
}
