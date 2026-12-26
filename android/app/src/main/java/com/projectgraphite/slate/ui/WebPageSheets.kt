package com.projectgraphite.slate.ui

import com.projectgraphite.slate.board.get
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.PAGE_ADDRESS
import com.projectgraphite.slate.board.with
import com.projectgraphite.slate.widgets.fullAddress
import kotlinx.serialization.json.put

class WebPageSheet(private val tileId: String) : Sheet("Web page") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val tile = board.pages.firstNotNullOfOrNull { page -> page.tiles.firstOrNull { it.id == tileId } } ?: return
        val address = tile[PAGE_ADDRESS]
        Heading("Address")
        SavedText(address, "https://example.com", keyboard = KeyboardType.Uri) { typed -> slate.store.changeTile(tileId) { it.with(PAGE_ADDRESS, typed) } }
        if (address.isNotBlank()) TextButton("Open on the PC", Modifier.fillMaxWidth(), "monitor") {
            slate.act("link") { put("url", fullAddress(address)) }
        }
    }
}
