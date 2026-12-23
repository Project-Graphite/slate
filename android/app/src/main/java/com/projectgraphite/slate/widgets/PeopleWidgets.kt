package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.ui.expecting
import androidx.compose.runtime.remember
import androidx.compose.foundation.lazy.items
import android.util.Base64
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.FRIENDS_OFFLINE
import com.projectgraphite.slate.board.FRIENDS_PICTURES
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.MAIL_ACCOUNT
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.STAR_LINE
import com.projectgraphite.slate.board.TRELLO_BOARD
import com.projectgraphite.slate.board.TRELLO_SHOWS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.MailAccount
import com.projectgraphite.slate.link.SlackItem
import com.projectgraphite.slate.link.StarRepo
import com.projectgraphite.slate.link.SteamFriend
import com.projectgraphite.slate.link.TrelloCard
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Figure
import com.projectgraphite.slate.ui.FriendSheet
import com.projectgraphite.slate.ui.FriendsSheet
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.MailMessageSheet
import com.projectgraphite.slate.ui.MailSheet
import com.projectgraphite.slate.ui.Sheet
import com.projectgraphite.slate.ui.SlackItemSheet
import com.projectgraphite.slate.ui.SlackSheet
import com.projectgraphite.slate.ui.TrelloCardSheet
import com.projectgraphite.slate.ui.TrelloSheet
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.WorkflowsSheet
import com.projectgraphite.slate.ui.decodeImage
import com.projectgraphite.slate.ui.pictureFilter
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.concurrent.ConcurrentHashMap

private fun peopleKey(label: String, icon: String, sheet: Sheet, kind: Kind, face: @Composable Slate.() -> Face?) =
    Ready("People and work", label, icon, does("people.show", "what" to JsonPrimitive(kind.name)), sheet = sheet, topics = { people.shownBy[kind].orEmpty() }, face = face)

val peopleKeys = listOf(
    peopleKey("Unread mail", "message", MailSheet(), Kind.MAIL) {
        val mail by link.topics.people.mail.value.collectAsStateWithLifecycle()
        mail?.takeIf { it.state == "ok" }?.let { known ->
            val unread = known.accounts.sumOf { it.unread }
            Face(on = unread > 0, note = "$unread unread")
        }
    },
    peopleKey("Unread Slack", "message", SlackSheet(), Kind.SLACK) {
        val slack by link.topics.people.slack.value.collectAsStateWithLifecycle()
        slack?.takeIf { it.state == "ok" }?.let { Face(on = it.items.isNotEmpty(), note = "${it.items.size} unread") }
    },
    peopleKey("Cards due", "check", TrelloSheet(), Kind.TRELLO) {
        val trello by link.topics.people.trello.value.collectAsStateWithLifecycle()
        val now = rememberTick(60_000)
        trello?.takeIf { it.state == "ok" }?.let { known ->
            val late = known.cards.count { it.late(now) }
            Face(on = late > 0, note = if (late > 0) "$late overdue" else if (known.cards.size == 1) "1 card" else "${known.cards.size} cards")
        }
    },
    peopleKey("Friends online", "game", FriendsSheet(), Kind.FRIENDS) {
        val steam by link.topics.people.steam.value.collectAsStateWithLifecycle()
        steam?.takeIf { it.state == "ok" }?.let { Face(on = it.online > 0, note = "${it.online} online") }
    },
    Ready("People and work", "Workflows", "play", does("people.show", "what" to JsonPrimitive("workflows")), sheet = WorkflowsSheet()),
)

fun workflowKey(id: String, name: String) = Ready(
    "GitHub workflows", name, "play", does("workflow.run", "id" to JsonPrimitive(id), "name" to JsonPrimitive(name)),
    careful = true, topics = { listOf(people.workflows) },
) {
    val workflows by link.topics.people.workflows.value.collectAsStateWithLifecycle()
    workflows?.list?.firstOrNull { it.id == id }?.run?.let { run ->
        val running = run.status == "running" || run.status == "queued"
        Face(on = running, note = run.status.replaceFirstChar(Char::uppercase), since = if (running) Instant.parse(run.at).toEpochMilli() else null)
    }
}

