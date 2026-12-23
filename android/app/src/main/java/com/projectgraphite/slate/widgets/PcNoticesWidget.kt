package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.ui.expecting
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.NOTICE_TEXT
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.PcNotice
import com.projectgraphite.slate.ui.AppIcon
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.PcNoticesSheet
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.serialization.json.put

const val NOTICES_OFF = "Turn on PC notifications in Slate on the PC, under Mods"

@Composable
fun PcNoticesWidget(tile: Tile) {
    val slate = LocalSlate.current
    val known by slate.link.topics.bridge.notices.value.collectAsStateWithLifecycle()
    Card(title = "PC notifications", detail = PcNoticesSheet()) {
        val notices = known ?: return@Card Hint("Waiting for the PC")
        val why = notices.why
        when {
            !notices.on -> Hint(NOTICES_OFF)
            why != null -> Hint(why)
            notices.items.isEmpty() -> Hint("No notifications on the PC")
            else -> LazyColumn(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                items(notices.items, { it.id }) { NoticeRow(it, tile.shows(NOTICE_TEXT), 3) }
            }
        }
    }
}

@Composable
fun NoticeRow(notice: PcNotice, body: Boolean, lines: Int, onClick: (() -> Unit)? = null) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    rememberTick(30_000)
    val (there, expect) = expecting(true, notice.id)
    if (there) Row(
        Modifier.fillMaxWidth().then(if (onClick == null) Modifier else Modifier.clickable(onClick = onClick)),
        Arrangement.spacedBy(10.dp),
        Alignment.Top,
    ) {
        AppIcon("app", notice.appId, Modifier.size(28.dp), true) { Glyph("bell", tint = palette.muted, size = 24.dp) }
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            Line("${notice.app} · ${ago(slate.link.pcNow() - notice.at)}", style = Type.small, color = palette.muted)
            if (notice.title.isNotEmpty()) Line(notice.title, style = Type.label)
            if (body && notice.text.isNotEmpty()) Text(notice.text, color = palette.ink, style = Type.small, maxLines = lines, overflow = TextOverflow.Ellipsis)
            notice.code?.let { code ->
                TextButton("Copy $code", icon = "copy") {
                    slate.bridge.copyHere(code, private = true)
                    slate.notify("Copied the code to this device", true)
                }
            }
        }
        GlyphButton("close", "Dismiss ${notice.title.ifEmpty { notice.app }}") { expect(false) { slate.perform("notices.dismiss") { put("id", notice.id) } } }
    }
}
