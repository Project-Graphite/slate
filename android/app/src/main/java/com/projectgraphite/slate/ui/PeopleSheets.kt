package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.MailLine
import com.projectgraphite.slate.link.MailText
import com.projectgraphite.slate.link.SteamGame
import com.projectgraphite.slate.link.TrelloDetail
import com.projectgraphite.slate.link.Workflow
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.FriendFace
import com.projectgraphite.slate.widgets.FriendRow
import com.projectgraphite.slate.widgets.SlackRow
import com.projectgraphite.slate.widgets.TrelloRow
import com.projectgraphite.slate.widgets.doing
import com.projectgraphite.slate.widgets.dueText
import com.projectgraphite.slate.widgets.since
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject
import java.time.LocalDate
import java.time.ZoneId

private class Read<T>(val value: T? = null, val error: String? = null)

@Composable
private inline fun <reified T> read(action: String, key: Any?, noinline build: JsonObjectBuilder.() -> Unit): Read<T> {
    val slate = LocalSlate.current
    val read by produceState(Read<T>(), action, key) {
        value = try {
            Read(wire.decodeFromJsonElement<T>(slate.link.act(action, build)))
        } catch (error: ActionFailed) {
            Read(error = error.message.orEmpty())
        }
    }
    return read
}

@Composable
private fun Quiet(text: String) = Text(text, color = LocalPalette.current.muted, style = Type.body)

@Composable
private fun Problem(text: String) = Text(text, color = LocalPalette.current.danger, style = Type.body)

class MailSheet : Sheet("Mail", wide = true) {
    override val topics = listOf("mail")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val now = rememberTick(60_000)
        val mail by slate.link.topics.people.mail.value.collectAsStateWithLifecycle()
        val known = mail ?: return Quiet("Reading your mail.")
        if (known.state == "off") return Quiet("Add a mail account in Slate on the PC, under Mods.")
        known.accounts.forEach { account ->
            Heading("${account.name}: ${account.unread} unread")
            account.error?.let { Problem(it) }
            if (account.folders.size > 1) Quiet(account.folders.joinToString { "${it.name} ${it.unread}" })
            if (!account.previews && account.error == null) Quiet("Only counts are read. Switch previews on in Slate on the PC to see messages here.")
            account.newest.forEach { line ->
                val detail = listOfNotNull(line.from, line.at?.let { since(it, now) }).joinToString(", ")
                Choice(line.subject.ifEmpty { "No subject" }, null, Modifier.fillMaxWidth(), detail) { sheets.open(MailMessageSheet(account.id, line)) }
            }
        }
    }
}

class MailMessageSheet(private val account: String, private val line: MailLine) : Sheet("Message", wide = true) {
    override val topics = listOf("mail")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val scope = rememberCoroutineScope()
        val message: JsonObjectBuilder.() -> Unit = {
            put("id", account)
            put("folder", line.folder)
            put("uid", line.uid)
        }
        val found = read<MailText>("mailtext.get", "$account ${line.folder} ${line.uid}", message)
        Text(line.subject.ifEmpty { "No subject" }, style = Type.headline)
        Quiet(listOfNotNull(line.from, found.value?.to?.ifEmpty { null }?.let { "to $it" }).joinToString(" "))
        found.error?.let { Problem(it) }
        found.value?.let { body ->
            Text(body.text.ifEmpty { "No text." }, style = Type.body)
            if (body.files.isNotEmpty()) Quiet("Files: ${body.files.joinToString()}")
        } ?: if (found.error == null) Quiet("Reading the message.") else Unit
        val then = { act: String -> scope.launch { if (slate.perform(act, message)) sheets.back() }; Unit }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton("Mark read", Modifier.weight(1f), "check") { then("mail.read") }
            TextButton("Archive", Modifier.weight(1f), "folder") { then("mail.archive") }
        }
        HoldButton("Hold to delete", Modifier.fillMaxWidth(), "trash") { then("mail.delete") }
    }
}

private val quietChoices = listOf(30, 60, 120, 480, 0)

private fun span(minutes: Int) = when {
    minutes == 0 -> "Off"
    minutes < 60 -> "$minutes min"
    else -> "${minutes / 60} h"
}

