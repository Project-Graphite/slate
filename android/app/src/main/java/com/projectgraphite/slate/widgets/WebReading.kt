package com.projectgraphite.slate.widgets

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
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.INBOX_TEXT
import com.projectgraphite.slate.board.NEWS_KIND
import com.projectgraphite.slate.board.NEWS_META
import com.projectgraphite.slate.board.NEWS_ONLY
import com.projectgraphite.slate.board.NEWS_PICTURES
import com.projectgraphite.slate.board.NEWS_UNREAD
import com.projectgraphite.slate.board.PUSH_AGE
import com.projectgraphite.slate.board.PUSH_KEY
import com.projectgraphite.slate.board.PUSH_LOOK
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.Pushed
import com.projectgraphite.slate.link.Site
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Figure
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.InboxSheet
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.NewsItemSheet
import com.projectgraphite.slate.ui.NewsSheet
import com.projectgraphite.slate.ui.PushedSheet
import com.projectgraphite.slate.ui.SiteSheet
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.WebsitesSheet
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

@Composable
fun SiteDot(site: Site) {
    val palette = LocalPalette.current
    Box(Modifier.size(8.dp).clip(CircleShape).background(when (site.up) {
        true -> palette.accent
        false -> palette.danger
        null -> palette.outline
    }))
}

@Composable
fun History(history: List<Long?>, modifier: Modifier = Modifier) {
    val palette = LocalPalette.current
    Box(
        modifier.drawBehind {
            val top = history.maxOfOrNull { it ?: 0L }?.coerceAtLeast(100) ?: return@drawBehind
            val step = size.width / 30
            history.forEachIndexed { index, ms ->
                val height = if (ms == null) size.height else maxOf(size.height * ms / top, 2.dp.toPx())
                val x = size.width - (history.size - index) * step
                drawRect(if (ms == null) palette.danger else palette.muted, Offset(x, size.height - height), Size(step * 0.7f, height))
            }
        },
    )
}

@Composable
fun WebsitesWidget() {
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val websites by LocalSlate.current.link.topics.web.websites.value.collectAsStateWithLifecycle()
    Card(title = "Websites", detail = WebsitesSheet()) {
        val known = websites ?: return@Card Hint("Waiting for the PC")
        if (!known.setup) return@Card Hint("Add a site in Slate on the PC, under Mods")
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val wide = maxWidth > 280.dp
            LazyColumn(Modifier.fillMaxSize()) {
                items(known.sites, { it.id }) { site ->
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(ControlShape).clickable { sheets.open(SiteSheet(site.id, site.name)) },
                        Arrangement.spacedBy(10.dp),
                        Alignment.CenterVertically,
                    ) {
                        SiteDot(site)
                        Line(site.name, Modifier.weight(1f))
                        if (wide) History(site.history.orEmpty(), Modifier.width(80.dp).height(20.dp))
                        Line(
                            if (site.up == false) "Down" else site.ms?.let { "$it ms" } ?: "-",
                            style = Type.small,
                            color = if (site.up == false) palette.danger else palette.muted,
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun PushedFace(pushed: Pushed, look: String, modifier: Modifier = Modifier) {
    val palette = LocalPalette.current
    val bad = pushed.state == "error"
    val color = if (bad) palette.danger else palette.ink
    Column(modifier, Arrangement.spacedBy(8.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
        when (look) {
            "list" -> LazyColumn(Modifier.weight(1f).fillMaxWidth()) {
                items(pushed.items) { row ->
                    Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), Arrangement.spacedBy(10.dp)) {
                        Line(row.label.orEmpty(), Modifier.weight(1f), Type.small, palette.muted)
                        Line(row.value?.content.orEmpty(), style = Type.strong, color = if (row.state == "error") palette.danger else palette.ink)
                    }
                }
            }
            "light" -> {
                Box(
                    Modifier.size(44.dp).clip(CircleShape).background(
                        when {
                            bad -> palette.danger
                            pushed.state == "warn" -> palette.muted
                            pushed.state == "ok" || pushed.value?.content == "true" -> palette.accent
                            else -> palette.outline
                        },
                    ),
                )
                Line(pushedText(pushed), style = Type.strong, color = color)
            }
            "text" -> Text(pushedText(pushed), color = color, style = Type.headline, textAlign = TextAlign.Center, maxLines = 6, overflow = TextOverflow.Ellipsis)
            else -> {
                Figure(pushedText(pushed), Modifier.weight(1f), pushed.unit, color = color)
                val fraction = if (look == "gauge") gaugeFraction(pushed) else null
                if (fraction != null) Bar(fraction, Modifier.fillMaxWidth().height(10.dp), if (bad) palette.danger else palette.accent)
                else if (pushed.spark.size > 1) Sparkline(pushed.spark, bad, Modifier.fillMaxWidth().height(24.dp))
            }
        }
        pushed.sub?.let { Line(it, style = Type.small, color = palette.muted) }
    }
}

@Composable
fun PushedWidget(tile: Tile) {
    val pushed by LocalSlate.current.link.topics.web.pushed.value.collectAsStateWithLifecycle()
    val key = tile[PUSH_KEY].trim()
    val entry = pushed?.get(key)
    val palette = LocalPalette.current
    Card(title = entry?.title ?: key.ifEmpty { "Pushed value" }, detail = PushedSheet(tile.id), corner = entry?.takeIf { tile.shows(PUSH_AGE) }?.let { { Line(age(it.at), style = Type.small, color = palette.faint) } }) {
        when {
            pushed == null -> Hint("Waiting for the PC")
            key.isEmpty() -> Hint("Tap to choose a key")
            entry == null -> Hint("Nothing sent for $key yet")
            else -> PushedFace(entry, pushedLook(entry, tile[PUSH_LOOK]), Modifier.fillMaxSize())
        }
    }
}

@Composable
fun InboxWidget(tile: Tile) {
    val palette = LocalPalette.current
    val sheets = LocalSheets.current
    val inbox by LocalSlate.current.link.topics.web.inbox.value.collectAsStateWithLifecycle()
    Card(title = "Messages", detail = InboxSheet()) {
        val known = inbox ?: return@Card Hint("Waiting for the PC")
        if (known.messages.isEmpty()) return@Card Hint("No messages. Your scripts can send them, see Webhooks in Slate on the PC, under Mods")
        LazyColumn(Modifier.fillMaxSize()) {
            items(known.messages, { it.id }) { message ->
                Column(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(ControlShape).clickable { sheets.open(InboxSheet()) }.padding(vertical = 4.dp)) {
                    Line(message.title.ifEmpty { message.text }, style = Type.strong, color = if (message.level == "error") palette.danger else palette.ink)
                    if (tile.shows(INBOX_TEXT) && message.title.isNotEmpty() && message.text.isNotEmpty()) Text(message.text, color = palette.muted, style = Type.small, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    Line(age(message.at), style = Type.label, color = palette.faint)
                }
            }
        }
    }
}
