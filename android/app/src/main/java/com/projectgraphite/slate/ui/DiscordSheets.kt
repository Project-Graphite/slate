package com.projectgraphite.slate.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import android.util.Base64
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Discord
import com.projectgraphite.slate.link.DiscordChat
import com.projectgraphite.slate.link.DiscordKeys
import com.projectgraphite.slate.link.DiscordPerson
import com.projectgraphite.slate.link.DiscordRoom
import com.projectgraphite.slate.link.DiscordRooms
import com.projectgraphite.slate.link.DiscordServer
import com.projectgraphite.slate.link.DiscordSide
import com.projectgraphite.slate.link.SharedScreen
import com.projectgraphite.slate.link.SharedWindow
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.Ready
import com.projectgraphite.slate.widgets.choices
import com.projectgraphite.slate.widgets.holdToTalk
import kotlinx.coroutines.delay
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.concurrent.ConcurrentHashMap

private val pictures = ConcurrentHashMap<String, ImageBitmap>()

@Composable
private fun discordPicture(key: String, wanted: Boolean, build: JsonObjectBuilder.() -> Unit): ImageBitmap? {
    val slate = LocalSlate.current
    val image by produceState(pictures[key], key, wanted) {
        if (!wanted || value != null) return@produceState
        value = try {
            val bytes = Base64.decode(slate.link.act("avatar", build).jsonPrimitive.content, Base64.DEFAULT)
            decodeImage(bytes)?.also { pictures[key] = it }
        } catch (_: ActionFailed) {
            null
        }
    }
    return image.takeIf { wanted }
}

@Composable
fun discordState(): Discord? {
    val state by LocalSlate.current.link.topics.discord.value.collectAsStateWithLifecycle()
    return state
}

private suspend inline fun <reified T> Slate.fetch(action: String, noinline build: JsonObjectBuilder.() -> Unit = {}): T? = try {
    wire.decodeFromJsonElement<T>(link.act(action, build))
} catch (error: ActionFailed) {
    notify(error.message.orEmpty(), false)
    null
}

@Composable
fun DiscordFace(person: DiscordPerson, size: Dp, pictured: Boolean, colour: Boolean, modifier: Modifier = Modifier) {
    val palette = LocalPalette.current
    val image = discordPicture("${person.id}/${person.avatar}", pictured && person.avatar != null) {
        put("user", person.id)
        put("avatar", person.avatar)
    }
    Box(
        modifier.size(size).border(2.dp, if (person.speaking) palette.ink else palette.ink.copy(alpha = 0f), CircleShape).padding(3.dp).clip(CircleShape).background(palette.raised),
        Alignment.Center,
    ) {
        image?.let { Image(it, null, Modifier.size(size), contentScale = ContentScale.Crop, colorFilter = pictureFilter(colour)) }
            ?: Text(person.name.take(1).uppercase(), color = palette.ink, style = Type.label)
    }
}

@Composable
fun PersonRow(person: DiscordPerson, pictured: Boolean, colour: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val palette = LocalPalette.current
    Row(
        modifier.fillMaxWidth().defaultMinSize(minHeight = 48.dp).clip(ControlShape).clickable(role = Role.Button, onClick = rememberPress(onClick)).padding(horizontal = 4.dp),
        Arrangement.spacedBy(10.dp),
        Alignment.CenterVertically,
    ) {
        DiscordFace(person, 36.dp, pictured, colour)
        Line(if (person.me) "${person.name} (you)" else person.name, Modifier.weight(1f), color = if (person.silenced) palette.muted else palette.ink)
        if (person.silenced) Glyph("volumeMute", tint = palette.muted, size = 18.dp, description = "Muted for you")
        if (person.deaf) Glyph("headphonesOff", tint = palette.muted, size = 18.dp, description = "Deafened")
        else if (person.mute) Glyph("micOff", tint = palette.muted, size = 18.dp, description = "Muted")
    }
}

@Composable
fun TalkButton(talking: Boolean, modifier: Modifier = Modifier) {
    val palette = LocalPalette.current
    val ink = if (talking) palette.onInk else palette.ink
    Row(
        modifier.defaultMinSize(minHeight = 48.dp).clip(ControlShape).background(if (talking) palette.accent else palette.raised)
            .holdToTalk()
            .padding(horizontal = 18.dp, vertical = 10.dp),
        Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
        Alignment.CenterVertically,
    ) {
        Glyph("mic", tint = ink, size = 20.dp)
        Text("Hold to talk", color = ink, style = Type.strong)
    }
}

fun Slate.join(room: String) = act("discord.join") { put("channel", room) }

fun Slate.openChat(channel: String) = act("discord.open") { put("channel", channel) }

