package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.AgentRequest
import com.projectgraphite.slate.link.AgentSession
import com.projectgraphite.slate.link.LatticeSession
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
import com.projectgraphite.slate.widgets.clockTime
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

class RequestSheet(private val request: AgentRequest) : Sheet(wants(request), wide = true, scrolls = false) {
    @Composable
    override fun RowScope.Actions() {
        val sheets = LocalSheets.current
        val name = sessionName(request) ?: "Session"
        if (found(request.session).row != null) GlyphButton("message", "Open the session") { sheets.open(SessionSheet(request.session, name)) }
    }

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        var busy by remember { mutableStateOf(false) }
        if (rememberRequests().none { it.id == request.id }) return Text("This request was answered or it expired.", color = palette.muted)
        val body = fetched(request.action("request"), request.id, build = { put("id", request.id); put("session", request.session) }) { it.read<RequestBody>() }
        var message by remember { mutableStateOf("") }
        val chosen = remember { mutableStateMapOf<String, List<String>>() }
        val typed = remember { mutableStateMapOf<String, String>() }
        val decide: suspend (String, JsonObjectBuilder.() -> Unit) -> Boolean = { decision, extra ->
            val done = slate.perform(request.action("decide")) {
                put("id", request.id)
                put("session", request.session)
                put("decision", decision)
                extra()
            }
            if (done && sheets.stack.lastOrNull() === this@RequestSheet) sheets.back()
            done
        }
        val answer = { decision: String, extra: JsonObjectBuilder.() -> Unit ->
            if (!busy) {
                busy = true
                slate.scope.launch {
                    decide(decision, extra)
                    busy = false
                }
            }
        }
        val words: JsonObjectBuilder.() -> Unit = { message.trim().takeIf { it.isNotEmpty() }?.let { put("message", it) } }
        val plan = request.kind == "plan"
        val read = body?.isSuccess == true
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
            Line(sessionName(request) ?: "Session", Modifier.weight(1f), Type.small, palette.muted)
            Expiry(request)
        }
        Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()), Arrangement.spacedBy(10.dp)) {
            if (body == null) Text(request.preview ?: "Reading the request", color = palette.muted)
            body?.exceptionOrNull()?.let { Text(it.message.orEmpty(), color = palette.danger) }
            body?.getOrNull()?.blocks?.forEach { Block(it, headed = !plan && request.kind != "reply") }
            if (request.kind == "question") Questions(request, chosen, typed)
            else if (request.kind != "reply") request.always?.let {
                Heading("Always allow covers")
                Text(it, style = Type.small)
                if (read) HoldButton("Hold to always allow", Modifier.fillMaxWidth()) { answer("always") {} }
            }
        }
        when (request.kind) {
            "reply" -> {
                Composer("What should it do next") { text -> decide("answer") { put("message", text) } }
                TextButton("Let it finish", Modifier.fillMaxWidth(), "check") { answer("deny") {} }
            }
            "question" -> {
                val answers = request.questions.associate { question ->
                    question.text to (chosen[question.text].orEmpty() + listOfNotNull(typed[question.text]?.trim()?.takeIf { it.isNotEmpty() })).joinToString(", ")
                }
                if (!request.own || request.provider == "codex" || request.tool == "AskUserQuestion") TextBox(message, "Or say what to do instead", lines = 3) { message = it }
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                    TextButton(if (message.isBlank()) "Dismiss the question" else "Dismiss with this message", Modifier.weight(1f)) { answer("deny", words) }
                    TextButton("Send the answer", Modifier.weight(1f), "send", strong = true, enabled = answers.values.all { it.isNotEmpty() }) {
                        answer("answer") { putJsonObject("answers") { answers.forEach { (question, picked) -> put(question, picked) } } }
                    }
                }
            }
            else -> {
                TextBox(message, if (plan) "What should change in the plan" else "Message for the agent if you deny, if any", lines = 4) { message = it }
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                    TextButton(if (message.isBlank()) "Deny" else "Deny with this message", Modifier.weight(1f)) { answer("deny", words) }
                    if (request.stop) HoldButton("Hold to deny and stop", Modifier.weight(1f)) { answer("stop", words) }
                    if (read) HoldButton(if (plan) "Hold to approve" else "Hold to allow", Modifier.weight(1f), "check") { answer("allow") {} }
                }
            }
        }
    }
}

