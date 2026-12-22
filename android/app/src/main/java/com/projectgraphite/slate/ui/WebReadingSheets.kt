package com.projectgraphite.slate.ui

import android.content.ActivityNotFoundException
import android.content.Intent
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.PUSH_KEY
import com.projectgraphite.slate.board.with
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Article
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.History
import com.projectgraphite.slate.widgets.NewsPicture
import com.projectgraphite.slate.widgets.PushedFace
import com.projectgraphite.slate.widgets.SiteDot
import com.projectgraphite.slate.widgets.age
import com.projectgraphite.slate.widgets.pushedLook
import com.projectgraphite.slate.widgets.pushedText
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlin.math.floor

class NewsSheet : Sheet("News", wide = true) {
    override val topics = listOf("news")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val news by slate.link.topics.web.news.value.collectAsStateWithLifecycle()
        val known = news?.takeIf { it.setup } ?: return Text("Add a feed in Slate on the PC, under Connections", color = palette.muted)
        var chosen by remember { mutableStateOf("") }
        val sources = listOf("") + known.items.map { it.source }.distinct()
        Options(sources, chosen, { it.ifEmpty { "Everything" } }) { chosen = it }
        val items = known.items.filter { chosen.isEmpty() || it.source == chosen }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton("Mark all read", Modifier.weight(1f), "check") {
                slate.act("news.readall") { put("ids", buildJsonArray { items.forEach { add(JsonPrimitive(it.id)) } }) }
            }
            TextButton("Read again", Modifier.weight(1f), "refresh") { slate.act("news.refresh") }
        }
        known.errors.forEach { Text(it, color = palette.muted, style = Type.small) }
        items.forEach { item ->
            Column(Modifier.fillMaxWidth().heightIn(min = 52.dp).clip(ControlShape).clickable { sheets.open(NewsItemSheet(item.id)) }.padding(vertical = 6.dp, horizontal = 4.dp)) {
                Text(item.title, color = if (item.read) palette.muted else palette.ink, style = Type.body)
                Line("${item.source}, ${age(item.at)}${if (item.meta.isEmpty()) "" else ", ${item.meta}"}", style = Type.small, color = palette.faint)
            }
        }
    }
}

class NewsItemSheet(private val id: String) : Sheet("Reading", wide = true) {
    override val topics = listOf("news")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val context = LocalContext.current
        val palette = LocalPalette.current
        val news by slate.link.topics.web.news.value.collectAsStateWithLifecycle()
        val item = news?.items?.firstOrNull { it.id == id }
        var why by remember { mutableStateOf<String?>(null) }
        val article by produceState<Article?>(null, id) {
            value = try {
                wire.decodeFromJsonElement(Article.serializer(), slate.link.act("news.article") { put("id", id) })
            } catch (error: ActionFailed) {
                why = error.message
                null
            }
        }
        val read = article ?: return Text(why ?: "Reading", color = palette.muted)
        Text(read.title, color = palette.ink, style = Type.title)
        Line("${read.source}, ${age(read.at)}${if (read.meta.isEmpty()) "" else ", ${read.meta}"}", style = Type.small, color = palette.muted)
        if (item?.link == true) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton("Open on the PC", Modifier.weight(1f), "monitor") {
                slate.act("news.open") {
                    put("id", id)
                    put("on", "pc")
                }
            }
            TextButton("Open here", Modifier.weight(1f), "link") {
                slate.tell {
                    val sent = slate.link.act("news.open") {
                        put("id", id)
                        put("on", "tablet")
                    }
                    val url = (sent as? JsonObject)?.get("url")?.jsonPrimitive?.contentOrNull ?: throw ActionFailed("There is no address")
                    try {
                        context.startActivity(Intent(Intent.ACTION_VIEW, url.toUri()))
                    } catch (_: ActivityNotFoundException) {
                        throw ActionFailed("This tablet has no browser")
                    }
                    "Opened on the tablet"
                }
            }
        }
        if (item?.picture == true) NewsPicture(id, Modifier.fillMaxWidth().height(240.dp).clip(ControlShape), ContentScale.Fit)
        read.paragraphs.forEach { Text(it, color = palette.ink, style = Type.body) }
        read.why?.let { Text(it, color = palette.muted, style = Type.small) }
        if (read.paragraphs.isEmpty()) Text("There is no text to show. Open the page instead", color = palette.muted)
    }
}