private fun Slate.favourite(channel: String, on: Boolean) = act("discord.favourite") {
    put("channel", channel)
    put("on", on)
}

@Composable
private fun RoomRow(name: String, detail: String?, id: String, favourite: Boolean) {
    val slate = LocalSlate.current
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        Choice(name, null, Modifier.weight(1f), detail) { slate.join(id) }
        GlyphButton("message", "Open its chat on the PC") { slate.openChat(id) }
        GlyphButton("pin", if (favourite) "Remove from favourites" else "Add to favourites", active = favourite) { slate.favourite(id, !favourite) }
    }
}

@Composable
private fun Rooms(title: String, rooms: List<DiscordRoom>, favourites: List<DiscordRoom>) {
    if (rooms.isEmpty()) return
    Heading(title)
    rooms.forEach { room -> RoomRow(room.name, room.place, room.id, favourites.any { it.id == room.id }) }
}

@Composable
private fun Setup(state: Discord) {
    val slate = LocalSlate.current
    state.problem?.let { Text(it, color = LocalPalette.current.muted, style = Type.body) }
    when {
        !state.app -> {
            Heading("Set up Discord")
            Text("Keep Discord open on the PC. Then choose Connect Discord in the Slate menu next to the clock on the PC and follow the steps there.", style = Type.body)
        }
        state.state == "login" -> {
            Text("Press the button, then press Authorize in Discord on the PC.", style = Type.body)
            TextButton("Sign in", Modifier.fillMaxWidth(), strong = true) { slate.act("discord.connect") }
        }
        state.state == "refused" -> Text("Disconnect below, then connect again to be asked once more.", style = Type.body)
        state.state == "connecting" || state.state == "asleep" -> Text("Connecting to Discord", style = Type.body)
        else -> Text("Open Discord on the PC. Slate connects by itself.", style = Type.body)
    }
    if (state.app) HoldButton("Hold to disconnect", Modifier.fillMaxWidth(), "close") { slate.act("discord.disconnect") }
}

class DiscordSheet(private val pictured: Boolean, private val colour: Boolean) : Sheet("Discord") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val state = discordState() ?: return Text("Waiting for the PC", style = Type.body)
        if (!state.ready) return Setup(state)
        val call = state.call
        if (call != null) {
            Heading(listOfNotNull(call.name, call.place).joinToString(" · "))
            call.people.forEach { person -> PersonRow(person, pictured, colour) { if (!person.me) sheets.open(PersonSheet(person.id, person.name, pictured, colour)) } }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton(if (state.mute) "Unmute" else "Mute", Modifier.weight(1f), if (state.mute) "micOff" else "mic", strong = state.mute) { slate.act("discord.mute") }
            TextButton(if (state.deaf) "Undeafen" else "Deafen", Modifier.weight(1f), if (state.deaf) "headphonesOff" else "headphones", strong = state.deaf) { slate.act("discord.deafen") }
        }
        TalkButton(state.talking, Modifier.fillMaxWidth())
        if (state.noKey) Text("Push to talk has no key in Discord. Set one in Discord's voice settings, or hold to talk will not be heard.", color = LocalPalette.current.danger, style = Type.small)
        if (call != null) {
            TextButton("Chat of this channel", Modifier.fillMaxWidth(), "message") { sheets.open(ChatSheet(call.id, call.name)) }
            TextButton("Leave the call", Modifier.fillMaxWidth(), "callEnd") { slate.act("discord.leave") }
            if (state.canShare) TextButton(if (state.sharing) "Stop sharing" else "Share a screen", Modifier.fillMaxWidth(), "screen", strong = state.sharing) {
                slate.shareScreen(state)
            }
        }
        Rooms("Favourites", state.favourites, state.favourites)
        Rooms("Recent", state.recent.filter { room -> state.favourites.none { it.id == room.id } }, state.favourites)
        Heading("More")
        TextButton("Servers and channels", Modifier.fillMaxWidth(), "folder") { sheets.open(ServersSheet(colour)) }
        TextButton("Soundboard", Modifier.fillMaxWidth(), "music") { sheets.open(SoundboardSheet()) }
        TextButton("Voice settings", Modifier.fillMaxWidth(), "settings") { sheets.open(VoiceSheet()) }
        TextButton("Notifications", Modifier.fillMaxWidth(), "bell") { sheets.open(NoticesSheet()) }
        HoldButton("Hold to disconnect", Modifier.fillMaxWidth(), "close") { slate.act("discord.disconnect") }
    }
}

