package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.ModListed
import com.projectgraphite.slate.tools.words
import kotlinx.coroutines.launch
import kotlinx.serialization.json.put

@Composable
fun ModsArea() = Scrolls(Modifier.fillMaxSize()) {
    val slate = LocalSlate.current
    val scope = rememberCoroutineScope()
    var turned by remember { mutableStateOf<List<ModListed>?>(null) }
    val listed = asked("No mods listed on the PC") { slate.listed<ModListed>("mods.list") }
    val mods = turned ?: listed ?: return@Scrolls
    mods.groupBy { it.group }.forEach { (group, all) ->
        Titled(group) {
            Tiles(all, 280.dp) { one, modifier ->
                Column(modifier, Arrangement.spacedBy(6.dp)) {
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
}