@Serializable
private data class WorkflowName(val id: String, val name: String = "Workflow")

@Composable
fun workflowKeys(every: Long): List<Ready> = kept("workflows", every) {
    try {
        wire.decodeFromJsonElement<List<WorkflowName>>(link.act("workflow.list")).map { workflowKey(it.id, it.name) }
    } catch (_: ActionFailed) {
        emptyList()
    }
}

fun chosenWorkflowKey(action: KeyAction): Ready? {
    if (action !is KeyAction.Do || action.act != "workflow.run") return null
    val with = { key: String -> (action.with[key] as? JsonPrimitive)?.contentOrNull }
    return with("id")?.let { workflowKey(it, with("name") ?: "Workflow") }
}

fun TrelloCard.late(now: Long) = !done && due != null && Instant.parse(due).toEpochMilli() < now

@Composable
fun dueText(due: String): String = Instant.parse(due).atZone(ZoneId.systemDefault()).let { DateTimeFormatter.ofPattern("EEE d MMM").format(it) + ", " + clockFormat().format(it) }

private val avatars = ConcurrentHashMap<String, ImageBitmap>()

@Composable
fun FriendFace(friend: SteamFriend, size: Dp, pictured: Boolean) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val address = friend.picture.takeIf { pictured }
    val image by produceState(address?.let(avatars::get), address) {
        value = address?.let(avatars::get)
        if (address == null || value != null) return@produceState
        value = try {
            val bytes = Base64.decode(slate.link.act("steammore.picture") { put("id", friend.id) }.jsonPrimitive.content, Base64.DEFAULT)
            decodeImage(bytes)?.also { avatars[address] = it }
        } catch (_: ActionFailed) {
            null
        }
    }
    Box(Modifier.size(size).clip(CircleShape).background(palette.raised), Alignment.Center) {
        image?.let { Image(it, null, Modifier.size(size), contentScale = ContentScale.Crop, colorFilter = pictureFilter(false)) }
            ?: Text(friend.name.take(1).uppercase(), color = palette.ink, style = Type.label)
    }
}

fun SteamFriend.doing(now: Long): String = game ?: when (state) {
    0 -> seen?.let { "Seen ${since(it, now)}" } ?: "Offline"
    2 -> "Busy"
    3, 4 -> "Away"
    5 -> "Looking to trade"
    6 -> "Looking to play"
    else -> "Online"
}

@Composable
fun TapRow(onClick: () -> Unit, modifier: Modifier = Modifier, content: @Composable RowScope.() -> Unit) = Row(
    modifier.fillMaxWidth().heightIn(min = 48.dp).clip(ControlShape).clickable(role = Role.Button, onClick = rememberPress(onClick)),
    Arrangement.spacedBy(10.dp),
    Alignment.CenterVertically,
    content,
)

@Composable
fun SlackRow(item: SlackItem, now: Long) {
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    TapRow({ sheets.open(SlackItemSheet(item.channel, item.ts)) }) {
        Column(Modifier.weight(1f)) {
            Line(listOfNotNull(item.from.ifEmpty { null }, item.where ?: "direct message").joinToString(", "), style = Type.strong)
            item.text?.let { Line(it, style = Type.small, color = palette.muted) }
        }
        item.at?.let { Line(since(it, now), style = Type.small, color = palette.muted) }
    }
}

