package com.projectgraphite.slate.widgets

import android.media.RingtoneManager
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.ui.InboxSheet
import com.projectgraphite.slate.ui.NewsSheet
import com.projectgraphite.slate.ui.WebsitesSheet
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive

val webKeys = listOf(
    Ready("Web", "News", "note", does("news.refresh"), sheet = NewsSheet(), topics = { listOf(web.news) }) {
        val news by link.topics.web.news.value.collectAsStateWithLifecycle()
        news?.let { known -> Face(note = if (known.setup) "${known.items.count { !it.read }} unread" else "Not set up") }
    },
    Ready("Web", "Websites", "link", does("websites.check"), sheet = WebsitesSheet(), topics = { listOf(web.websites) }) {
        val websites by link.topics.web.websites.value.collectAsStateWithLifecycle()
        websites?.let { known ->
            val down = known.sites.count { it.up == false }
            Face(on = down > 0, note = if (!known.setup) "Not set up" else if (down > 0) "$down down" else if (known.sites.all { it.up == true }) "All up" else "Checking")
        }
    },
    Ready("Web", "Clear messages", "bell", does("inbox.clear"), careful = true, sheet = InboxSheet(), topics = { listOf(web.inbox) }) {
        val inbox by link.topics.web.inbox.value.collectAsStateWithLifecycle()
        inbox?.let { Face(on = it.messages.isNotEmpty(), note = "${it.messages.size} messages") }
    },
)

@Composable
fun WebWidgets(tile: Tile, preferences: Preferences) = when (tile.kind) {
    Kind.STOCKS -> StocksWidget(tile)
    Kind.CRYPTO -> CryptoWidget(tile)
    Kind.RATES -> RatesWidget(tile)
    Kind.NEWS -> NewsWidget(tile)
    Kind.WEBSITES -> WebsitesWidget()
    Kind.PUSHED -> PushedWidget(tile)
    Kind.INBOX -> InboxWidget(tile)
    Kind.PICTURE -> PictureWidget(tile)
    else -> WebPageWidget(tile)
}

@Composable
fun WebEvents(pages: List<Page>, current: String, goTo: (String) -> Unit) {
    val slate = LocalSlate.current
    val context = LocalContext.current
    val known by rememberUpdatedState(pages)
    val here by rememberUpdatedState(current)
    LaunchedEffect(slate) {
        slate.link.calls.collect { call ->
            fun text(key: String) = call[key]?.jsonPrimitive?.contentOrNull.orEmpty()
            when (text("t")) {
                "page" -> pageFor(known, here, text("page"))?.let(goTo) ?: slate.notify("There is no page called ${text("page")}")
                "banner" -> {
                    slate.notify(listOf(text("title"), text("text")).filter(String::isNotEmpty).joinToString(". "))
                    if (call["sound"]?.jsonPrimitive?.booleanOrNull == true) {
                        RingtoneManager.getRingtone(context, RingtoneManager.getDefaultUri(RingtoneManager.TYPE_NOTIFICATION))?.play()
                    }
                }
            }
        }
    }
}
