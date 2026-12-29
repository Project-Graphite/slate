package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.ui.Mend
import com.projectgraphite.slate.ui.ownsHold
import kotlinx.serialization.json.put
import com.projectgraphite.slate.ui.expecting
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableIntStateOf
import android.view.HapticFeedbackConstants
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.DISCORD_FACES
import com.projectgraphite.slate.board.DISCORD_IDLE
import com.projectgraphite.slate.board.DISCORD_TALK
import com.projectgraphite.slate.board.DISCORD_WORDS
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.Discord
import com.projectgraphite.slate.link.DiscordKeys
import com.projectgraphite.slate.link.DiscordNotice
import com.projectgraphite.slate.ui.CHAT_BARRED
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ChatMessages
import com.projectgraphite.slate.ui.ChatSheet
import com.projectgraphite.slate.ui.Choice
import com.projectgraphite.slate.ui.DiscordFace
import com.projectgraphite.slate.ui.DiscordSheet
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.PersonRow
import com.projectgraphite.slate.ui.PersonSheet
import com.projectgraphite.slate.ui.ShareSheet
import com.projectgraphite.slate.ui.Sheet
import com.projectgraphite.slate.ui.TalkButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.chatAccess
import com.projectgraphite.slate.ui.discordState
import com.projectgraphite.slate.ui.openChat
import com.projectgraphite.slate.ui.shareScreen
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

val TALK = does("talk.start")

@Composable
fun Modifier.holdToTalk(begin: KeyAction.Do = TALK, end: KeyAction.Do = does("talk.stop"), onDown: (Boolean) -> Unit = {}): Modifier {
    val slate = LocalSlate.current
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    val talk = remember(begin) {
        object {
            var holding: Job? = null

            fun start() {
                holding = scope.launch { while (slate.perform(begin.act) { begin.with.forEach(::put) }) delay(1_000) }
            }

            fun stop() {
                holding?.let {
                    it.cancel()
                    holding = null
                    slate.act(end.act) { end.with.forEach(::put) }
                }
            }
        }
    }
    DisposableEffect(begin) { onDispose(talk::stop) }
    return ownsHold().semantics(mergeDescendants = true) { role = Role.Button }.pointerInput(begin) {
        awaitEachGesture {
            awaitFirstDown().consume()
            view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
            talk.start()
            onDown(true)
            try {
                waitForUpOrCancellation()?.consume()
            } finally {
                talk.stop()
                onDown(false)
            }
        }
    }
}

private fun discordKey(label: String, icon: String, action: KeyAction, sheet: Sheet? = null, face: (Discord) -> Face?) =
    Ready("Discord", label, icon, action, sheet = sheet, topics = { listOf(discord) }) {
        discordState()?.let { if (it.ready) face(it) else Face(note = "Not connected") }
    }

val discordKeys = listOf(
    discordKey("Mute in Discord", "mic", does("discord.mute")) { if (it.mute) Face(on = true, icon = "micOff", note = "Muted") else null },
    discordKey("Deafen in Discord", "headphones", does("discord.deafen")) { if (it.deaf) Face(on = true, icon = "headphonesOff", note = "Deafened") else null },
    discordKey("Push to talk", "mic", TALK) { if (it.talking) Face(on = true, note = "Talking", live = true) else Face(note = "Hold") },
    discordKey("Share a screen", "screen", does("discord.share"), ShareSheet()) {
        if (it.sharing) Face(on = true, label = "Stop sharing", note = "Sharing", tap = does("discord.share", "value" to JsonPrimitive(false))) else null
    },
    discordKey("Discord input mode", "keyboard", does("discord.mode")) { Face(note = if (it.mode == "PUSH_TO_TALK") "Push to talk" else "Voice activity") },
    discordKey("Discord noise suppression", "bolt", does("discord.toggle", "what" to JsonPrimitive("noise_suppression"))) {
        val on = it.toggles["noise_suppression"] == true
        Face(on = on, note = if (on) "On" else "Off")
    },
)

private fun joinKey(label: String, channel: String) = discordKey(label, "headphones", does("discord.join", "channel" to JsonPrimitive(channel))) { state ->
    if (state.call?.id == channel) Face(on = true, note = "In the call") else null
}

private fun soundKey(label: String, sound: String, server: String) =
    discordKey(label, "music", does("discord.sound", "sound" to JsonPrimitive(sound), "server" to JsonPrimitive(server))) { null }

fun chosenDiscordKey(action: KeyAction): Ready? {
    if (action !is KeyAction.Do) return null
    val with = { key: String -> (action.with[key] as? JsonPrimitive)?.contentOrNull }
    return when (action.act) {
        "discord.join" -> with("channel")?.let { joinKey("", it) }
        "discord.sound" -> with("sound")?.let { soundKey("", it, with("server").orEmpty()) }
        else -> null
    }
}

fun DiscordKeys.choices(): List<Ready> =
    rooms.map { joinKey(listOfNotNull("Join ${it.name}", it.place).joinToString(", "), it.id) } +
        sounds.map { soundKey("Play ${it.name}", it.id, it.server) }

