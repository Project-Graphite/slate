package com.projectgraphite.slate.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.widgets.Reader
import com.projectgraphite.slate.widgets.WebReader
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put

class GuideSheet(private val game: String, name: String) : Sheet("Guides for $name", wide = true, scrolls = false) {
    private val reader = Reader()

    @Composable
    override fun RowScope.Actions() {
        if (reader.deeper) GlyphButton("back", "Previous page") { reader.view?.goBack() }
    }

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val address = asked("", game) { listOf(slate.link.act("game.guide") { put("game", game) }.jsonPrimitive.content) } ?: return
        BackHandler(reader.deeper) { reader.view?.goBack() }
        Box(Modifier.weight(1f).fillMaxWidth(), Alignment.Center) {
            WebReader(address.single(), reader, Modifier.fillMaxSize())
            if (reader.failed) Column(Modifier.fillMaxSize().cardSurface(LocalPalette.current.surface), Arrangement.spacedBy(12.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
                Text("The guides did not load.", color = LocalPalette.current.muted)
                TextButton("Try again", icon = "refresh", onClick = reader::again)
            } else if (!reader.loaded) Text("Loading", color = LocalPalette.current.muted)
        }
    }
}