class SlackSheet : Sheet("Slack", wide = true) {
    override val topics = listOf("slack")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val now = rememberTick(60_000)
        val slack by slate.link.topics.people.slack.value.collectAsStateWithLifecycle()
        val known = slack ?: return Quiet("Reading Slack.")
        if (known.state == "off") return Quiet("Add your Slack token in Slate on the PC, under Mods.")
        known.error?.let { Problem(it) }
        if (known.team.isNotEmpty()) Quiet(known.team)
        if (known.items.isEmpty() && known.error == null) Quiet("Nothing unread.")
        known.items.forEach { SlackRow(it, now) }
        if (known.can.status) {
            var text by remember { mutableStateOf("") }
            Heading("Status")
            known.status?.ifEmpty { null }?.let { Quiet(it) }
            TextBox(text, "What you are doing") { text = it }
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                TextButton("Set for 1 hour", Modifier.weight(1f), enabled = text.isNotBlank()) {
                    slate.act("slack.status") {
                        put("text", text.trim())
                        put("minutes", 60)
                    }
                }
                TextButton("Set", Modifier.weight(1f), enabled = text.isNotBlank()) { slate.act("slack.status") { put("text", text.trim()) } }
                TextButton("Clear", Modifier.weight(1f)) { slate.act("slack.status") { put("text", "") } }
            }
        }
        if (known.can.dnd) {
            Heading("Do not disturb")
            known.quietUntil?.let { Quiet("On for ${((java.time.Instant.parse(it).toEpochMilli() - now) / 60_000).coerceAtLeast(0)} more minutes") }
            Options(quietChoices, null, { span(it ?: 0) }) { minutes -> slate.act("slack.dnd") { put("minutes", minutes) } }
        }
    }
}

class SlackItemSheet(private val channel: String, private val ts: String) : Sheet("Slack message", wide = true) {
    override val topics = listOf("slack")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val scope = rememberCoroutineScope()
        val now = rememberTick(60_000)
        val slack by slate.link.topics.people.slack.value.collectAsStateWithLifecycle()
        val item = slack?.items?.firstOrNull { it.channel == channel && it.ts == ts } ?: return Quiet("This message is not unread anymore.")
        Text(item.from, style = Type.headline)
        Quiet(listOfNotNull(item.where ?: "Direct message", item.at?.let { since(it, now) }).joinToString(", "))
        Text(item.text ?: "Switch previews on in Slate on the PC to read it here.", style = Type.body)
        val can = slack?.can ?: return
        if (can.reply) {
            var reply by remember { mutableStateOf("") }
            TextBox(reply, "Reply", lines = 4) { reply = it }
            TextButton("Send", Modifier.fillMaxWidth(), "send", enabled = reply.isNotBlank()) {
                scope.launch {
                    val sent = slate.perform("slack.reply") {
                        put("channel", channel)
                        put("text", reply.trim())
                        item.thread?.let { put("thread", it) }
                    }
                    if (sent) reply = ""
                }
            }
        }
        if (can.mark && item.thread == null) TextButton("Mark read", Modifier.fillMaxWidth(), "check") {
            slate.act("slack.read") {
                put("channel", channel)
                put("ts", ts)
            }
        }
        TextButton("Open on the PC", Modifier.fillMaxWidth(), "monitor") { slate.act("slack.open") { put("channel", channel) } }
    }
}

private val dueChoices = listOf(null to "No date", 0L to "Today", 1L to "Tomorrow", 7L to "In a week")

