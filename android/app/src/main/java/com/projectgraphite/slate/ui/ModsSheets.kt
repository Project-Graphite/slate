package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.ModListed
import kotlinx.coroutines.launch
import kotlinx.serialization.json.put

class ModsSheet : Sheet("Mods") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val scope = rememberCoroutineScope()
        var turned by remember { mutableStateOf<List<ModListed>?>(null) }
        val listed = asked("No mods listed on the PC") { slate.listed<ModListed>("mods.list") }
        val mods = turned ?: listed ?: return
        mods.groupBy { it.group }.forEach { (group, all) ->
            Heading(group)
            all.forEach { one ->
                SwitchRow(one.name, one.words, one.on, Modifier.fillMaxWidth(), one.state == "trouble") { on ->
                    scope.launch {
                        turned = slate.ask<ModListed>("mods.turn") {
                            put("id", one.id)
                            put("on", on)
                        }.ifEmpty { mods }
                    }
                }
                if (one.on && one.state == "setup") TextButton("Set up ${one.name} on the PC", Modifier.fillMaxWidth()) { slate.act("mods.show") { put("id", one.id) } }
            }
        }
    }
}
