package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.dismiss
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.Results
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.ModNotice
import com.projectgraphite.slate.link.ModView
import com.projectgraphite.slate.link.PressReply
import com.projectgraphite.slate.link.pressReply
import com.projectgraphite.slate.link.read
import com.projectgraphite.slate.widgets.ModButtons
import com.projectgraphite.slate.widgets.ViewContent
import com.projectgraphite.slate.widgets.ViewDraft
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.put

private const val SOONEST_AGAIN = 500L

suspend fun Slate.press(mod: String, with: JsonElement, text: String? = null, chosen: Map<String, List<String>> = emptyMap()): PressReply? {
    val results = store.board.value.preferences.results
    return did("$mod.press") {
        put("with", with)
        text?.let { put("text", it) }
        if (chosen.isNotEmpty()) put("chosen", JsonObject(chosen.mapValues { JsonArray(it.value.map(::JsonPrimitive)) }))
        put("pressed", true)
        if (results == Results.PC || results == Results.BOTH) put("tell", true)
    }?.let(::pressReply)?.also { reply -> reply.say?.let { notify(it, true) } }
}

class ViewSheet(private val mod: String, private val opened: JsonElement?, name: String, given: ModView? = null) : Sheet(name, wide = true, scrolls = false) {
    private var view by mutableStateOf(given)
    private var replaced = false
    private val draft = ViewDraft()
    override val title get() = view?.title ?: super.title

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val shown = LocalShown.current
        var tries by remember { mutableIntStateOf(0) }
        var failure by remember { mutableStateOf<String?>(null) }
        LaunchedEffect(shown, tries) {
            if (opened == null || !shown) return@LaunchedEffect
            if (replaced) {
                delay((view?.again ?: return@LaunchedEffect).coerceAtLeast(SOONEST_AGAIN))
                replaced = false
            }
            do {
                failure = try {
                    view = slate.link.act("$mod.open") { put("with", opened) }.read<ModView>()
                    null
                } catch (error: ActionFailed) {
                    error.message
                }
                val again = view?.again ?: break
                delay(again.coerceAtLeast(SOONEST_AGAIN))
            } while (true)
        }
        failure?.let {
            Text(it, color = palette.danger)
            TextButton("Try again", Modifier.fillMaxWidth(), "refresh") { tries++ }
        }
        val known = view ?: return run { if (failure == null) Text("Waiting for the PC", color = palette.muted) }
        ViewContent(mod, known, emptyMap(), draft, {
            view = it
            failure = null
            replaced = true
            tries++
        }, { if (sheets.stack.lastOrNull() === this@ViewSheet) sheets.back() }) {
            replaced = false
            tries++
        }
    }
}

class ConfirmSheet(private val question: String, private val label: String, private val danger: Boolean, private val run: () -> Unit) : Sheet(label) {
    @Composable
    override fun ColumnScope.Content() {
        val sheets = LocalSheets.current
        Text(question, style = Type.headline)
        TextButton(label, Modifier.fillMaxWidth(), strong = true, danger = danger) {
            sheets.back()
            run()
        }
        TextButton("Cancel", Modifier.fillMaxWidth(), onClick = sheets::back)
    }
}

@Composable
fun AskingBanner() {
    val slate = LocalSlate.current
    val asked by slate.link.topics.asking.value.collectAsStateWithLifecycle()
    val aside by slate.putAside.collectAsStateWithLifecycle()
    val notices = remember(asked) { asked?.notices.orEmpty() }
    val now = if (notices.all { it.until == null }) 0L else rememberTick(1_000)
    val waiting = notices.filter { it.name !in aside && (it.until == null || it.until > now) }
    val notice = waiting.firstOrNull() ?: return
    key(notice.name) {
        val putAway = { slate.putAside.update { it + notice.name } }
        SwipeToDismissBox(rememberSwipeToDismissBoxState(), {}, onDismiss = { putAway() }) {
            NoticeContent(notice, waiting.size, Modifier.semantics {
                dismiss {
                    putAway()
                    true
                }
            })
        }
    }
}

@Composable
private fun NoticeContent(notice: ModNotice, count: Int, modifier: Modifier) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    var busy by remember { mutableStateOf(false) }
    val open = { opened: JsonElement, name: String -> slate.sheets.open(ViewSheet(notice.mod, opened, name)) }
    val press = { with: JsonElement ->
        if (!busy) {
            busy = true
            slate.scope.launch {
                slate.press(notice.mod, with)?.view?.let { slate.sheets.open(ViewSheet(notice.mod, null, notice.title, it)) }
                busy = false
            }
        }
        Unit
    }
    val words = @Composable { room: Modifier ->
        Row(
            room.then(notice.open?.let { opened -> Modifier.clickable(onClickLabel = "Read more") { open(opened, notice.title) } } ?: Modifier),
            Arrangement.spacedBy(12.dp),
            Alignment.CenterVertically,
        ) {
            Glyph(notice.icon.ifEmpty { "sparkle" }, size = 24.dp)
            Column(Modifier.weight(1f)) {
                if (count > 1) Line("1 of $count", style = Type.small, color = palette.muted)
                Line(notice.title.take(300), style = Type.strong)
                if (notice.text.isNotEmpty()) Text(notice.text.take(300), color = palette.muted, style = Type.small, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
    }
    BoxWithConstraints(modifier.fillMaxWidth().background(palette.raised).padding(horizontal = 16.dp, vertical = 10.dp)) {
        if (maxWidth < 560.dp) Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            words(Modifier.fillMaxWidth())
            if (notice.buttons.isNotEmpty()) ModButtons(notice.buttons, open, Modifier.fillMaxWidth(), !busy, press)
        } else Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            words(Modifier.weight(1f))
            ModButtons(notice.buttons, open, Modifier.widthIn(max = 360.dp), !busy, press)
        }
    }
}
