package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.AgentRequest
import com.projectgraphite.slate.link.OwnSession
import com.projectgraphite.slate.link.RequestBlock
import com.projectgraphite.slate.link.RequestBody
import com.projectgraphite.slate.link.SaidMessage
import com.projectgraphite.slate.link.SessionDetail
import com.projectgraphite.slate.link.read
import com.projectgraphite.slate.widgets.SessionRow
import com.projectgraphite.slate.widgets.Standing
import com.projectgraphite.slate.widgets.ago
import com.projectgraphite.slate.widgets.agentName
import com.projectgraphite.slate.widgets.agentRows
import com.projectgraphite.slate.widgets.does
import com.projectgraphite.slate.widgets.folderName
import com.projectgraphite.slate.widgets.row
import com.projectgraphite.slate.widgets.span
import com.projectgraphite.slate.widgets.tokens
import com.projectgraphite.slate.widgets.wants
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject
import java.util.Locale

private fun AgentRequest.action(name: String) = "${if (own) "approvals" else "agents"}.$name"

@Composable
fun rememberRequests(slate: Slate = LocalSlate.current): List<AgentRequest> {
    val topics = slate.link.topics
    val agents by topics.agents.value.collectAsStateWithLifecycle()
    val approvals by topics.approvals.value.collectAsStateWithLifecycle()
    return agents?.requests.orEmpty() + approvals?.requests.orEmpty().map { it.copy(own = true) }
}

@Composable
fun sessionName(request: AgentRequest): String? {
    val topics = LocalSlate.current.link.topics
    val agents by topics.agents.value.collectAsStateWithLifecycle()
    val own by topics.assistants.sessions.value.collectAsStateWithLifecycle()
    return agents?.sessions?.firstOrNull { it.id == request.session }?.title
        ?: own?.sessions?.firstOrNull { it.id == request.session }?.title
        ?: request.folder?.let(::folderName)
}

@Composable
fun Expiry(request: AgentRequest) {
    val left = request.expires - rememberTick(1_000)
    if (left > 0) Line("Expires in ${if (left < 60_000) "${left / 1_000} s" else span(left)}", style = Type.small, color = LocalPalette.current.muted)
}

private val deciding = mutableSetOf<Long>()

fun Slate.decide(request: AgentRequest, decision: String, extra: JsonObjectBuilder.() -> Unit = {}) {
    if (!deciding.add(request.id)) return
    scope.launch {
        perform(request.action("decide")) {
            put("id", request.id)
            put("session", request.session)
            put("decision", decision)
            extra()
        }
        deciding.remove(request.id)
    }
}

private fun Slate.onSession(action: String, id: String, extra: JsonObjectBuilder.() -> Unit = {}) = act(action) {
    put("session", id)
    extra()
}

private fun Slate.snooze(minutes: Int, session: String? = null) = act("agents.snooze") {
    put("minutes", minutes)
    session?.let { put("session", it) }
}

private fun until(millis: Long, now: Long) = if (millis > now) "for ${span(millis - now)}" else "until now"

@Composable
private fun <T> fetched(action: String, vararg keys: Any?, build: JsonObjectBuilder.() -> Unit, decode: (kotlinx.serialization.json.JsonElement) -> T): Result<T>? {
    val link = LocalSlate.current.link
    return produceState<Result<T>?>(null, *keys) {
        value = try {
            Result.success(decode(link.act(action, build)))
        } catch (error: ActionFailed) {
            Result.failure(error)
        }
    }.value
}

