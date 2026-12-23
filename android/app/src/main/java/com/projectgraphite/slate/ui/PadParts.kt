package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.CHANGES_NEED_THE_PC
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.Topic
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@Composable
fun <T : Any> pcData(topic: Topic<T>): T? = topic.value.collectAsStateWithLifecycle().value

@Composable
fun clocks() = pcData(LocalSlate.current.link.topics.pad.timers)

@Composable
fun habitsKept() = pcData(LocalSlate.current.link.topics.pad.habits)

@Composable
fun rememberPcNow(step: Long): Long {
    rememberTick(step)
    return LocalSlate.current.link.pcNow()
}

@Composable
fun <T : Any> expecting(real: T, of: Any? = null): Pair<T, (T, suspend () -> Boolean) -> Unit> {
    val scope = LocalSlate.current.scope
    var wanted by remember(of) { mutableStateOf<T?>(null) }
    LaunchedEffect(real, wanted) {
        if (wanted == null) return@LaunchedEffect
        if (wanted != real) delay(3_000)
        wanted = null
    }
    return (wanted ?: real) to { next: T, send: suspend () -> Boolean ->
        wanted = next
        scope.launch { if (!send() && wanted == next) wanted = null }
    }
}

@Composable
fun PcAway() {
    val state by LocalSlate.current.link.state.collectAsStateWithLifecycle()
    if (state !is LinkState.Connected) Line(CHANGES_NEED_THE_PC, style = Type.small, color = LocalPalette.current.muted)
}

@Composable
fun SavedText(value: String, label: String, modifier: Modifier = Modifier.fillMaxWidth(), lines: Int = 1, keyboard: KeyboardType = KeyboardType.Text, save: (String) -> Unit) {
    var typed by remember { mutableStateOf<String?>(null) }
    TextBox(typed ?: value, label, modifier, lines = lines, keyboard = keyboard, draft = false) { typed = it }
    val saving by rememberUpdatedState(save)
    var sent by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(typed) {
        val text = typed ?: return@LaunchedEffect
        delay(600)
        sent = text
        saving(text)
        delay(1_500)
        typed = null
    }
    DisposableEffect(Unit) { onDispose { typed?.takeIf { it != sent }?.let(saving) } }
}
