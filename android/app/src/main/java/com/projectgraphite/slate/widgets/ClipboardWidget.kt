package com.projectgraphite.slate.widgets

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.COPIED
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.SNIPPETS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ClipPicture
import com.projectgraphite.slate.ui.ClipboardSheet
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import kotlinx.serialization.json.put

private fun clipboardKey(label: String, icon: String, keys: String) = Ready("Clipboard", label, icon, KeyAction.Hotkey(keys), topics = { listOf(clipboard) }) {
    val clipboard by link.topics.clipboard.value.collectAsStateWithLifecycle()
    clipboard?.let { Face(note = it.summary) }
}

val clipboardKeys = listOf(
    clipboardKey("Paste on the PC", "clipboard", "ctrl+v"),
    clipboardKey("Copy on the PC", "copy", "ctrl+c"),
)

@Composable
fun ClipboardWidget(tile: Tile) {
    val slate = LocalSlate.current
    val clipboard by slate.link.topics.clipboard.value.collectAsStateWithLifecycle()
    Card(title = "Clipboard", detail = ClipboardSheet()) {
        val known = clipboard ?: return@Card Hint("Waiting for the PC")
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val snippets = if (tile.shows(SNIPPETS)) known.snippets.take(((maxHeight - 72.dp) / 56.dp).toInt().coerceAtLeast(0)) else emptyList()
            val room = maxHeight - 56.dp * snippets.size
            val lines = with(LocalDensity.current) { (room / Type.body.lineHeight.toDp()).toInt().coerceAtLeast(1) }
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
                val rest = Modifier.weight(1f).fillMaxWidth()
                when {
                    known.hidden -> Hint("Marked private on the PC, so it is not shown", rest)
                    !tile.shows(COPIED) -> Hint("Tap to see what is copied", rest)
                    known.text != null -> Text(known.text.take(2_000).trim(), rest, style = Type.body, maxLines = lines, overflow = TextOverflow.Ellipsis)
                    known.picture != null -> ClipPicture(known.picture, rest)
                    else -> Hint(known.summary, rest)
                }
                snippets.forEach { snippet ->
                    TextButton(snippet.name, Modifier.fillMaxWidth(), "send") { slate.act("clip.paste") { put("name", snippet.name) } }
                }
            }
        }
    }
}
