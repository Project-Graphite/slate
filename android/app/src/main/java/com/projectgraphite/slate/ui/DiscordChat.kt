package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.link.DiscordChat
import com.projectgraphite.slate.link.DiscordMessage
import com.projectgraphite.slate.link.DiscordPerson
import com.projectgraphite.slate.link.Fix
import com.projectgraphite.slate.widgets.clockFormat
import java.time.Duration
import java.time.LocalDate
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter

private val TOGETHER = Duration.ofMinutes(7)
const val CHAT_BARRED = "Slate can’t read messages yet"
val chatAccess = Fix("Ask for permission", "discord.permit")

private val DiscordMessage.time: ZonedDateTime? get() = at?.let { OffsetDateTime.parse(it).atZoneSameInstant(ZoneId.systemDefault()) }

private fun DiscordMessage.follows(before: DiscordMessage): Boolean {
    val (now, then) = (time ?: return false) to (before.time ?: return false)
    return user == before.user && author == before.author && Duration.between(then, now) < TOGETHER
}

fun List<DiscordMessage>.byAuthor(): List<List<DiscordMessage>> = fold(emptyList()) { groups, message ->
    val last = groups.lastOrNull()
    if (last != null && message.follows(last.last())) groups.dropLast(1).plusElement(last + message) else groups.plusElement(listOf(message))
}

@Composable
private fun Said(messages: List<DiscordMessage>, pictured: Boolean, colour: Boolean) {
    val palette = LocalPalette.current
    val first = messages.first()
    val clock = clockFormat()
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
        DiscordFace(DiscordPerson(first.user, first.author ?: "Someone", first.avatar), 36.dp, pictured, colour)
        Column(Modifier.weight(1f), Arrangement.spacedBy(6.dp)) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Line(if (first.mine) "You" else first.author ?: "Someone", Modifier.weight(1f, false), Type.label)
                first.time?.let { Line((if (it.toLocalDate() == LocalDate.now()) "" else DateTimeFormatter.ofPattern("d MMM ").format(it)) + clock.format(it), style = Type.small, color = palette.muted) }
            }
            messages.forEach { message ->
                if (message.text.isNotEmpty()) Text(message.text, style = Type.body)
                if (message.files > 0) Text(if (message.files == 1) "One file" else "${message.files} files", color = palette.muted, style = Type.small)
                else if (message.text.isEmpty()) Text("Message without text", color = palette.muted, style = Type.small)
            }
        }
    }
}

@Composable
fun ChatMessages(chat: DiscordChat?, pictured: Boolean, colour: Boolean, modifier: Modifier = Modifier) {
    val messages = chat?.messages.orEmpty()
    val groups = remember(messages) { messages.byAuthor().asReversed() }
    val list = rememberLazyListState()
    LaunchedEffect(messages.lastOrNull()) { if (list.firstVisibleItemIndex <= 1) list.scrollToItem(0) }
    if (messages.isEmpty()) return Hint(if (chat == null) "Loading messages" else chat.problem ?: "No messages yet", modifier)
    Column(modifier, Arrangement.spacedBy(10.dp)) {
        chat?.problem?.let { Text(it, color = LocalPalette.current.danger, style = Type.small) }
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), list, reverseLayout = true, verticalArrangement = Arrangement.spacedBy(12.dp, Alignment.Bottom)) {
            items(groups, { it.first().id }) { Said(it, pictured, colour) }
        }
    }
}
