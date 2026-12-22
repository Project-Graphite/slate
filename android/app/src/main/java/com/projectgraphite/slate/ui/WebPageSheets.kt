package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.PAGE_ADDRESS
import com.projectgraphite.slate.board.PAGE_FOLDER
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.with
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.OwnWidget
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.fullAddress
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.put

class WebPageSheet(private val tileId: String) : Sheet("Web page") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val tile = board.pages.firstNotNullOfOrNull { page -> page.tiles.firstOrNull { it.id == tileId } } ?: return
        var why by remember { mutableStateOf<String?>(null) }
        val widgets by produceState<List<OwnWidget>?>(null) {
            value = try {
                wire.decodeFromJsonElement(ListSerializer(OwnWidget.serializer()), slate.link.act("webpage.widgets"))
            } catch (error: ActionFailed) {
                why = error.message
                null
            }
        }
        val folder = tile[PAGE_FOLDER].trim()
        val address = tile[PAGE_ADDRESS]
        Heading("Address")
        TextBox(address, "https://example.com") { typed -> slate.store.changeTile(tileId) { it.with(PAGE_ADDRESS, typed) } }
        if (folder.isEmpty() && address.isNotBlank()) TextButton("Open on the PC", Modifier.fillMaxWidth(), "monitor") {
            slate.act("link") { put("url", fullAddress(address)) }
        }
        Heading("Your own widgets")
        val known = widgets ?: return Text(why ?: "Asking the PC", color = palette.muted)
        if (known.isEmpty()) Text("Make one in Slate on the PC, under Scripts", color = palette.muted)
        if (folder.isNotEmpty()) Choice("Use the address instead", false, Modifier.fillMaxWidth()) { slate.store.changeTile(tileId) { it.with(PAGE_FOLDER, "") } }
        known.forEach { widget ->
            Choice(widget.name, widget.folder == folder, Modifier.fillMaxWidth(), widget.why) { slate.store.changeTile(tileId) { it.with(PAGE_FOLDER, widget.folder) } }
        }
        known.firstOrNull { it.folder == folder }?.options?.forEach { option ->
            val key = "w.${option.key}"
            val value = tile.options[key] ?: option.default
            val save = { chosen: String -> slate.store.changeTile(tileId) { it.copy(options = it.options + (key to chosen)) } }
            Heading(option.title)
            if (option.choices.isEmpty()) TextBox(value, option.default) { save(it) }
            else Options(option.choices, value, { it }) { save(it) }
        }
    }
}
