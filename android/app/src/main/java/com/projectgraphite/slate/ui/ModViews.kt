package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.Results
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.ModView
import com.projectgraphite.slate.link.PressReply
import com.projectgraphite.slate.link.pressReply
import com.projectgraphite.slate.link.read
import com.projectgraphite.slate.widgets.ViewContent
import com.projectgraphite.slate.widgets.ViewDraft
import kotlinx.coroutines.delay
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