@Composable
fun CallControls(state: Discord, talk: Boolean) {
    val slate = LocalSlate.current
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val room = (maxWidth / 48.dp).toInt()
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceEvenly) {
            val (mute, muting) = expecting(state.mute)
            val (deaf, deafening) = expecting(state.deaf)
            val (inCall, leaving) = expecting(state.call != null)
            GlyphButton(if (mute) "micOff" else "mic", if (mute) "Unmute" else "Mute", active = mute) { muting(!mute) { slate.perform("discord.mute") } }
            GlyphButton(if (deaf) "headphonesOff" else "headphones", if (deaf) "Undeafen" else "Deafen", active = deaf) { deafening(!deaf) { slate.perform("discord.deafen") } }
            GlyphButton("callEnd", "Leave the call", enabled = inCall, active = inCall) { leaving(false) { slate.perform("discord.leave") } }
            if (state.call != null && state.canShare && room > 3) {
                GlyphButton("screen", if (state.sharing) "Stop sharing" else "Share a screen", active = state.sharing) { slate.shareScreen(state) }
            }
        }
    }
    if (talk) TalkButton(state.talking, Modifier.fillMaxWidth())
}

@Composable
private fun ColumnScope.InCall(state: Discord, tall: Boolean, roomy: Boolean, pictured: Boolean, colour: Boolean) {
    val call = state.call ?: return
    val sheets = LocalSheets.current
    val open = { id: String, name: String, me: Boolean -> if (me) sheets.open(DiscordSheet(pictured, colour)) else sheets.open(PersonSheet(id, name, pictured, colour)) }
    if (roomy) Line(listOfNotNull(call.name, call.place).joinToString(" · "), style = Type.strong)
    if (tall) LazyColumn(Modifier.weight(1f)) {
        items(call.people, { it.id }) { person -> PersonRow(person, pictured, colour) { open(person.id, person.name, person.me) } }
    } else LazyRow(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        items(call.people, { it.id }) { person -> DiscordFace(person, 36.dp, pictured, colour) }
    }
}

@Composable
private fun ColumnScope.Idle(state: Discord, what: String, words: Boolean) {
    val slate = LocalSlate.current
    val (uncleared, clearing) = expecting(state.notifications.isNotEmpty())
    val clear = { clearing(false) { slate.perform("discord.clear") } }
    when (what) {
        "rooms" -> {
            val rooms = remember(state.favourites, state.recent) { (state.favourites + state.recent).distinctBy { it.id } }
            val (joining, expect) = expecting(state.call?.id.orEmpty())
            if (rooms.isEmpty()) Hint("Join a channel once, or add a favourite", Modifier.weight(1f))
            else LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                items(rooms, { it.id }) { room -> Choice(room.name, joining == room.id, Modifier.fillMaxWidth(), room.place) { expect(room.id) { slate.perform("discord.join") { put("channel", room.id) } } } }
            }
        }
        "notices" -> {
            if (!uncleared) Hint("No notifications", Modifier.weight(1f))
            else LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                items(state.notifications) { notice -> Choice(notice.title, null, Modifier.fillMaxWidth(), notice.body.ifEmpty { null }.takeIf { words }) { slate.openChat(notice.channel) } }
            }
        }
        "ticker" -> Ticker(if (uncleared) state.notifications else emptyList(), words, Modifier.weight(1f), clear)
        else -> Hint("Not in a call", Modifier.weight(1f))
    }
}

@Composable
private fun Ticker(notices: List<DiscordNotice>, words: Boolean, modifier: Modifier, onClear: () -> Unit) {
    val slate = LocalSlate.current
    var index by remember { mutableIntStateOf(0) }
    if (notices.isEmpty()) return Hint("No notifications", modifier)
    val at = index % notices.size
    val notice = notices[at]
    Row(modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp), androidx.compose.ui.Alignment.CenterVertically) {
        Choice(notice.title, null, Modifier.weight(1f), if (words) notice.body.ifEmpty { null } else "${at + 1} of ${notices.size}") { slate.openChat(notice.channel) }
        if (notices.size > 1) GlyphButton("next", "Next notification") { index = at + 1 }
        GlyphButton("close", "Clear the notifications", onClick = onClear)
    }
}

@Composable
fun ChatWidget(tile: Tile, colour: Boolean) {
    val state = discordState()
    val call = state?.takeIf(Discord::ready)?.call
    val chat by LocalSlate.current.link.topics.discordChat.value.collectAsStateWithLifecycle()
    val pictured = tile.shows(DISCORD_FACES)
    Card(title = call?.name ?: "Discord chat", detail = call?.let { ChatSheet(it.id, it.name, pictured, colour, ofCall = true) }) {
        when {
            state == null -> Hint("Waiting for the PC")
            !state.ready -> Mend(state.why ?: "Connecting to Discord", state.fix)
            call == null -> Hint("Not in a call")
            !state.canChat -> Mend(CHAT_BARRED, chatAccess)
            else -> ChatMessages(chat?.takeIf { it.channel == call.id }, pictured, colour, Modifier.fillMaxSize())
        }
    }
}

@Composable
fun DiscordWidget(tile: Tile, colour: Boolean) {
    val state = discordState()
    val pictured = tile.shows(DISCORD_FACES)
    Card(title = "Discord", detail = DiscordSheet(pictured, colour)) {
        when {
            state == null -> Hint("Waiting for the PC")
            !state.ready -> Mend(state.why ?: "Connecting to Discord", state.fix)
            else -> BoxWithConstraints(Modifier.fillMaxSize()) {
                val body = maxHeight - if (tile.shows(DISCORD_TALK)) 56.dp else 0.dp
                Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp, androidx.compose.ui.Alignment.Bottom)) {
                    if (body >= 100.dp) {
                        if (state.call != null) InCall(state, body >= 180.dp, body >= 140.dp, pictured, colour)
                        else Idle(state, tile[DISCORD_IDLE], tile.shows(DISCORD_WORDS))
                    }
                    CallControls(state, tile.shows(DISCORD_TALK))
                }
            }
        }
    }
}
