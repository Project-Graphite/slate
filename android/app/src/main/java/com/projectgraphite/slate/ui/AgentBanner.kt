package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.widgets.wants

@Composable
fun AgentBanner() {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    DisposableEffect(slate) {
        val holder = Any()
        val topics = slate.link.topics
        slate.link.hold(holder, mapOf(topics.agents.key to 2_000, topics.approvals.key to 2_000))
        onDispose { slate.link.hold(holder, null) }
    }
    val requests = rememberRequests()
    val request = requests.firstOrNull() ?: return
    DisposableEffect(slate) {
        val holder = Any()
        slate.link.hold(holder, mapOf(slate.link.topics.assistants.sessions.key to 5_000))
        onDispose { slate.link.hold(holder, null) }
    }
    if (slate.sheets.stack.lastOrNull() is RequestSheet) return
    Row(Modifier.fillMaxWidth().background(palette.raised).padding(horizontal = 24.dp, vertical = 10.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Glyph("sparkle", size = 24.dp)
        Column(Modifier.weight(1f).clickable(onClickLabel = "Read the request") { slate.sheets.open(RequestSheet(request.id)) }) {
            Line(listOfNotNull(sessionName(request), if (requests.size > 1) tr("1 of ${requests.size}") else null).joinToString(", "), style = Type.small, color = palette.muted)
            Line(wants(request), style = Type.strong)
            request.preview?.let { Line(it, style = Type.small, color = palette.muted) }
        }
        if (request.kind == "tool") {
            TextButton("Deny") { slate.decide(request, "deny") }
            key(request.id) { HoldButton("Hold to allow", icon = "check") { slate.decide(request, "allow") } }
        } else TextButton("Open") { slate.sheets.open(RequestSheet(request.id)) }
    }
}