class PersonSheet(private val id: String, name: String, private val pictured: Boolean, private val colour: Boolean) : Sheet(name) {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val person = discordState()?.call?.people?.firstOrNull { it.id == id } ?: return Text("They left the call", style = Type.body)
        DiscordFace(person, 72.dp, pictured, colour, Modifier.align(Alignment.CenterHorizontally))
        Heading("Volume for you: ${person.volume}%")
        Slide(person.volume / 2, person.silenced, "Volume of ${person.name}", Modifier.fillMaxWidth()) {
            slate.act("discord.volume") {
                put("side", "user")
                put("channel", person.id)
                put("value", it * 2)
            }
        }
        TextButton(if (person.silenced) "Unmute for you" else "Mute for you", Modifier.fillMaxWidth(), "volumeMute", strong = person.silenced) {
            slate.act("discord.person") {
                put("user", person.id)
                put("mute", !person.silenced)
            }
        }
    }
}

@Composable
private fun ServerRow(server: DiscordServer, colour: Boolean, onClick: () -> Unit) {
    val image = discordPicture(server.id, true) { put("server", server.id) }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Box(Modifier.size(36.dp).clip(CircleShape).background(LocalPalette.current.raised), Alignment.Center) {
            image?.let { Image(it, null, Modifier.size(36.dp), contentScale = ContentScale.Crop, colorFilter = pictureFilter(colour)) }
                ?: Text(server.name.take(1).uppercase(), style = Type.label)
        }
        Choice(server.name, null, Modifier.weight(1f), onClick = onClick)
    }
}

class ServersSheet(private val colour: Boolean) : Sheet("Servers") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val lists by slate.link.topics.discordLists.value.collectAsStateWithLifecycle()
        val servers = lists?.servers.orEmpty()
        if (servers.isEmpty()) Text("No servers yet", style = Type.body)
        servers.forEach { server -> ServerRow(server, colour) { sheets.open(ServerSheet(server.id, server.name)) } }
    }
}

class ServerSheet(private val id: String, name: String) : Sheet(name) {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val state = discordState()
        val rooms by produceState<DiscordRooms?>(null, id, state?.call?.id) { value = slate.fetch("browse.server") { put("server", id) } }
        val found = rooms ?: return Text("Reading the channels", style = Type.body)
        Heading("Voice")
        found.voice.forEach { room ->
            RoomRow(room.name, room.people.joinToString().ifEmpty { null }, room.id, state?.favourites.orEmpty().any { it.id == room.id })
        }
        if (found.text.isNotEmpty()) Heading(if (state?.canChat == true) "Text channels" else "Open on the PC")
        val sheets = LocalSheets.current
        found.text.forEach { room -> Choice("# ${room.name}", null, Modifier.fillMaxWidth()) { if (state?.canChat == true) sheets.open(ChatSheet(room.id, room.name)) else slate.openChat(room.id) } }
    }
}

class ChatSheet(private val channel: String, name: String) : Sheet(name, wide = true, scrolls = false) {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val state = discordState() ?: return
        val chat by produceState<Pair<DiscordChat?, String?>>(null to null, channel, state.canChat) {
            while (state.canChat) {
                value = try {
                    wire.decodeFromJsonElement<DiscordChat>(slate.link.act("browse.chat") { put("channel", channel) }) to null
                } catch (error: ActionFailed) {
                    value.first to error.message
                }
                delay(5_000)
            }
        }
        if (!state.canChat) Text("To read chat, disconnect Discord on the PC and connect it again.", color = palette.muted, style = Type.body)
        chat.second?.let { Text(it, color = palette.danger) }
        val messages = chat.first?.messages
        if (messages?.isEmpty() == true) Text("Nothing here yet.", color = palette.muted)
        val list = rememberLazyListState()
        LaunchedEffect(messages?.lastOrNull()) { list.scrollToItem(maxOf(messages.orEmpty().lastIndex, 0)) }
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), list, verticalArrangement = Arrangement.spacedBy(10.dp)) {
            items(messages.orEmpty()) { message ->
                Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp)) {
                    Heading(listOfNotNull(if (message.mine) "You" else message.author, message.at?.let { OffsetDateTime.parse(it).atZoneSameInstant(ZoneId.systemDefault()).format(DateTimeFormatter.ofPattern("d MMM HH:mm")) }).joinToString(", "))
                    if (message.text.isNotEmpty()) Text(message.text, style = Type.body)
                    if (message.files > 0) Text(if (message.files == 1) "One file" else "${message.files} files", color = palette.muted, style = Type.small)
                }
            }
        }
        TextButton("Open on the PC", Modifier.fillMaxWidth(), "monitor") { slate.openChat(channel) }
    }
}

fun Slate.shareScreen(state: Discord) = if (state.sharing) act("discord.share") { put("value", false) } else sheets.open(ShareSheet())

