package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.board.get
import androidx.compose.runtime.remember
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.NEWS_KIND
import com.projectgraphite.slate.board.NEWS_META
import com.projectgraphite.slate.board.NEWS_ONLY
import com.projectgraphite.slate.board.NEWS_PICTURES
import com.projectgraphite.slate.board.NEWS_UNREAD
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.NewsItemSheet
import com.projectgraphite.slate.ui.NewsSheet
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberTick

@Composable
fun age(at: Long): String {
    val link = LocalSlate.current.link
    rememberTick(30_000)
    return ago(link.pcNow() - at)
}

@Composable
fun NewsWidget(tile: Tile) {
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val news by LocalSlate.current.link.topics.web.news.value.collectAsStateWithLifecycle()
    val kind = tile[NEWS_KIND]
    val only = tile[NEWS_ONLY]
    val unread = tile[NEWS_UNREAD] == "unread"
    val items = remember(news, kind, only, unread) { news?.let { newsShown(it.items, kind, only, unread) } }
    Card(title = "News", detail = NewsSheet(), corner = items?.count { !it.read }?.takeIf { it > 0 }?.let { { Line("$it new", style = Type.small, color = palette.muted) } }) {
        val known = news ?: return@Card Hint("Waiting for the PC")
        if (!known.setup) return@Card Hint("Add a feed in Slate on the PC, under Mods")
        if (items.isNullOrEmpty()) return@Card Hint(known.errors.firstOrNull() ?: "Nothing new")
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val wide = maxWidth > 320.dp
            LazyColumn(Modifier.fillMaxSize()) {
                items(items, { it.id }) { item ->
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 52.dp).clip(ControlShape).clickable { sheets.open(NewsItemSheet(item.id)) }.padding(vertical = 4.dp),
                        Arrangement.spacedBy(10.dp),
                        Alignment.CenterVertically,
                    ) {
                        Box(Modifier.size(6.dp).clip(CircleShape).background(if (item.read) palette.outline else palette.accent))
                        Column(Modifier.weight(1f)) {
                            Text(item.title, color = if (item.read) palette.muted else palette.ink, style = Type.small, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            if (tile.shows(NEWS_META)) Line("${item.source}, ${age(item.at)}", style = Type.label, color = palette.faint)
                        }
                        if (wide && item.picture && tile.shows(NEWS_PICTURES)) NewsPicture(item.id, Modifier.width(64.dp).height(44.dp).clip(ControlShape))
                    }
                }
            }
        }
    }
}
