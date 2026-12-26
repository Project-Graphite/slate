package com.projectgraphite.slate.widgets

import java.time.Instant
import androidx.compose.runtime.remember
import androidx.compose.foundation.lazy.items
import android.util.Base64
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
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
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.FRIENDS_OFFLINE
import com.projectgraphite.slate.board.FRIENDS_PICTURES
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.SteamFriend
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.FriendSheet
import com.projectgraphite.slate.ui.FriendsSheet
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.decodeImage
import com.projectgraphite.slate.ui.pictureFilter
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.util.concurrent.ConcurrentHashMap

val peopleKeys = listOf(
    Ready("Games", "Friends online", "game", does("people.show", "what" to JsonPrimitive(Kind.FRIENDS.name)), sheet = FriendsSheet(), topics = { listOf(people.steam) }) {
        val steam by link.topics.people.steam.value.collectAsStateWithLifecycle()
        steam?.takeIf { it.state == "ok" }?.let { Face(on = it.online > 0, note = "${it.online} online") }
    },
)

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

fun since(at: String, now: Long) = ago(now - Instant.parse(at).toEpochMilli())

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

@Composable
fun FriendsWidget(tile: Tile) {
    val steam by LocalSlate.current.link.topics.people.steam.value.collectAsStateWithLifecycle()
    val now = rememberTick(60_000)
    val palette = LocalPalette.current
    Card(title = "Steam friends", detail = FriendsSheet()) {
        val known = steam ?: return@Card Hint("Asking Steam")
        if (known.state == "off") return@Card Hint("Add your Steam Web API key in Slate on the PC, under Mods")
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