class ShareSheet : Sheet("Share a screen") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val state = discordState()
        val screens by produceState<List<SharedScreen>?>(null) { value = slate.fetch("browse.screens") }
        val windows by produceState<List<SharedWindow>?>(null) { value = slate.fetch("browse.windows") }
        if (state?.canShare == false) return Text("Discord has not allowed screen sharing. Disconnect Discord on the PC and connect it again.", color = LocalPalette.current.muted, style = Type.body)
        if (state?.call == null) Text("Join a voice channel to share", color = LocalPalette.current.muted, style = Type.body)
        val share = { what: JsonObjectBuilder.() -> Unit ->
            slate.act("discord.share") {
                put("value", true)
                what()
            }
            sheets.back()
        }
        Heading("A whole screen")
        screens?.forEach { Choice(it.name, null, Modifier.fillMaxWidth(), it.detail) { share { put("screen", it.screen) } } }
        Heading("An open app")
        windows?.forEach { Choice(it.name, null, Modifier.fillMaxWidth(), it.app.takeIf { app -> app != it.name }) { share { put("pid", it.pid) } } }
        TextButton("Choose on the PC", Modifier.fillMaxWidth(), "monitor") { share {} }
    }
}

class SoundboardSheet : Sheet("Soundboard", wide = true) {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val lists by slate.link.topics.discordLists.value.collectAsStateWithLifecycle()
        val inCall = discordState()?.call != null
        if (!inCall) Text("Join a voice channel to play a sound", color = LocalPalette.current.muted, style = Type.body)
        val servers = lists?.servers.orEmpty().associate { it.id to it.name }
        lists?.sounds.orEmpty().groupBy { it.server }.forEach { (server, sounds) ->
            Heading(servers[server] ?: "Discord")
            sounds.chunked(3).forEach { row ->
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                    row.forEach { sound ->
                        Choice(listOfNotNull(sound.emoji, sound.name).joinToString(" "), null, Modifier.weight(1f)) {
                            slate.act("discord.sound") {
                                put("sound", sound.id)
                                put("server", sound.server)
                            }
                        }
                    }
                    repeat(3 - row.size) { Box(Modifier.weight(1f)) }
                }
            }
        }
    }
}

private val toggleNames = mapOf(
    "noise_suppression" to "Noise suppression",
    "echo_cancellation" to "Echo cancellation",
    "automatic_gain_control" to "Automatic gain control",
    "qos" to "Quality of service priority",
    "silence_warning" to "Silence warning",
)

class VoiceSheet : Sheet("Voice settings") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val state = discordState() ?: return
        Heading("Input mode")
        Options(listOf("VOICE_ACTIVITY", "PUSH_TO_TALK"), state.mode, { if (it == "PUSH_TO_TALK") "Push to talk" else "Voice activity" }) { mode ->
            slate.act("discord.mode") { put("mode", mode) }
        }
        Side("input", "Microphone", state.input, 100)
        Side("output", "Speakers", state.output, 200)
        Heading("Processing")
        state.toggles.forEach { (key, on) ->
            Choice(toggleNames[key] ?: key, on, Modifier.fillMaxWidth(), if (on) "On" else "Off") {
                slate.act("discord.toggle") {
                    put("what", key)
                    put("value", !on)
                }
            }
        }
    }

    @Composable
    private fun Side(side: String, title: String, settings: DiscordSide, most: Int) {
        val slate = LocalSlate.current
        Heading("$title: ${settings.volume}%")
        Slide(settings.volume * 100 / most, false, "$title volume", Modifier.fillMaxWidth()) {
            slate.act("discord.volume") {
                put("side", side)
                put("value", it * most / 100)
            }
        }
        settings.devices.forEach { device ->
            Choice(device.name, device.id == settings.device, Modifier.fillMaxWidth()) {
                slate.act("discord.device") {
                    put("side", side)
                    put("device", device.id)
                }
            }
        }
    }
}

class NoticesSheet : Sheet("Notifications") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val notices = discordState()?.notifications.orEmpty()
        if (notices.isNotEmpty()) TextButton("Clear", Modifier.fillMaxWidth(), "close") { slate.act("discord.clear") }
        if (notices.isEmpty()) Text("Nothing yet. New Discord notifications show here while Slate is open.", color = LocalPalette.current.muted, style = Type.body)
        notices.forEach { notice -> Choice(notice.title, null, Modifier.fillMaxWidth(), notice.body.ifEmpty { null }) { slate.openChat(notice.channel) } }
    }
}

suspend fun Slate.discordChoices(): List<Ready> = try {
    wire.decodeFromJsonElement<DiscordKeys>(link.act("browse.keys")).choices()
} catch (_: ActionFailed) {
    emptyList()
}