class TrelloSheet : Sheet("Trello", wide = true) {
    override val topics = listOf("trello")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val scope = rememberCoroutineScope()
        val now = rememberTick(60_000)
        val trello by slate.link.topics.people.trello.value.collectAsStateWithLifecycle()
        val known = trello ?: return Quiet("Reading Trello.")
        if (known.state == "off") return Quiet("Add your Trello key and token in Slate on the PC, under Mods.")
        known.error?.let { Problem(it) }
        var boardId by remember { mutableStateOf<String?>(null) }
        var listId by remember { mutableStateOf<String?>(null) }
        var name by remember { mutableStateOf("") }
        var days by remember { mutableStateOf<Long?>(null) }
        val board = known.boards.firstOrNull { it.id == boardId } ?: known.boards.firstOrNull()
        val list = board?.lists?.firstOrNull { it.id == listId } ?: board?.lists?.firstOrNull()
        if (board != null) {
            Heading("Add a card")
            TextBox(name, "Card name") { name = it }
            if (known.boards.size > 1) Options(known.boards, board, { it.name }) { boardId = it.id }
            if (list != null) Options(board.lists, list, { it.name }) { listId = it.id }
            Options(dueChoices.map { it.first }, days, { chosen -> dueChoices.first { it.first == chosen }.second }) { days = it }
            TextButton("Add the card", Modifier.fillMaxWidth(), "plus", enabled = name.isNotBlank() && list != null) {
                scope.launch {
                    val added = slate.perform("trello.add") {
                        put("list", list?.id)
                        put("name", name.trim())
                        days?.let { put("due", LocalDate.now().plusDays(it).atTime(23, 59).atZone(ZoneId.systemDefault()).toInstant().toString()) }
                    }
                    if (added) name = ""
                }
            }
        }
        Heading("Cards")
        if (known.cards.isEmpty()) Quiet("No cards.")
        known.cards.forEach { TrelloRow(it, now) }
    }
}

class TrelloCardSheet(private val id: String) : Sheet("Card", wide = true) {
    override val topics = listOf("trello")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val scope = rememberCoroutineScope()
        val trello by slate.link.topics.people.trello.value.collectAsStateWithLifecycle()
        val card = trello?.cards?.firstOrNull { it.id == id } ?: return Quiet("This card is no longer in the list.")
        var changed by remember { mutableStateOf(0) }
        val found = read<TrelloDetail>("trellocard.get", "$id $changed") { put("card", id) }
        Text(card.name, style = Type.headline)
        Quiet(listOfNotNull(card.board, card.list, card.due?.let { "due ${dueText(it)}" }).plus(card.labels).joinToString(", "))
        TextButton(if (card.done) "Mark not done" else "Mark done", Modifier.fillMaxWidth(), "check", strong = card.done) {
            slate.act("trello.done") {
                put("card", id)
                put("value", !card.done)
            }
        }
        found.error?.let { Problem(it) }
        found.value?.let { detail ->
            if (detail.text.isNotEmpty()) Text(detail.text, style = Type.body)
            detail.checklists.forEach { list ->
                Heading(list.name)
                list.items.forEach { item ->
                    Choice(item.name, item.done, Modifier.fillMaxWidth(), if (item.done) "Ticked" else null) {
                        scope.launch {
                            val ticked = slate.perform("trello.check") {
                                put("card", id)
                                put("item", item.id)
                                put("value", !item.done)
                            }
                            if (ticked) changed++
                        }
                    }
                }
            }
        }
        val lists = trello?.boards?.firstOrNull { it.id == card.boardId }?.lists.orEmpty()
        if (lists.size > 1) {
            Heading("Move to")
            Options(lists, lists.firstOrNull { it.name == card.list }, { it?.name.orEmpty() }) { list ->
                slate.act("trello.move") {
                    put("card", id)
                    put("list", list?.id)
                }
            }
        }
        TextButton("Open on the PC", Modifier.fillMaxWidth(), "monitor") { slate.act("link") { put("url", card.url) } }
    }
}

class FriendsSheet : Sheet("Steam friends", wide = true) {
    override val topics = listOf("steam")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val now = rememberTick(60_000)
        val steam by slate.link.topics.people.steam.value.collectAsStateWithLifecycle()
        val known = steam ?: return Quiet("Asking Steam.")
        if (known.state == "off") return Quiet("Add your Steam Web API key in Slate on the PC, under Mods.")
        known.error?.let { Problem(it) }
        if (known.activity.isNotEmpty()) {
            Heading("Lately")
            known.activity.forEach { event ->
                val what = when (event.kind) {
                    "online" -> "came online"
                    "offline" -> "went offline"
                    else -> "started ${event.game}"
                }
                Quiet("${event.name} $what, ${since(event.at, now)}")
            }
        }
        Heading("${known.online} of ${known.total} online")
        known.friends.forEach { FriendRow(it, true, now) }
    }
}

