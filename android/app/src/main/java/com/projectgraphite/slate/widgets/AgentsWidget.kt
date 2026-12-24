package com.projectgraphite.slate.widgets

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.AGENT_ROWS
import com.projectgraphite.slate.board.AGENT_SHOWN
import com.projectgraphite.slate.board.RECENT
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.link.AgentRequest
import com.projectgraphite.slate.ui.AgentsSheet
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.HoldButton
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.Expiry
import com.projectgraphite.slate.ui.LocalTile
import com.projectgraphite.slate.ui.NewSessionSheet
import com.projectgraphite.slate.ui.RequestSheet
import com.projectgraphite.slate.ui.SessionSheet
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.decide
import com.projectgraphite.slate.ui.plain
import com.projectgraphite.slate.ui.rememberRequests
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.rememberTick
import com.projectgraphite.slate.ui.sessionName

@Composable
fun AgentsWidget() {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val tile = checkNotNull(LocalTile.current)
    val agents by slate.link.topics.agents.value.collectAsStateWithLifecycle()
    val lattice by slate.link.topics.lattice.value.collectAsStateWithLifecycle()
    val own by slate.link.topics.assistants.sessions.value.collectAsStateWithLifecycle()
    val now = rememberTick(60_000)
    val asked = rememberRequests()
    val answerable by slate.link.topics.approvals.value.collectAsStateWithLifecycle()
    val filter = tile[AGENT_SHOWN]
    Card(
        title = "Agents",
        detail = AgentsSheet(),
        corner = agents?.snoozedUntil?.let { { Line("Snoozed", style = Type.small, color = LocalPalette.current.muted) } },
    ) {
        val known = agents ?: return@Card Hint("Waiting for the PC")
        val groups = agentRows(known, lattice, filter, tile[RECENT].toInt(), now, own)
        val requests = asked.filter { request -> filter == "all" || (request.provider ?: known.sessions.firstOrNull { it.id == request.session }?.provider) == filter }
        LazyColumn(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            items(requests, { "request-${it.id}" }) { request -> RequestCard(request) }
            if (!known.running && answerable?.on != true) item("approvals") { Line("Turn on approvals in Slate on the PC, under Mods", style = Type.small, color = LocalPalette.current.muted) }
            groups.forEach { (standing, rows) ->
                item(standing.name) { Line("${standing.title} (${rows.size})", Modifier.padding(top = 4.dp), Type.label, LocalPalette.current.muted) }
                items(rows, { it.id }) { row -> SessionRow(row, tile[AGENT_ROWS] == "compact", now) { sheets.open(SessionSheet(row.id, row.title)) } }
            }
            if (requests.isEmpty() && groups.isEmpty()) item("quiet") { Line("No agent is doing anything", style = Type.small, color = LocalPalette.current.muted) }
            if (lattice?.running == true) item("new") { TextButton("New session", Modifier.fillMaxWidth(), "plus") { sheets.open(NewSessionSheet()) } }
        }
    }
}

private fun stateIcon(row: AgentRow) = when {
    row.standing == Standing.NEEDS && row.state in listOf("Failed", "Stalled") -> "info"
    row.standing == Standing.NEEDS -> "bell"
    row.standing == Standing.WORKING -> "sparkle"
    row.standing == Standing.FINISHED -> "check"
    row.state == "Pinned" -> "pin"
    !row.live -> "message"
    else -> "moon"
}

@Composable
fun SessionRow(row: AgentRow, compact: Boolean, now: Long, onOpen: () -> Unit) = Row(
    Modifier.fillMaxWidth().clip(ControlShape).clickable(role = Role.Button, onClick = rememberPress(onOpen)).heightIn(min = 48.dp).padding(vertical = 4.dp),
    Arrangement.spacedBy(12.dp),
    Alignment.CenterVertically,
) {
    val palette = LocalPalette.current
    val state = if (row.snoozed) "${row.state}, snoozed" else row.state
    Glyph(stateIcon(row), tint = if (row.standing == Standing.EARLIER) palette.muted else palette.ink)
    Column(Modifier.weight(1f)) {
        Line(row.title, style = Type.strong)
        if (!compact && !row.detail.isNullOrEmpty()) Text(row.detail, color = palette.muted, style = Type.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
    Column(horizontalAlignment = Alignment.End) {
        Line(state, style = Type.small, color = if (row.state == "Failed") palette.danger else if (row.standing == Standing.EARLIER) palette.muted else palette.ink)
        if (!compact) {
            Line(
                listOfNotNull(
                    row.agent?.let(::agentName),
                    row.project,
                    if (row.tasks > 0) "${row.done} of ${row.tasks}" else null,
                    if (row.queued > 0) "${row.queued} queued" else null,
                    ago(now - row.at),
                ).joinToString(", "),
                style = Type.small,
                color = palette.muted,
            )
        }
    }
}

@Composable
private fun RequestCard(request: AgentRequest) = Column(
    Modifier.fillMaxWidth().clip(ControlShape).background(LocalPalette.current.raised)
        .clickable(onClickLabel = "Read it all", role = Role.Button, onClick = LocalSheets.current.let { sheets -> rememberPress { sheets.open(RequestSheet(request)) } })
        .padding(14.dp),
    Arrangement.spacedBy(10.dp),
) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    Column {
        Line(sessionName(request) ?: "Session", style = Type.small, color = palette.muted)
        Line(wants(request), style = Type.headline)
        Expiry(request)
    }
    (request.plan?.let(::plain) ?: request.preview ?: request.questions.firstOrNull()?.text?.let(::plain))?.let {
        Text(it, color = palette.muted, style = if (request.kind == "tool") Type.small.copy(fontFamily = FontFamily.Monospace) else Type.small, maxLines = 3, overflow = TextOverflow.Ellipsis)
    }
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        if (request.kind == "tool") {
            TextButton("Deny", Modifier.weight(1f)) { slate.decide(request, "deny") }
            HoldButton("Hold to allow", Modifier.weight(1f), "check") { slate.decide(request, "allow") }
        } else {
            TextButton(if (request.kind == "plan") "Read the plan" else if (request.kind == "reply") "Reply" else "Answer", Modifier.weight(1f), strong = true) { sheets.open(RequestSheet(request)) }
        }
    }
}

fun wants(request: AgentRequest) = when (request.kind) {
    "question" -> "Has a question"
    "plan" -> "Wants to start its plan"
    "reply" -> "Finished its turn"
    else -> "Wants to use ${request.tool}"
}