class WebsitesSheet : Sheet("Websites") {
    override val topics = listOf("websites")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val websites by slate.link.topics.web.websites.value.collectAsStateWithLifecycle()
        val known = websites?.takeIf { it.setup } ?: return Text("Add a site in Slate on the PC, under Connections", color = LocalPalette.current.muted)
        TextButton("Check now", Modifier.fillMaxWidth(), "refresh") { slate.act("websites.check") }
        known.sites.forEach { site ->
            Row(
                Modifier.fillMaxWidth().heightIn(min = 52.dp).clip(ControlShape).clickable { sheets.open(SiteSheet(site.id, site.name)) },
                Arrangement.spacedBy(12.dp),
                Alignment.CenterVertically,
            ) {
                SiteDot(site)
                Line(site.name, Modifier.weight(1f))
                Line(site.why ?: site.ms?.let { "$it ms" } ?: "Not checked yet", style = Type.small, color = LocalPalette.current.muted)
            }
        }
    }
}

class SiteSheet(private val id: String, name: String) : Sheet(name) {
    override val topics = listOf("websites")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val websites by slate.link.topics.web.websites.value.collectAsStateWithLifecycle()
        val site = websites?.sites?.firstOrNull { it.id == id } ?: return Text("Waiting for the PC", color = palette.muted)
        Text(
            when (site.up) {
                true -> "Up"
                false -> "Down"
                null -> "Checking"
            },
            color = if (site.up == false) palette.danger else palette.ink,
            style = Type.title,
        )
        site.why?.let { Text(it, color = palette.ink) }
        site.ms?.let { Text("Answered in $it ms${site.code?.let { code -> " with $code" }.orEmpty()}", color = palette.muted) }
        site.since?.takeIf { it > 0 }?.let { Text("Like this since ${age(it)}", color = palette.muted) }
        site.checked?.takeIf { it > 0 }?.let { Text("Checked ${age(it)}", color = palette.muted) }
        site.expires?.let {
            val days = floor((it - slate.link.pcNow()) / 86_400_000.0).toLong()
            Text(if (days < 0) "The certificate has expired" else "The certificate ends in $days days", color = if (days < 14) palette.danger else palette.muted)
        }
        Heading("Response times")
        History(site.history.orEmpty(), Modifier.fillMaxWidth().height(80.dp))
        Text(if (site.alerts) "You are told when it goes down" else "Switch on the alert for this site on the PC to be told when it goes down", color = palette.muted, style = Type.small)
        TextButton("Check now", Modifier.fillMaxWidth(), "refresh") { slate.act("websites.check") }
        TextButton("Open on the PC", Modifier.fillMaxWidth(), "monitor") { slate.act("websites.open") { put("id", id) } }
    }
}

class PushedSheet(private val tileId: String) : Sheet("Pushed value") {
    override val topics = listOf("pushed")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val pushed by slate.link.topics.web.pushed.value.collectAsStateWithLifecycle()
        val board by slate.store.board.collectAsStateWithLifecycle()
        val key = board.pages.firstNotNullOfOrNull { page -> page.tiles.firstOrNull { it.id == tileId } }?.options?.get(PUSH_KEY.key).orEmpty()
        val entry = pushed?.get(key)
        if (entry != null) {
            PushedFace(entry, pushedLook(entry, "auto"), Modifier.fillMaxWidth().height(200.dp))
            Line("Sent ${age(entry.at)}", style = Type.small, color = palette.muted)
            HoldButton("Hold to remove $key", Modifier.fillMaxWidth(), "trash") { slate.act("pushed.remove") { put("key", key) } }
        }
        Heading("Keys sent by your scripts")
        val keys = pushed?.keys.orEmpty()
        if (keys.isEmpty()) Text("Nothing has been sent yet. See Scripts in Slate on the PC", color = palette.muted)
        keys.forEach { name ->
            Choice(name, name == key, Modifier.fillMaxWidth(), pushed?.get(name)?.let(::pushedText)) {
                slate.store.changeTile(tileId) { it.with(PUSH_KEY, name) }
            }
        }
    }
}

class InboxSheet : Sheet("Messages") {
    override val topics = listOf("inbox")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val inbox by slate.link.topics.web.inbox.value.collectAsStateWithLifecycle()
        val messages = inbox?.messages.orEmpty()
        if (messages.isEmpty()) return Text("No messages", color = palette.muted)
        HoldButton("Hold to clear all", Modifier.fillMaxWidth(), "trash") { slate.act("inbox.clear") }
        messages.forEach { message ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    if (message.title.isNotEmpty()) Text(message.title, color = if (message.level == "error") palette.danger else palette.ink, style = Type.strong)
                    if (message.text.isNotEmpty()) Text(message.text, color = palette.ink, style = Type.small)
                    Line(age(message.at), style = Type.label, color = palette.faint)
                }
                GlyphButton("close", "Remove") { slate.act("inbox.remove") { put("id", message.id) } }
            }
        }
    }
}