@Composable
private fun Block(block: RequestBlock, headed: Boolean) {
    val palette = LocalPalette.current
    if (headed) Heading(block.title)
    if (block.title == "Plan" || block.title == "Why") return Markdown(block.text)
    Text(
        buildAnnotatedString {
            if (!block.diff) append(block.text)
            else block.text.lines().forEachIndexed { at, line ->
                if (at > 0) append("\n")
                withStyle(SpanStyle(color = if (line.startsWith("+")) palette.ink else if (line.startsWith("-")) palette.danger else palette.muted)) { append(line) }
            }
        },
        Modifier.fillMaxWidth().clip(ControlShape).background(palette.raised).padding(12.dp),
        style = Type.small.copy(fontFamily = FontFamily.Monospace),
    )
}

@Composable
private fun Questions(request: AgentRequest, chosen: MutableMap<String, List<String>>, typed: MutableMap<String, String>) {
    val palette = LocalPalette.current
    request.questions.forEachIndexed { at, question ->
        if (at > 0) Formatted(Piece.Divide)
        Markdown(question.text, Type.headline)
        if (question.multi) Line("Choose any that apply", style = Type.small, color = palette.muted)
        question.options.forEachIndexed { index, option ->
            val picked = chosen[question.text].orEmpty()
            Answer(option, question.hints.getOrNull(index).orEmpty(), option in picked, question.multi) {
                chosen[question.text] = if (!question.multi) listOf(option) else if (option in picked) picked - option else picked + option
                if (!question.multi) typed.remove(question.text)
            }
        }
        if (request.provider != "vibe") TextBox(typed[question.text].orEmpty(), "Or type your own answer", lines = 3) {
            typed[question.text] = it
            if (!question.multi && it.isNotBlank()) chosen.remove(question.text)
        }
    }
}

@Composable
private fun Answer(text: String, hint: String, picked: Boolean, multi: Boolean, onPick: () -> Unit) {
    val palette = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().defaultMinSize(minHeight = 52.dp).clip(ControlShape).background(if (picked) palette.accent else palette.raised)
            .selectable(picked, role = if (multi) Role.Checkbox else Role.RadioButton, onClick = rememberPress(onPick))
            .padding(horizontal = 14.dp, vertical = 10.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(AnnotatedString(text), color = if (picked) palette.onInk else palette.ink, style = Type.strong)
            if (hint.isNotEmpty()) Text(AnnotatedString(hint), color = if (picked) palette.onInk else palette.muted, style = Type.small)
        }
        if (picked) Glyph("check", tint = palette.onInk)
    }
}

@Composable
private fun Composer(hint: String, onSend: suspend (String) -> Boolean) {
    val slate = LocalSlate.current
    var text by remember { mutableStateOf("") }
    var sending by remember { mutableStateOf(false) }
    val ready = text.isNotBlank() && !sending
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.Bottom) {
        TextBox(text, hint, Modifier.weight(1f), lines = 6) { text = it }
        GlyphButton("send", "Send", enabled = ready, active = ready) {
            sending = true
            slate.scope.launch {
                if (onSend(text.trim())) text = ""
                sending = false
            }
        }
    }
}

private class Found(val session: AgentSession?, val hidden: Boolean, val stored: LatticeSession?, val direct: OwnSession?) {
    val row = session?.row() ?: direct?.row() ?: stored?.row()
}

@Composable
private fun found(id: String): Found {
    val topics = LocalSlate.current.link.topics
    val agents by topics.agents.value.collectAsStateWithLifecycle()
    val lattice by topics.lattice.value.collectAsStateWithLifecycle()
    val own by topics.assistants.sessions.value.collectAsStateWithLifecycle()
    val live = agents?.sessions?.firstOrNull { it.id == id }
    val session = live ?: agents?.hidden?.firstOrNull { it.id == id }
    val stored = lattice?.sessions?.firstOrNull { it.id.substringAfterLast(':') == id.substringAfterLast(':') }
    return Found(session, live == null, stored, own?.sessions?.firstOrNull { it.id == id }?.takeIf { session == null && stored?.state == null })
}

