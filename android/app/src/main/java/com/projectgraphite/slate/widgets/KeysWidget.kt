package com.projectgraphite.slate.widgets

import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.APP_ICON
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.ui.AppIcon
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.CardShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberPress
import kotlinx.serialization.json.put

fun columnsFor(count: Int, width: Float, height: Float): Int = (1..count).maxByOrNull { columns ->
    minOf(width / columns, height / ((count + columns - 1) / columns) * 1.25f)
} ?: 1

@Composable
fun KeysWidget(tile: Tile, colour: Boolean, goTo: (String) -> Unit) {
    if (tile.keys.isEmpty()) return Card { Hint("Add keys in edit mode") }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val columns = columnsFor(tile.keys.size, maxWidth.value, maxHeight.value)
        val rows = tile.keys.chunked(columns)
        val icon = minOf(maxWidth / columns, maxHeight / rows.size) * 0.3f
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            rows.forEach { row ->
                Row(Modifier.weight(1f).fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
                    row.forEach { KeyButton(it, colour, icon.coerceIn(20.dp, 44.dp), Modifier.weight(1f), goTo) }
                    repeat(columns - row.size) { Box(Modifier.weight(1f)) }
                }
            }
        }
    }
}

@Composable
private fun KeyButton(key: DeckKey, colour: Boolean, icon: Dp, modifier: Modifier, goTo: (String) -> Unit) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val on = isOn(slate, key.action)
    val needsHold = key.action == KeyAction.System("sleep")
    val run = rememberPress { slate.run(key.action, goTo) }
    Column(
        modifier.fillMaxHeight().clip(CardShape).background(if (on) palette.ink else palette.surface)
            .combinedClickable(
                role = Role.Button,
                onLongClick = if (needsHold) run else null,
                onClick = if (needsHold) ({ slate.notify("Hold “${key.label}” to run it") }) else run,
            )
            .padding(8.dp),
        Arrangement.spacedBy(8.dp, Alignment.CenterVertically),
        Alignment.CenterHorizontally,
    ) {
        val ink = if (on) palette.onInk else palette.ink
        KeyIcon(key, icon, colour, ink)
        if (key.label.isNotEmpty()) Line(key.label, style = Type.label, color = ink)
    }
}

@Composable
fun KeyIcon(key: DeckKey, size: Dp, colour: Boolean, ink: androidx.compose.ui.graphics.Color) {
    val action = key.action
    if (key.icon == APP_ICON && action is KeyAction.App) AppIcon("app", action.id, Modifier.size(size), colour) { Glyph("sparkle", tint = ink, size = size) }
    else Glyph(key.icon, tint = ink, size = size)
}

@Composable
private fun isOn(slate: Slate, action: KeyAction): Boolean = when (action) {
    is KeyAction.SonarMute -> {
        val sonar by slate.link.topics.sonar.value.collectAsStateWithLifecycle()
        sonar?.channels?.any { it.id == action.channel && it.muted } == true
    }
    is KeyAction.WindowsMute -> {
        val sound by slate.link.topics.sound.value.collectAsStateWithLifecycle()
        (if (action.side == "input") sound?.input else sound?.output)?.muted == true
    }
    else -> false
}

fun Slate.run(action: KeyAction, goTo: (String) -> Unit) {
    val topics = link.topics
    when (action) {
        is KeyAction.App -> act("open") { put("app", action.id) }
        is KeyAction.Link -> act("link") { put("url", action.url) }
        is KeyAction.Hotkey -> act("keys") { put("keys", action.keys) }
        is KeyAction.System -> act("system") { put("what", action.what) }
        is KeyAction.Media -> act("media.${action.what}")
        is KeyAction.Command -> act("command") { put("name", action.name) }
        is KeyAction.Page -> goTo(action.page)
        is KeyAction.SonarMute -> {
            val channel = topics.sonar.value.value?.channels?.firstOrNull { it.id == action.channel } ?: return notify("Sonar is not running on the PC")
            act("sonar.mute") { put("channel", channel.id); put("value", !channel.muted) }
        }
        is KeyAction.SonarSwap -> {
            val sonar = topics.sonar.value.value?.takeIf { it.running } ?: return notify("Sonar is not running on the PC")
            val devices = if (action.side == "mic") sonar.inputs else sonar.outputs
            if (devices.size < 2) return notify("Sonar has no other device to swap to")
            val next = devices[(devices.indexOfFirst { it.id == sonar.routes[if (action.side == "mic") "mic" else "game"] } + 1) % devices.size]
            act("sonar.route") { put("channel", action.side); put("id", next.id) }
            notify(next.name)
        }
        is KeyAction.WindowsMute -> {
            val side = topics.sound.value.value?.let { if (action.side == "input") it.input else it.output } ?: return notify("The PC has no such device")
            act("audio.mute") { put("side", action.side); put("value", !side.muted) }
        }
    }
}
