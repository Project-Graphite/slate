package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.widgets.KeyIcon

private val CELL = 76.dp
private val NARROWEST = 70.dp
private val BETWEEN = 6.dp

@Composable
fun KeyShelf(keys: List<DeckKey>, onAdd: () -> Unit, onMove: (Int, Int) -> Unit, said: (DeckKey) -> String = { it.label.ifEmpty { "Unnamed" } }, onOpen: (Int) -> Unit) {
    val palette = LocalPalette.current
    Shelf(
        keys, DeckKey::id, NARROWEST, { CELL }, BETWEEN, ControlShape, said, onOpen, onMove,
        end = { modifier ->
            Box(
                modifier.clip(ControlShape).border(1.dp, palette.outline, ControlShape).semantics { contentDescription = "Add a key" }.clickable(role = Role.Button, onClick = rememberPress(onAdd)),
                Alignment.Center,
            ) { Glyph("plus", tint = palette.muted) }
        },
    ) { one, held, modifier ->
        Column(
            modifier.background(palette.raised).border(1.dp, if (held) palette.ink else palette.raised, ControlShape).padding(start = 4.dp, end = 4.dp, top = 11.dp),
            Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally,
        ) {
            KeyIcon(one, 24.dp, false, palette.ink)
            Text(said(one), color = palette.muted, style = Type.small.copy(fontSize = 11.sp, lineHeight = 14.sp), textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
    }
}
