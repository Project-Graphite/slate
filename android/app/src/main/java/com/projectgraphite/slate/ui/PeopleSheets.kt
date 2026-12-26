package com.projectgraphite.slate.ui

import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.JsonObjectBuilder
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.link.ActionFailed
import androidx.compose.runtime.produceState
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.SteamGame
import com.projectgraphite.slate.widgets.FriendFace
import com.projectgraphite.slate.widgets.FriendRow
import com.projectgraphite.slate.widgets.doing
import com.projectgraphite.slate.widgets.since
import kotlinx.serialization.json.put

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