class RequestSheet(private val id: Long) : Sheet("Approval", wide = true) {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val agents by slate.link.topics.agents.value.collectAsStateWithLifecycle()
        var busy by remember { mutableStateOf(false) }
        val request = rememberRequests().firstOrNull { it.id == id } ?: return Text("This request was answered or it expired.", color = palette.muted)
        val body = fetched(request.action("request"), id, build = { put("id", request.id); put("session", request.session) }) { it.read<RequestBody>() }
        val session = agents?.sessions?.firstOrNull { it.id == request.session }
        var message by remember { mutableStateOf("") }
        val answer = { decision: String, extra: JsonObjectBuilder.() -> Unit ->
            if (!busy) {
                busy = true
                slate.scope.launch {
                    val done = slate.perform(request.action("decide")) {
                        put("id", request.id)
                        put("session", request.session)
                        put("decision", decision)
                        extra()
                    }
                    busy = false
                    if (done && sheets.stack.lastOrNull() === this@RequestSheet) sheets.back()
                }
            }
        }
        val words: JsonObjectBuilder.() -> Unit = { message.trim().takeIf { it.isNotEmpty() }?.let { put("message", it) } }
        Line(sessionName(request) ?: "Session", style = Type.small, color = palette.muted)
        Text(wants(request), style = Type.headline)
        Expiry(request)
        if (body == null) Text(request.preview ?: "Reading the request", color = palette.muted)
        body?.exceptionOrNull()?.let { Text(it.message.orEmpty(), color = palette.danger) }
        body?.getOrNull()?.blocks?.forEach { Block(it) }
        if (request.kind == "reply") {
            TextBox(message, "What should it do next", lines = 5) { message = it }
            TextButton("Send the reply", Modifier.fillMaxWidth(), "send", strong = true, enabled = message.isNotBlank()) { answer("answer", words) }
            TextButton("Let it finish", Modifier.fillMaxWidth(), "check") { answer("deny") {} }
        } else if (request.kind == "question") {
            Questions(request) { chosen -> answer("answer") { putJsonObject("answers") { chosen.forEach { (question, picked) -> put(question, picked) } } } }
            Heading("Or turn it down")
            if (!request.own || request.provider == "codex" || request.tool == "AskUserQuestion") TextBox(message, "Say what to do instead", lines = 3) { message = it }
            TextButton("Dismiss the question", Modifier.fillMaxWidth()) { answer("deny", words) }
        } else {
            val plan = request.kind == "plan"
            val read = body?.isSuccess == true
            if (read) HoldButton(if (plan) "Hold to approve the plan" else "Hold to allow", Modifier.fillMaxWidth(), "check") { answer("allow") {} }
            request.always?.let {
                Heading("Always allow covers")
                Text(it, style = Type.small)
                if (read) HoldButton("Hold to always allow", Modifier.fillMaxWidth()) { answer("always") {} }
            }
            Heading(if (plan) "Keep planning" else "Deny")
            TextBox(message, if (plan) "What should change in the plan" else "Message for the agent, if any", lines = 4) { message = it }
            TextButton(if (message.isBlank()) "Deny" else "Deny with this message", Modifier.fillMaxWidth()) { answer("deny", words) }
            if (request.stop) HoldButton("Hold to deny and stop", Modifier.fillMaxWidth(), "close") { answer("stop", words) }
        }
        if (session != null) TextButton("Open the session", Modifier.fillMaxWidth(), "message") { sheets.open(SessionSheet(request.session)) }
    }
}

@Composable
private fun Block(block: RequestBlock) {
    val palette = LocalPalette.current
    Heading(block.title)
    val style = if (block.title == "Plan" || block.title == "Why") Type.body else Type.small.copy(fontFamily = FontFamily.Monospace)
    Text(
        buildAnnotatedString {
            if (!block.diff) append(block.text)
            else block.text.lines().forEach { line ->
                withStyle(SpanStyle(color = if (line.startsWith("+")) palette.ink else if (line.startsWith("-")) palette.danger else palette.muted)) { append(line + "\n") }
            }
        },
        Modifier.fillMaxWidth().clip(ControlShape).background(palette.raised).padding(12.dp),
        style = style,
    )
}

