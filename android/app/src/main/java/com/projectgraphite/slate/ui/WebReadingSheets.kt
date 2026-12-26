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
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Article
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.NewsPicture
import com.projectgraphite.slate.widgets.age
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put

class NewsSheet : Sheet("News", wide = true) {
    override val topics = listOf("news")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val news by slate.link.topics.web.news.value.collectAsStateWithLifecycle()
        val known = news?.takeIf { it.setup } ?: return Text("Add a feed in Slate on the PC, under Mods", color = palette.muted)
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
        val read = article ?: return Text(why ?: "Waiting for the PC", color = palette.muted)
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
                        throw ActionFailed("This device has no browser")
                    }
                    "Opened on the device"
                }
            }
        }
        if (item?.picture == true) NewsPicture(id, Modifier.fillMaxWidth().height(240.dp).clip(ControlShape), ContentScale.Fit)
        read.paragraphs.forEach { Text(it, color = palette.ink, style = Type.body) }
        read.why?.let { Text(it, color = palette.muted, style = Type.small) }
        if (read.paragraphs.isEmpty()) Text("There is no text to show. Open the page instead", color = palette.muted)
    }
}
