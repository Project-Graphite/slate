package com.projectgraphite.slate.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.Fix
import com.projectgraphite.slate.link.OffMod
import kotlinx.coroutines.launch
import kotlinx.serialization.json.put

fun onThePc(mod: String) = Fix("Set up on the PC", "mods.show", mod)

fun switchOn(mod: OffMod) = Fix("Switch on", "mods.on", mod.id)

@Composable
private fun rememberRepair(fix: Fix): (() -> Unit)? {
    val slate = LocalSlate.current
    var busy by remember(fix) { mutableStateOf(false) }
    return if (busy) null else ({
        busy = true
        slate.scope.launch {
            slate.perform(fix.act) { fix.id?.let { put("id", it) } }
            busy = false
        }
    })
}

@Composable
private fun FixButton(fix: Fix, modifier: Modifier = Modifier, strong: Boolean = false) {
    val repair = rememberRepair(fix)
    TextButton(fix.title, modifier, strong = strong, enabled = repair != null) { repair?.invoke() }
}

@Composable
private fun FixLine(why: String?, fix: Fix) {
    val repair = rememberRepair(fix)
    Row(
        Modifier.fillMaxSize().clip(ControlShape).clickable(enabled = repair != null, role = Role.Button, onClick = rememberPress { repair?.invoke() }),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        why?.let { Line(it, Modifier.weight(1f), Type.small, LocalPalette.current.muted) }
        Line(fix.title, style = Type.strong)
    }
}

@Composable
fun Mend(why: String, fix: Fix?) {
    if (fix == null) return Hint(why)
    BoxWithConstraints(Modifier.fillMaxSize(), Alignment.Center) {
        val words = @Composable { room: Modifier, align: TextAlign -> Text(why, room, LocalPalette.current.muted, Type.small, textAlign = align, maxLines = 3, overflow = TextOverflow.Ellipsis) }
        when {
            maxHeight < 48.dp -> FixLine(why.takeIf { maxWidth >= 260.dp }, fix)
            maxHeight >= 80.dp -> Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally) {
                words(Modifier.weight(1f, false), TextAlign.Center)
                FixButton(fix)
            }
            maxWidth >= 260.dp -> Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
                words(Modifier.weight(1f, false), TextAlign.Start)
                FixButton(fix)
            }
            else -> FixButton(fix)
        }
    }
}

@Composable
fun MendRow(why: String, fix: Fix?) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
    Text(why, Modifier.weight(1f), LocalPalette.current.muted, Type.small, maxLines = 3, overflow = TextOverflow.Ellipsis)
    fix?.let { FixButton(it) }
}

@Composable
fun Mending(why: String, fix: Fix?) = Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp)) {
    Text(why, color = LocalPalette.current.muted, style = Type.body)
    fix?.let { FixButton(it, Modifier.fillMaxWidth(), true) }
}