@Composable
private fun Questions(request: AgentRequest, onSend: (Map<String, String>) -> Unit) {
    val palette = LocalPalette.current
    val chosen = remember(request.id) { mutableStateMapOf<String, List<String>>() }
    val typed = remember(request.id) { mutableStateMapOf<String, String>() }
    request.questions.forEach { question ->
        Text(question.text, style = Type.strong)
        if (question.multi) Line("Choose any that apply", style = Type.small, color = palette.muted)
        question.options.forEachIndexed { index, option ->
            val picked = chosen[question.text].orEmpty()
            Choice(option, option in picked, Modifier.fillMaxWidth(), question.hints.getOrNull(index)?.takeIf { it.isNotEmpty() }) {
                chosen[question.text] = if (!question.multi) listOf(option) else if (option in picked) picked - option else picked + option
                if (!question.multi) typed.remove(question.text)
            }
        }
        if (request.provider != "vibe") TextBox(typed[question.text].orEmpty(), "Or type your own answer", lines = 3) {
            typed[question.text] = it
            if (!question.multi && it.isNotBlank()) chosen.remove(question.text)
        }
    }
    val answers = request.questions.associate { question ->
        question.text to (chosen[question.text].orEmpty() + listOfNotNull(typed[question.text]?.trim()?.takeIf { it.isNotEmpty() })).joinToString(", ")
    }
    TextButton("Send the answer", Modifier.fillMaxWidth(), "send", strong = true, enabled = answers.values.all { it.isNotEmpty() }) { onSend(answers) }
}

class SessionSheet(private val id: String) : Sheet("Session", wide = true) {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val agents by slate.link.topics.agents.value.collectAsStateWithLifecycle()
        val lattice by slate.link.topics.lattice.value.collectAsStateWithLifecycle()
        val now = rememberTick(30_000)
        val live = agents?.sessions?.firstOrNull { it.id == id }
        val hidden = agents?.hidden?.firstOrNull { it.id == id }
        val session = live ?: hidden
        val stored = lattice?.sessions?.firstOrNull { it.id.substringAfterLast(':') == id.substringAfterLast(':') }
        val own by slate.link.topics.assistants.sessions.value.collectAsStateWithLifecycle()
        val direct = own?.sessions?.firstOrNull { it.id == id }
        if (session == null && stored?.state == null && direct != null) return DirectSession(direct, now)
        if (session == null && stored == null) return Text("This session is no longer listed.", color = palette.muted)

        val row = session?.row()
        Text(row?.title ?: stored?.title.orEmpty(), style = Type.headline)
        Line(
            listOfNotNull(row?.state ?: stored?.state ?: "Past", ago(now - (session?.at ?: stored?.at ?: now)), session?.snoozedUntil?.let { "snoozed ${until(it, slate.link.pcNow())}" }).joinToString(", "),
            style = Type.small,
            color = palette.muted,
        )
        (session?.doing ?: stored?.doing)?.let { Text(it) }
        rememberRequests().filter { it.session == id }.forEach { request ->
            TextButton(wants(request), Modifier.fillMaxWidth(), "bell", strong = true) { sheets.open(RequestSheet(request.id)) }
        }

        var asked by remember { mutableStateOf(0) }
        var sending by remember { mutableStateOf(false) }
        val detail = session?.let {
            fetched("agents.detail", id, it.at, it.queued, asked, build = { put("session", id) }) { found -> found.read<SessionDetail>() }
        }
        val known = detail?.getOrNull()
        detail?.exceptionOrNull()?.let { Text(it.message.orEmpty(), color = palette.danger) }