class SessionSheet(private val id: String, name: String) : Sheet(name, wide = true, scrolls = false) {
    @Composable
    override fun RowScope.Actions() {
        val sheets = LocalSheets.current
        GlyphButton("info", "About this session") { sheets.open(AboutSessionSheet(id)) }
    }

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val now = rememberTick(30_000)
        val found = found(id)
        val row = found.row ?: return Text("This session is no longer listed.", color = palette.muted)
        val session = found.session
        var asked by remember { mutableIntStateOf(0) }
        val detail = if (session != null) fetched("agents.detail", id, session.at, session.queued, asked, build = { put("session", id) }) { it.read<SessionDetail>() }
        else found.direct?.let { direct -> fetched("sessions.messages", id, direct.at, build = { put("session", id) }) { it.read<SessionDetail>() } }
        val known = detail?.getOrNull()
        Line(
            listOfNotNull(
                row.state,
                row.agent?.let(::agentName),
                row.project,
                if (row.tasks > 0) "${row.done} of ${row.tasks} tasks done" else null,
                ago(now - row.at),
                session?.snoozedUntil?.let { "snoozed ${until(it, slate.link.pcNow())}" },
            ).joinToString(", "),
            style = Type.small,
            color = palette.muted,
        )
        if (session == null && found.direct == null) return Column(Modifier.weight(1f).verticalScroll(rememberScrollState()), Arrangement.spacedBy(10.dp)) {
            row.detail?.let { Markdown(it) }
            AboutSession(id)
        }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            if (known != null) Talk(known.messages, agentName(row.agent.orEmpty()), session?.doing?.takeIf { row.standing == Standing.WORKING })
            else Text(if (detail == null) "Reading the session" else detail.exceptionOrNull()?.message.orEmpty(), color = palette.muted)
        }
        rememberRequests().filter { it.session == id }.forEach { request ->
            TextButton(wants(request), Modifier.fillMaxWidth(), "bell", strong = true) { sheets.open(RequestSheet(request)) }
        }
        known?.prompts?.filter { it.status != "delivered" }?.forEach { prompt ->
            Row(Modifier.fillMaxWidth().clip(ControlShape).background(palette.raised).padding(start = 14.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
                    Text(AnnotatedString(prompt.text), style = Type.small, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    Text(prompt.reason ?: "Goes in when this turn ends", style = Type.small, color = palette.muted)
                }
                if (prompt.status == "queued") GlyphButton("close", "Cancel this prompt") {
                    slate.act("agents.cancel") { put("id", prompt.id) }
                    asked++
                }
            }
        }
        if (session == null || known == null) return
        if (known.cannot != null) Text(known.cannot, color = palette.muted, style = Type.small)
        else Composer(if (row.standing == Standing.WORKING) "Goes in when this turn ends" else "What should it do next") { text ->
            slate.perform("agents.prompt") {
                put("session", id)
                put("text", text)
            }.also { asked++ }
        }
    }
}

private class Turn(val key: String, val mine: Boolean, val text: String, val at: Long?, val first: Boolean) {
    val pieces = if (mine) emptyList() else pieces(text)
}

private fun turns(messages: List<SaidMessage>): List<Turn> {
    val seen = mutableMapOf<Long?, Int>()
    return messages.mapIndexed { index, message ->
        Turn("${message.at}-${seen.merge(message.at, 1, Int::plus)}", message.mine, message.text, message.at, messages.getOrNull(index - 1)?.mine != message.mine)
    }
}

@Composable
private fun Talk(messages: List<SaidMessage>, agent: String, doing: String?) {
    val palette = LocalPalette.current
    val turns = remember(messages) { turns(messages) }
    val list = rememberLazyListState()
    SideEffect { if (!list.canScrollBackward) list.requestScrollToItem(0) }
    LazyColumn(Modifier.fillMaxSize(), list, reverseLayout = true, verticalArrangement = Arrangement.spacedBy(10.dp, Alignment.Bottom)) {
        if (doing != null) item("doing") {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Glyph("sparkle", tint = palette.muted, size = 18.dp)
                Line(plain(doing).replace('\n', ' '), style = Type.small, color = palette.muted)
            }
        }
        turns.asReversed().forEach { turn ->
            if (turn.mine) item(turn.key) { Asked(turn.text) }
            else items(turn.pieces.size, { "${turn.key}-$it" }) { Formatted(turn.pieces[turn.pieces.lastIndex - it]) }
            item("${turn.key}-head") {
                Row(Modifier.fillMaxWidth().padding(top = 10.dp), if (turn.mine) Arrangement.End else Arrangement.Start) {
                    Line(listOfNotNull(if (!turn.first) null else if (turn.mine) tr("You") else agent, turn.at?.let { clockTime(it) }).joinToString(", "), style = Type.label, color = palette.muted)
                }
            }
        }
    }
}