@Composable
fun TrelloRow(card: TrelloCard, now: Long) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
        val (done, expect) = expecting(card.done)
        GlyphButton("check", if (done) "Mark ${card.name} not done" else "Mark ${card.name} done", active = done) {
            expect(!done) {
                slate.perform("trello.done") {
                    put("card", card.id)
                    put("value", !done)
                }
            }
        }
        TapRow({ sheets.open(TrelloCardSheet(card.id)) }, Modifier.weight(1f)) {
            Column(Modifier.weight(1f)) {
                Line(card.name, style = Type.strong)
                val due = card.due?.let { dueText(it) }
                Line(listOfNotNull(due, card.board, card.list, if (card.items > 0) "${card.ticked}/${card.items}" else null).joinToString(", "), style = Type.small, color = if (card.late(now)) palette.danger else palette.muted)
            }
        }
    }
}

@Composable
private fun MailAccounts(accounts: List<MailAccount>, now: Long) {
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    BoxWithConstraints(Modifier.fillMaxSize()) {
        if (maxHeight < 72.dp) {
            Figure("${accounts.sumOf { it.unread }}", Modifier.fillMaxSize().clickable { sheets.open(MailSheet()) }, "unread")
            return@BoxWithConstraints
        }
        LazyColumn(Modifier.fillMaxSize()) {
            accounts.forEach { account ->
                item(account.id) {
                    TapRow({ sheets.open(MailSheet()) }) {
                        Line(account.name, Modifier.weight(1f), Type.strong)
                        Line("${account.unread}", style = Type.title, color = if (account.unread == 0) palette.muted else palette.ink)
                    }
                    account.error?.let { Text(it, color = palette.danger, style = Type.small) }
                }
                account.newest.forEach { line ->
                    item("${account.id} ${line.folder} ${line.uid}") {
                        TapRow({ sheets.open(MailMessageSheet(account.id, line)) }) {
                            Column(Modifier.weight(1f)) {
                                Line(line.from, style = Type.small)
                                Line(line.subject, style = Type.small, color = palette.muted)
                            }
                            line.at?.let { Line(since(it, now), style = Type.small, color = palette.muted) }
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun StarLine(line: List<Long>, modifier: Modifier = Modifier) {
    val ink = LocalPalette.current.ink
    Canvas(modifier) {
        val low = line.min()
        val spread = (line.max() - low).coerceAtLeast(1)
        val path = Path()
        line.forEachIndexed { index, value ->
            val point = Offset(size.width * index / (line.size - 1), size.height - size.height * (value - low) / spread)
            if (index == 0) path.moveTo(point.x, point.y) else path.lineTo(point.x, point.y)
        }
        drawPath(path, ink, style = Stroke(1.5.dp.toPx()))
    }
}

private fun grown(change: Long, over: String) = "${if (change > 0) "+" else ""}$change $over"

@Composable
private fun StarRow(repo: StarRepo, lines: Boolean) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    TapRow({ slate.act("link") { put("url", "https://github.com/${repo.repo}") } }) {
        Column(Modifier.weight(1f)) {
            Line(repo.repo.substringAfter('/'), style = Type.strong)
            val change = listOfNotNull(repo.day?.let { grown(it, "today") }, repo.week?.let { grown(it, "this week") }).joinToString(", ")
            Line(repo.error ?: change.ifEmpty { repo.repo }, style = Type.small, color = if (repo.error != null) palette.danger else palette.muted)
        }
        if (lines && repo.line.size > 1) StarLine(repo.line, Modifier.width(48.dp).height(24.dp))
        if (repo.error == null) Line("${repo.stars}", style = Type.title)
    }
}

@Composable
fun FriendRow(friend: SteamFriend, pictured: Boolean, now: Long) {
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    TapRow({ sheets.open(FriendSheet(friend.id, friend.name)) }) {
        FriendFace(friend, 32.dp, pictured)
        Column(Modifier.weight(1f)) {
            Line(friend.name, style = Type.strong, color = if (friend.state == 0) palette.muted else palette.ink)
            Line(friend.doing(now), style = Type.small, color = if (friend.game != null) palette.ink else palette.muted)
        }
    }
}

private fun missing(service: String) = "Add $service in Slate on the PC, under Mods"

@Composable
fun PeopleWidgets(tile: Tile, preferences: Preferences) {
    val topics = LocalSlate.current.link.topics
    val now = rememberTick(60_000)
    val palette = LocalPalette.current
    when (tile.kind) {
        Kind.MAIL -> {
            val mail by topics.people.mail.value.collectAsStateWithLifecycle()
            Card(title = "Mail", detail = MailSheet()) {
                val known = mail ?: return@Card Hint("Reading your mail")
                if (known.state == "off") return@Card Hint(missing("a mail account"))
                val wanted = tile[MAIL_ACCOUNT].trim()
                val accounts = remember(known.accounts, wanted) { known.accounts.filter { wanted.isEmpty() || it.name.equals(wanted, true) } }
                if (accounts.isEmpty()) return@Card Hint("No account has that name")
                MailAccounts(accounts, now)
            }
        }
        Kind.SLACK -> {
            val slack by topics.people.slack.value.collectAsStateWithLifecycle()
            Card(title = "Slack", detail = SlackSheet()) {
                val known = slack ?: return@Card Hint("Reading Slack")
                if (known.state == "off") return@Card Hint(missing("your Slack token"))
                Column(Modifier.fillMaxSize()) {
                    known.error?.let { Line(it, style = Type.small, color = palette.danger) }
                    if (known.items.isEmpty()) {
                        if (known.error == null) Hint("Nothing unread")
                    } else LazyColumn { items(known.items, { "${it.channel} ${it.ts}" }) { SlackRow(it, now) } }
                }
            }
        }
        Kind.TRELLO -> {
            val trello by topics.people.trello.value.collectAsStateWithLifecycle()
            Card(title = "Trello", detail = TrelloSheet()) {
                val known = trello ?: return@Card Hint("Reading Trello")
                if (known.state == "off") return@Card Hint(missing("your Trello key"))
                val cards = remember(known.cards, tile.options) {
                    known.cards.filter {
                        (tile[TRELLO_BOARD].isBlank() || it.board.equals(tile[TRELLO_BOARD].trim(), true)) && (tile[TRELLO_SHOWS] == "all" || it.due != null)
                    }
                }
                Column(Modifier.fillMaxSize()) {
                    known.error?.let { Line(it, style = Type.small, color = palette.danger) }
                    if (cards.isEmpty()) {
                        if (known.error == null) Hint("No cards")
                    } else LazyColumn { items(cards, { it.id }) { TrelloRow(it, now) } }
                }
            }
        }
        Kind.GITEA -> GitHubWidget(tile, giteaForge)
        Kind.STARS -> {
            val stars by topics.people.stars.value.collectAsStateWithLifecycle()
            Card(title = "GitHub stars") {
                val known = stars ?: return@Card Hint("Counting stars")
                if (known.state == "off") return@Card Hint(missing("your repositories"))
                LazyColumn(Modifier.fillMaxSize()) { items(known.repos.distinctBy { it.repo }, { it.repo }) { StarRow(it, tile.shows(STAR_LINE)) } }
            }
        }
        else -> {
            val steam by topics.people.steam.value.collectAsStateWithLifecycle()
            Card(title = "Steam friends", detail = FriendsSheet()) {
                val known = steam ?: return@Card Hint("Asking Steam")
                if (known.state == "off") return@Card Hint(missing("your Steam Web API key"))
                val offline = tile.shows(FRIENDS_OFFLINE)
                val friends = remember(known.friends, offline) { known.friends.filter { it.state != 0 || offline } }
                Column(Modifier.fillMaxSize()) {
                    known.error?.let { Line(it, style = Type.small, color = palette.danger) }
                    if (friends.isEmpty()) {
                        if (known.error == null) Hint("No friend is online")
                    } else LazyColumn { items(friends, { it.id }) { FriendRow(it, tile.shows(FRIENDS_PICTURES), now) } }
                }
            }
        }
    }
}