        if (known != null) {
            val cannot = known.cannot
            if (cannot != null) Text(cannot, color = palette.muted, style = Type.small)
            else {
                var text by remember { mutableStateOf("") }
                Heading("Send a prompt")
                TextBox(text, "What should it do next", lines = 5) { text = it }
                TextButton(if (row?.standing == Standing.WORKING) "Queue for when this turn ends" else "Send", Modifier.fillMaxWidth(), "send", strong = true, enabled = text.isNotBlank() && !sending) {
                    sending = true
                    slate.scope.launch {
                        val sent = slate.perform("agents.prompt") {
                            put("session", id)
                            put("text", text.trim())
                        }
                        if (sent) text = ""
                        sending = false
                        asked++
                    }
                }
            }
            known.prompts.asReversed().forEach { prompt ->
                Column(Modifier.fillMaxWidth().clip(ControlShape).background(palette.raised).padding(12.dp), Arrangement.spacedBy(6.dp)) {
                    Text(prompt.text, style = Type.small)
                    Line(prompt.reason ?: prompt.status.replaceFirstChar { it.uppercase() }, style = Type.small, color = palette.muted)
                    if (prompt.status == "queued") TextButton("Cancel this prompt", Modifier.fillMaxWidth(), "close") {
                        slate.act("agents.cancel") { put("id", prompt.id) }
                        asked++
                    }
                }
            }
        }

        if (session != null) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                if (session.state == "done") TextButton("Mark as seen", Modifier.weight(1f), "check") { slate.onSession("agents.seen", id) }
                if (session.snoozedUntil == null) TextButton("Snooze 30 min", Modifier.weight(1f), "moon") { slate.snooze(30, id) }
                else TextButton("End snooze", Modifier.weight(1f), "bell") { slate.snooze(0, id) }
                if (hidden == null) TextButton("Dismiss", Modifier.weight(1f), "close") {
                    slate.onSession("agents.dismiss", id)
                    sheets.back()
                } else TextButton("Bring back", Modifier.weight(1f), "refresh") { slate.onSession("agents.undismiss", id) }
            }
        }
        stored?.let {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                TextButton("Open in Lattice", Modifier.weight(1f), "monitor") { slate.act("lattice.open") { put("id", stored.id); put("resume", false) } }
                if (stored.resumable || stored.state != null) TextButton("Continue in Lattice", Modifier.weight(1f), "play", strong = true) { slate.act("lattice.open") { put("id", stored.id); put("resume", true) } }
            }
        }

        Facts(
            "Agent" to (session?.provider ?: stored?.agent)?.let(::agentName),
            "Account" to session?.account,
            "Folder" to (session?.folder ?: stored?.folder),
            "Branch" to (session?.branch ?: stored?.branch),
            "Model" to (session?.model ?: stored?.model),
            "Permission mode" to known?.mode,
            "Context used" to known?.usage?.context_tokens?.takeIf { it > 0 }?.let { "${tokens(it)} tokens" },
            "Tokens" to known?.usage?.let { "${tokens(it.input_tokens)} in, ${tokens(it.output_tokens)} out, ${tokens(it.cache_read_tokens + it.cache_creation_tokens)} cache" },
            "Subagents" to known?.usage?.subagent_tokens?.takeIf { it > 0 }?.let { "${tokens(it)} tokens" },
            "Cost" to known?.usage?.reported_cost_usd?.let { "$%.2f".format(Locale.ROOT, it) },
        )

        if (known == null) return
        if (known.tasks.isNotEmpty()) {
            Heading("Tasks, ${known.tasks.count { it.done }} of ${known.tasks.size} done")
            Bar(known.tasks.count { it.done }.toFloat() / known.tasks.size, Modifier.fillMaxWidth().padding(vertical = 2.dp))
            known.tasks.forEach { task ->
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
                    Glyph(if (task.done) "check" else "more", tint = if (task.done) palette.muted else palette.ink)
                    Text(task.subject, color = if (task.done) palette.muted else palette.ink, style = Type.small)
                }
            }
        }
        SaidMessages(known.messages)
        if (known.steps.isNotEmpty()) {
            Heading("Activity, newest first")
            known.steps.asReversed().forEach { step ->
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
                    Line(step.label, Modifier.weight(1f), Type.small, if (step.status == "failed") palette.danger else if (step.status == "running") palette.ink else palette.muted)
                    Line(if (step.status == "running") "Now" else ago(slate.link.pcNow() - step.at), style = Type.small, color = palette.muted)
                }
            }
        }
    }
}