@Composable
private fun Asked(text: String) = Row(Modifier.fillMaxWidth().padding(start = 64.dp), Arrangement.End) {
    var whole by remember { mutableStateOf(false) }
    Text(
        AnnotatedString(text),
        Modifier.clip(ControlShape).background(LocalPalette.current.raised).clickable { whole = !whole }.padding(horizontal = 14.dp, vertical = 10.dp),
        style = Type.body,
        maxLines = if (whole) Int.MAX_VALUE else 8,
        overflow = TextOverflow.Ellipsis,
    )
}

private class AboutSessionSheet(private val id: String) : Sheet("About this session", wide = true) {
    @Composable
    override fun ColumnScope.Content() = AboutSession(id)
}

@Composable
private fun AboutSession(id: String) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val now = rememberTick(30_000)
    val found = found(id)
    val session = found.session
    val stored = found.stored
    val direct = found.direct
    val known = session?.let { fetched("agents.detail", id, it.at, build = { put("session", id) }) { detail -> detail.read<SessionDetail>() } }?.getOrNull()
    if (session != null) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        if (session.state == "done") TextButton("Mark as seen", Modifier.weight(1f), "check") { slate.onSession("agents.seen", id) }
        if (session.snoozedUntil == null) TextButton("Snooze 30 min", Modifier.weight(1f), "moon") { slate.snooze(30, id) }
        else TextButton("End snooze", Modifier.weight(1f), "bell") { slate.snooze(0, id) }
        if (found.hidden) TextButton("Bring back", Modifier.weight(1f), "refresh") { slate.onSession("agents.undismiss", id) }
        else TextButton("Dismiss", Modifier.weight(1f), "close") {
            slate.onSession("agents.dismiss", id)
            sheets.back()
        }
    }
    if (stored != null) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        TextButton("Open in Lattice", Modifier.weight(1f), "monitor") { slate.act("lattice.open") { put("id", stored.id); put("resume", false) } }
        if (stored.resumable || stored.state != null) TextButton("Continue in Lattice", Modifier.weight(1f), "play", strong = true) { slate.act("lattice.open") { put("id", stored.id); put("resume", true) } }
    }
    Facts(
        "Agent" to (session?.provider ?: direct?.provider ?: stored?.agent)?.let(::agentName),
        "Account" to session?.account,
        "Folder" to (session?.folder ?: direct?.folder ?: stored?.folder),
        "Branch" to (session?.branch ?: direct?.branch ?: stored?.branch),
        "Model" to (session?.model ?: direct?.model ?: stored?.model),
        "Inside WSL" to direct?.where,
        "Turn running for" to direct?.since?.let { span(now - it) },
        "Permission mode" to known?.mode,
        "Context used" to known?.usage?.context_tokens?.takeIf { it > 0 }?.let { "${tokens(it)} tokens" },
        "Tokens" to (known?.usage?.let { "${tokens(it.input_tokens)} in, ${tokens(it.output_tokens)} out, ${tokens(it.cache_read_tokens + it.cache_creation_tokens)} cache" } ?: direct?.tokens?.let(::tokens)),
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

@Composable
private fun Facts(vararg facts: Pair<String, String?>) = facts.forEach { (name, value) ->
    if (value != null) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
        Text(name, Modifier.width(132.dp), LocalPalette.current.muted, Type.body)
        Text(value, Modifier.weight(1f), style = Type.body)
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
            TextButton("${sessionName(request) ?: "Session"}: ${wants(request)}", Modifier.fillMaxWidth(), "bell", strong = true) { sheets.open(RequestSheet(request)) }
        }
        val groups = agentRows(known, lattice, filter, 87_600, now, own)
        if (groups.isEmpty()) Text("No session to show.", color = palette.muted)
        groups.forEach { (standing, rows) ->
            Heading("${standing.title} (${rows.size})")
            if (standing == Standing.FINISHED && known.sessions.any { it.state == "done" }) TextButton("Clear finished", Modifier.fillMaxWidth(), "check") { slate.act("agents.clear") }
            rows.forEach { row -> SessionRow(row, false, now) { sheets.open(SessionSheet(row.id, row.title)) } }
        }
        val hidden = known.hidden.filter { filter == "all" || it.provider == filter }
        if (hidden.isNotEmpty()) {
            Heading("Dismissed (${hidden.size})")
            hidden.map { it.row() }.forEach { row -> SessionRow(row, true, now) { sheets.open(SessionSheet(row.id, row.title)) } }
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
