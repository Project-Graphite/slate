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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.AgentRequest
import com.projectgraphite.slate.link.AgentSession
import com.projectgraphite.slate.link.Agents
import com.projectgraphite.slate.link.Lattice
import com.projectgraphite.slate.link.LatticeSession
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Choice
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.HoldButton
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalOpenSheet
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Sheet
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject

@Composable
fun AgentsWidget() {
    val slate = LocalSlate.current
    val open = LocalOpenSheet.current
    val agents by slate.link.topics.agents.value.collectAsStateWithLifecycle()
    val history by slate.link.topics.lattice.value.collectAsStateWithLifecycle()
    val known = agents
    val lattice = history
    val now = rememberTick(60_000)
    Card(title = "Agents") {
        if (known == null || lattice == null) return@Card Hint("Waiting for the PC")
        val others = remember(known, lattice) { lattice.beside(known) }
        LazyColumn(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            items(known.requests, { "request-${it.id}" }) { request -> Request(request, known.sessions.firstOrNull { it.id == request.session }) }
            items(known.sessions, { it.id }) { session ->
                val id = session.id.substringAfterLast(':')
                SessionRow(
                    icon = when {
                        session.state.startsWith("needs_") -> "bell"
                        session.state in listOf("working", "starting") -> "sparkle"
                        session.state in listOf("error", "stalled") -> "info"
                        session.state == "done" -> "check"
                        else -> "moon"
                    },
                    quiet = session.state == "idle",
                    title = session.title ?: session.project ?: "Session",
                    detail = session.doing?.lineSequence()?.first(),
                    place = listOfNotNull(session.provider, session.project).joinToString(", "),
                    time = if (session.tasks > 0) "${session.done} of ${session.tasks} tasks" else ago(now - session.at),
                    onOpen = { open(Sheet.Session(id)) }.takeIf { lattice.sessions.any { it.id == id } },
                )
            }
            if (!known.running) item("beacon") { Line("Beacon is not running, so approvals cannot be answered here", style = Type.small, color = LocalPalette.current.muted) }
            if (lattice.running) item("new") { TextButton("New session", Modifier.fillMaxWidth(), "plus") { open(Sheet.NewSession) } }
            else item("lattice") { TextButton("Open Lattice to see every session", Modifier.fillMaxWidth()) { slate.act("open") { put("app", "Lattice") } } }
            items(others, { "lattice-${it.id}" }) { session ->
                SessionRow(
                    icon = when (session.state) {
                        null -> if (session.pinned) "pin" else "message"
                        "Needs you" -> "bell"
                        "Working" -> "sparkle"
                        "Failed", "Stalled" -> "info"
                        "Finished" -> "check"
                        else -> "moon"
                    },
                    quiet = session.state == null || session.state == "Idle",
                    title = session.title,
                    detail = session.doing,
                    place = listOfNotNull(session.agent?.let(::agentName), session.folder?.let(::folderName)).joinToString(", "),
                    time = ago(now - session.at),
                    onOpen = { open(Sheet.Session(session.id)) },
                )
            }
        }
    }
}

fun Lattice.beside(agents: Agents): List<LatticeSession> {
    val shown = agents.sessions.map { it.id.substringAfterLast(':') }.toSet()
    return sessions.filter { it.id !in shown }
}

fun agentName(key: String) = when (key) {
    "claude" -> "Claude Code"
    "codex" -> "Codex"
    else -> "Antigravity"
}

fun folderName(path: String) = path.trimEnd('\\', '/').substringAfterLast('\\').substringAfterLast('/')

@Composable
private fun SessionRow(icon: String, quiet: Boolean, title: String, detail: String?, place: String, time: String, onOpen: (() -> Unit)?) = Row(
    Modifier.fillMaxWidth().clip(ControlShape).then(if (onOpen == null) Modifier else Modifier.clickable(role = Role.Button, onClick = rememberPress(onOpen))).padding(vertical = 4.dp),
    Arrangement.spacedBy(12.dp),
    Alignment.CenterVertically,
) {
    val palette = LocalPalette.current
    Glyph(icon, tint = if (quiet) palette.muted else palette.ink)
    Column(Modifier.weight(1f)) {
        Line(title, style = Type.strong)
        if (!detail.isNullOrEmpty()) Line(detail, style = Type.small, color = palette.muted)
    }
    Column(horizontalAlignment = Alignment.End) {
        Line(place, style = Type.small, color = palette.muted)
        Line(time, style = Type.small, color = palette.muted)
    }
}

@Composable
private fun Request(request: AgentRequest, session: AgentSession?) = Column(
    Modifier.fillMaxWidth().clip(ControlShape).background(LocalPalette.current.raised).padding(16.dp),
    Arrangement.spacedBy(12.dp),
) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val decide = { decision: String -> slate.act("agents") { put("id", request.id); put("decision", decision) } }
    Column {
        Line(session?.title ?: "Session", style = Type.small, color = palette.muted)
        Line(if (request.kind == "question") "Has a question" else if (request.plan != null) "Wants to start its plan" else "Wants to use ${request.tool}", style = Type.headline)
    }
    if (request.kind == "question" && request.questions.isNotEmpty()) return@Column Answers(request) { decide("deny") }
    (request.plan ?: request.preview)?.let {
        Text(
            it,
            Modifier.fillMaxWidth().heightIn(max = 220.dp).verticalScroll(rememberScrollState()),
            color = palette.muted,
            style = if (request.plan == null) Type.small.copy(fontFamily = FontFamily.Monospace) else Type.small,
            overflow = TextOverflow.Ellipsis,
        )
    }
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        TextButton("Deny", Modifier.weight(1f)) { decide("deny") }
        HoldButton("Hold to allow", Modifier.weight(1f), "check") { decide("allow") }
    }
}

@Composable
private fun Answers(request: AgentRequest, onDeny: () -> Unit) {
    val slate = LocalSlate.current
    val chosen = remember(request.id) { mutableStateMapOf<String, List<String>>() }
    request.questions.forEach { question ->
        Text(question.text, style = Type.body)
        question.options.forEach { option ->
            val picked = chosen[question.text].orEmpty()
            Choice(option, option in picked, Modifier.fillMaxWidth()) {
                chosen[question.text] = if (!question.multi) listOf(option) else if (option in picked) picked - option else picked + option
            }
        }
    }
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        TextButton("Dismiss", Modifier.weight(1f), onClick = onDeny)
        TextButton("Send", Modifier.weight(1f), strong = true, enabled = request.questions.all { chosen[it.text].orEmpty().isNotEmpty() }) {
            slate.act("agents") {
                put("id", request.id)
                put("decision", "answer")
                putJsonObject("answers") { chosen.forEach { (question, options) -> put(question, options.joinToString(", ")) } }
            }
        }
    }
}