@Composable
private fun SaidMessages(messages: List<SaidMessage>) {
    val palette = LocalPalette.current
    if (messages.isEmpty()) return
    Heading("Recent messages, newest first")
    messages.asReversed().forEach { message ->
        Column(Modifier.fillMaxWidth().clip(ControlShape).background(if (message.mine) palette.raised else palette.surface).padding(12.dp)) {
            Line(if (message.mine) "You" else "Agent", style = Type.small, color = palette.muted)
            Text(message.text, style = Type.small)
        }
    }
}

@Composable
private fun DirectSession(session: OwnSession, now: Long) {
    val sheets = LocalSheets.current
    Text(session.title ?: session.project ?: agentName(session.provider), style = Type.headline)
    Line(listOf(session.state.replaceFirstChar(Char::uppercase), ago(now - session.at)).joinToString(", "), style = Type.small, color = LocalPalette.current.muted)
    session.doing?.let { Text(it) }
    rememberRequests().filter { it.session == session.id }.forEach { request ->
        TextButton(wants(request), Modifier.fillMaxWidth(), "bell", strong = true) { sheets.open(RequestSheet(request.id)) }
    }
    Facts(
        "Agent" to agentName(session.provider),
        "Folder" to session.folder,
        "Branch" to session.branch,
        "Model" to session.model,
        "Tokens" to session.tokens?.let(::tokens),
        "Inside WSL" to session.where,
        "Turn running for" to session.since?.let { span(now - it) },
    )
    val said = fetched("sessions.messages", session.id, session.at, build = { put("session", session.id) }) { it.read<SessionDetail>() }
    said?.exceptionOrNull()?.let { Text(it.message.orEmpty(), style = Type.small, color = LocalPalette.current.muted) }
    said?.getOrNull()?.let { SaidMessages(it.messages) }
}

@Composable
private fun Facts(vararg facts: Pair<String, String?>) = facts.forEach { (name, value) ->
    if (value != null) Column {
        Line(name, style = Type.small, color = LocalPalette.current.muted)
        Text(value, style = Type.body)
    }
}

class AgentsSheet : Sheet("Agents", wide = true) {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val agents by slate.link.topics.agents.value.collectAsStateWithLifecycle()
        val lattice by slate.link.topics.lattice.value.collectAsStateWithLifecycle()
        val now = rememberTick(30_000)
        var filter by remember { mutableStateOf("all") }
        val own by slate.link.topics.assistants.sessions.value.collectAsStateWithLifecycle()
        val known = agents ?: return Text("Waiting for the PC.", color = palette.muted)
        val groupsShown = agentRows(known, lattice, "all", 87_600, now, own).values.flatten().mapNotNull { it.agent }.distinct()
        Options(listOf("all") + groupsShown, filter, { if (it == "all") "All" else agentName(it) }) { filter = it }
        rememberRequests().forEach { request ->
            TextButton("${sessionName(request) ?: "Session"}: ${wants(request)}", Modifier.fillMaxWidth(), "bell", strong = true) { sheets.open(RequestSheet(request.id)) }
        }
        val groups = agentRows(known, lattice, filter, 87_600, now, own)
        if (groups.isEmpty()) Text("No session to show.", color = palette.muted)
        groups.forEach { (standing, rows) ->
            Heading("${standing.title} (${rows.size})")
            if (standing == Standing.FINISHED && known.sessions.any { it.state == "done" }) TextButton("Clear finished", Modifier.fillMaxWidth(), "check") { slate.act("agents.clear") }
            rows.forEach { row -> SessionRow(row, false, now) { sheets.open(SessionSheet(row.id)) } }
        }
        val hidden = known.hidden.filter { filter == "all" || it.provider == filter }
        if (hidden.isNotEmpty()) {
            Heading("Dismissed (${hidden.size})")
            hidden.forEach { session -> SessionRow(session.row(), true, now) { sheets.open(SessionSheet(session.id)) } }
        }
        if (known.running) {
            Heading(known.snoozedUntil?.let { "Everything is snoozed ${until(it, slate.link.pcNow())}" } ?: "Snooze everything")
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                listOf(15, 30, 60, 120).forEach { TextButton(if (it < 60) "$it min" else "${it / 60} h", Modifier.weight(1f)) { slate.snooze(it) } }
                if (known.snoozedUntil != null) TextButton("End", Modifier.weight(1f), strong = true) { slate.snooze(0) }
            }
        }
        if (lattice?.running == true) TextButton("New session", Modifier.fillMaxWidth(), "plus") { sheets.open(NewSessionSheet()) }
        if (known.running) TextButton("Beacon settings", Modifier.fillMaxWidth(), "info") { sheets.open(BeaconSheet()) }
    }
}

