package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.ModListed
import kotlinx.coroutines.launch
import kotlinx.serialization.json.put

class ModsSheet : Sheet("Mods") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val scope = rememberCoroutineScope()
        var mods by remember { mutableStateOf(emptyList<ModListed>()) }
        LaunchedEffect(Unit) { mods = slate.ask("mods.list") }
        Line("Accounts are set up in Slate on the PC, under Mods", style = Type.small, color = palette.muted)
        if (mods.isEmpty()) Text("Waiting for the PC.", color = palette.muted)
        mods.groupBy { it.group }.forEach { (group, all) ->
            Heading(group)
            all.forEach { one ->
                ModRow(one) { on ->
                    scope.launch {
                        mods = slate.ask<ModListed>("mods.turn") {
                            put("id", one.id)
                            put("on", on)
                        }.ifEmpty { mods }
                    }
                }
            }
        }
    }
}

@Composable
private fun ModRow(one: ModListed, turn: (Boolean) -> Unit) {
    val palette = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clip(ControlShape).background(palette.raised)
            .toggleable(one.on, role = Role.Switch, onValueChange = turn)
            .padding(horizontal = 14.dp, vertical = 8.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Line(one.name, style = Type.label)
            Text(one.words, color = if (one.state == "trouble") palette.danger else palette.muted, style = Type.small)
        }
        Box(Modifier.size(40.dp, 24.dp).clip(CircleShape).background(if (one.on) palette.accent else palette.surface).padding(3.dp), if (one.on) Alignment.CenterEnd else Alignment.CenterStart) {
            Box(Modifier.size(18.dp).clip(CircleShape).background(if (one.on) palette.onInk else palette.muted))
        }
    }
}