class FriendSheet(private val id: String, name: String) : Sheet(name) {
    override val topics = listOf("steam")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val now = rememberTick(60_000)
        val steam by slate.link.topics.people.steam.value.collectAsStateWithLifecycle()
        val friend = steam?.friends?.firstOrNull { it.id == id } ?: return Quiet("This friend is no longer in the list.")
        val games = read<List<SteamGame>>("steammore.games", id) { put("id", id) }
        FriendFace(friend, 72.dp, true)
        Text(friend.doing(now), style = Type.body, modifier = Modifier.align(Alignment.CenterHorizontally))
        val send = { act: String -> slate.act(act) { put("id", id) } }
        TextButton("Open the chat on the PC", Modifier.fillMaxWidth(), "message") { send("steam.chat") }
        if (friend.join) TextButton("Join on the PC", Modifier.fillMaxWidth(), "game", strong = true) { send("steam.join") }
        Choice("Tell me when they come online", friend.tell, Modifier.fillMaxWidth(), if (friend.tell) "On" else "Off") {
            slate.act("steam.tell") {
                put("id", id)
                put("value", !friend.tell)
            }
        }
        games.error?.let { Quiet(it) }
        games.value?.takeIf { it.isNotEmpty() }?.let { played ->
            Heading("Played in the last two weeks")
            played.forEach { Quiet("${it.name}, ${if (it.minutes < 60) "${it.minutes} min" else "${it.minutes / 60} h"}") }
        }
    }
}

class WorkflowsSheet : Sheet("Workflows", wide = true) {
    override val topics = listOf("workflows")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val now = rememberTick(10_000)
        val workflows by slate.link.topics.people.workflows.value.collectAsStateWithLifecycle()
        val known = workflows ?: return Quiet("Reading your workflows.")
        if (known.list.isEmpty()) return Quiet("Add a workflow in Slate on the PC, under Mods.")
        known.list.forEach { workflow ->
            val state = workflow.error ?: workflow.run?.let { "${it.status.replaceFirstChar(Char::uppercase)}, started ${since(it.at, now)}" } ?: "Not run yet"
            Choice(workflow.name, null, Modifier.fillMaxWidth(), "${workflow.repo}, $state") { sheets.open(WorkflowSheet(workflow)) }
        }
    }
}

class WorkflowSheet(private val chosen: Workflow) : Sheet(chosen.name) {
    override val topics = listOf("workflows")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val now = rememberTick(10_000)
        val workflows by slate.link.topics.people.workflows.value.collectAsStateWithLifecycle()
        val workflow = workflows?.list?.firstOrNull { it.id == chosen.id } ?: chosen
        var given by remember { mutableStateOf(workflow.inputs.associate { it.key to it.value }) }
        Quiet(workflow.repo)
        workflow.error?.let { Problem(it) }
        val run = workflow.run
        if (run != null) {
            Text(run.status.replaceFirstChar(Char::uppercase), style = Type.headline, color = if (run.status == "failing") palette.danger else palette.ink)
            Quiet("${run.title} on ${run.branch}, started ${since(run.at, now)}")
            TextButton("Open the run on the PC", Modifier.fillMaxWidth(), "monitor") { slate.act("link") { put("url", run.url) } }
        }
        workflow.inputs.forEach { input ->
            Heading(input.key)
            TextBox(given[input.key].orEmpty(), input.value) { given = given + (input.key to it) }
        }
        HoldButton("Hold to start", Modifier.fillMaxWidth(), "play") {
            slate.act("workflow.run") {
                put("id", workflow.id)
                putJsonObject("inputs") { given.forEach { (key, value) -> put(key, value) } }
            }
        }
        if (run != null && (run.status == "running" || run.status == "queued")) HoldButton("Hold to cancel the run", Modifier.fillMaxWidth(), "close") {
            slate.act("workflow.cancel") { put("id", workflow.id) }
        }
    }
}