private class BeaconSheet : Sheet("Beacon settings") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val agents by slate.link.topics.agents.value.collectAsStateWithLifecycle()
        val known = agents?.takeIf { it.running } ?: return Text("Beacon is not running on the PC.")
        val set = { key: String, value: JsonPrimitive -> slate.act("agents.config") { put(key, value) } }
        Heading("Call a quiet session stalled after")
        Options(listOf(5, 10, 20, 30), known.stallMinutes ?: 0, { "$it min" }) { set("stallMinutes", JsonPrimitive(it)) }
        Heading("Clear a finished session after")
        Options(listOf(0, 5, 10, 30, 60), known.clearMinutes ?: -1, { if (it == 0) "Never" else "$it min" }) { set("clearMinutes", JsonPrimitive(it)) }
        Heading("Answer sessions nobody is watching")
        Options(listOf(false, true), known.unattended == true, { if (it) "Yes" else "No" }) { set("unattended", JsonPrimitive(it)) }
    }
}

class NewSessionSheet : Sheet("New session") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val lattice by slate.link.topics.lattice.value.collectAsStateWithLifecycle()
        val board by slate.store.board.collectAsStateWithLifecycle()
        val known = lattice?.takeIf { it.running } ?: run {
            Text("Lattice is not open on the PC.")
            return TextButton("Open Lattice", Modifier.fillMaxWidth(), "monitor") { slate.act("open") { put("app", "Lattice") } }
        }
        var agent by remember { mutableStateOf(known.agents.firstOrNull()) }
        var folder by remember { mutableStateOf(known.folders.firstOrNull()) }
        Options(known.agents, agent.orEmpty(), ::agentName) { agent = it }
        TextButton("Start on the PC", Modifier.fillMaxWidth(), "play", strong = true, enabled = agent != null && folder != null) {
            slate.act("lattice.start") { put("agent", agent); put("folder", folder) }
            sheets.close()
        }
        Text("Type the first prompt in Lattice once it opens", color = palette.muted, style = Type.small)
        val home = board.pages.firstOrNull { page -> page.tiles.any { it.kind == Kind.KEYS } }
        val chosenAgent = agent
        val chosenFolder = folder
        if (home != null && chosenAgent != null && chosenFolder != null) TextButton("Add a key that starts this", Modifier.fillMaxWidth(), "plus") {
            val start = does("lattice.start", "agent" to JsonPrimitive(chosenAgent), "folder" to JsonPrimitive(chosenFolder))
            slate.store.changeTile(home.tiles.first { it.kind == Kind.KEYS }.id) { it.copy(keys = it.keys + DeckKey(label = folderName(chosenFolder), icon = "sparkle", action = start)) }
            slate.notify("Key added for ${folderName(chosenFolder)} on ${home.name}")
        }
        Heading("Folder")
        known.folders.forEach { Choice(folderName(it), it == folder, Modifier.fillMaxWidth(), it) { folder = it } }
    }
}
