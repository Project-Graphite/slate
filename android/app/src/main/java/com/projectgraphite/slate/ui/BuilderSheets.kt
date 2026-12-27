package com.projectgraphite.slate.ui

import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.APP_ICON
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Step
import com.projectgraphite.slate.tools.attempt
import com.projectgraphite.slate.tools.words
import com.projectgraphite.slate.widgets.KeyButton
import com.projectgraphite.slate.widgets.KeyWords
import com.projectgraphite.slate.widgets.columnsFor
import kotlinx.coroutines.launch

private enum class Pick(val title: String) { ACTION("Action"), APP("App"), HOTKEY("Hotkey"), TEXT("Text"), LINK("Web link"), PAGE("Page") }

class ActionSheet(private val onPick: (String, String, KeyAction) -> Unit) : Sheet("Choose an action", scrolls = false) {
    private var type by mutableStateOf(Pick.ACTION)
    private var written by mutableStateOf("")
    override val unsaved get() = written.isNotEmpty()

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val board = slate.store.board.value
        val choose = { label: String, icon: String, action: KeyAction ->
            onPick(label, icon, action)
            sheets.back()
        }
        Options(Pick.entries, type, { it.title }) {
            type = it
            written = ""
        }
        when (type) {
            Pick.ACTION -> ActionPicker(null) { choose(it.label, it.icon, it.action) }
            Pick.APP -> AppPicker(null) { choose(it.name, APP_ICON, KeyAction.App(it.id)) }
            Pick.HOTKEY -> {
                HotkeyPicker(written) { written = it }
                TextButton("Use it", Modifier.fillMaxWidth(), strong = true, enabled = written.isNotEmpty()) { choose(written, "keyboard", KeyAction.Hotkey(written)) }
            }
            Pick.TEXT -> Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(10.dp)) {
                TextBox(written, "Text to type", lines = 6) { written = it }
                TextButton("Use it", Modifier.fillMaxWidth(), strong = true, enabled = written.isNotEmpty()) { choose(written.take(16), "edit", KeyAction.Text(written)) }
            }
            Pick.LINK -> {
                TextBox(written, "A web address, or several with one on each line", lines = 4) { written = it }
                TextButton("Use it", Modifier.fillMaxWidth(), strong = true, enabled = written.isNotEmpty()) { choose(written, "link", KeyAction.Link(written)) }
            }
            Pick.PAGE -> Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(10.dp)) {
                board.pages.forEach { page -> Choice(page.name, null, Modifier.fillMaxWidth()) { choose(page.name, board.glyph(page), KeyAction.Page(page.id)) } }
            }
        }
    }
}

@Composable
fun BuildPicker(chosen: KeyAction?, onBuild: (String, String, KeyAction) -> Unit) {
    val sheets = LocalSheets.current
    val kinds = listOf(
        Triple("Several steps", "repeat", chosen as? KeyAction.Steps ?: KeyAction.Steps(emptyList())),
        Triple("On and off", "shuffle", chosen as? KeyAction.Toggle ?: KeyAction.Toggle(KeyAction.System("lock"), KeyAction.System("lock"))),
        Triple("Hold down", "mic", chosen as? KeyAction.Hold ?: KeyAction.Hold("")),
        Triple("Folder", "folder", chosen as? KeyAction.Folder ?: KeyAction.Folder(emptyList())),
        Triple("Type text", "edit", chosen as? KeyAction.Text ?: KeyAction.Text("")),
    )
    Options(kinds, kinds.firstOrNull { chosen != null && it.third::class == chosen::class }, { it?.first.orEmpty() }) { if (it != null) onBuild(it.first, it.second, it.third) }
    when (chosen) {
        is KeyAction.Steps -> StepsEditor(chosen.steps) { onBuild("Several steps", "repeat", KeyAction.Steps(it)) }
        is KeyAction.Toggle -> {
            Heading("First tap")
            TextButton(chosen.on.words(), Modifier.fillMaxWidth()) { sheets.open(ActionSheet { _, _, action -> onBuild("On and off", "shuffle", chosen.copy(on = action)) }) }
            Heading("Next tap")
            TextButton(chosen.off.words(), Modifier.fillMaxWidth()) { sheets.open(ActionSheet { _, _, action -> onBuild("On and off", "shuffle", chosen.copy(off = action)) }) }
            Heading("Switches itself back")
            Options(listOf(0, 10, 30, 60, 300, 1_800, 3_600), chosen.back, { if (it == 0) "Never" else if (it < 60) "After $it s" else "After ${it / 60} min" }) { onBuild("On and off", "shuffle", chosen.copy(back = it)) }
        }
        is KeyAction.Hold -> {
            Heading("Held while your finger stays on the key")
            HotkeyPicker(chosen.keys) { onBuild("Push to talk", "mic", KeyAction.Hold(it)) }
        }
        is KeyAction.Folder -> FolderEditor(chosen.keys) { onBuild("Folder", "folder", KeyAction.Folder(it)) }
        is KeyAction.Text -> TextBox(chosen.text, "Text to type", lines = 5) { onBuild(it.take(16), "edit", KeyAction.Text(it)) }
        else -> Unit
    }
}

@Composable
private fun StepsEditor(steps: List<Step>, onChange: (List<Step>) -> Unit) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val goTo = LocalGoTo.current
    val scope = rememberCoroutineScope()
    steps.forEachIndexed { index, step ->
        Heading("Step ${index + 1}")
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
            TextButton(step.action.words(), Modifier.weight(1f)) {
                sheets.open(ActionSheet { _, _, action -> onChange(steps.mapIndexed { at, old -> if (at == index) old.copy(action = action) else old }) })
            }
            GlyphButton("play", "Test step ${index + 1}") {
                scope.launch { slate.attempt(step.action, goTo).let { failure -> slate.notify(failure ?: "Step ${index + 1} worked", failure == null) } }
            }
            GlyphButton("arrowUp", "Move step ${index + 1} earlier", enabled = index > 0) { onChange(steps.toMutableList().apply { add(index - 1, removeAt(index)) }) }
            GlyphButton("arrowDown", "Move step ${index + 1} later", enabled = index < steps.lastIndex) { onChange(steps.toMutableList().apply { add(index + 1, removeAt(index)) }) }
            GlyphButton("trash", "Remove step ${index + 1}") { onChange(steps.filterIndexed { at, _ -> at != index }) }
        }
        Text("Wait before it", color = LocalPalette.current.muted, style = Type.small)
        Options(listOf(0, 500, 1_000, 2_000, 5_000, 15_000), step.wait, { if (it == 0) "None" else if (it < 1_000) "½ s" else "${it / 1_000} s" }) { wait ->
            onChange(steps.mapIndexed { at, old -> if (at == index) old.copy(wait = wait) else old })
        }
    }
    TextButton("Add a step", Modifier.fillMaxWidth(), "plus") { sheets.open(ActionSheet { _, _, action -> onChange(steps + Step(action)) }) }
}

@Composable
private fun FolderEditor(keys: List<DeckKey>, onChange: (List<DeckKey>) -> Unit) {
    val sheets = LocalSheets.current
    KeyShelf(
        keys,
        { sheets.open(ActionSheet { label, icon, action -> onChange(keys + DeckKey(label = label, icon = icon, action = action)) }) },
        { from, to -> onChange(keys.shifted(from, to)) },
    ) { at -> sheets.open(FolderKeySheet(keys[at], { changed -> onChange(keys.toMutableList().apply { set(at, changed) }) }) { onChange(keys - keys[at]) }) }
}

private class FolderKeySheet(key: DeckKey, private val onChange: (DeckKey) -> Unit, private val onDelete: () -> Unit) : Sheet("Key in the folder") {
    private var draft by mutableStateOf(key)

    @Composable
    override fun ColumnScope.Content() {
        val sheets = LocalSheets.current
        val change = { changed: DeckKey ->
            draft = changed
            onChange(changed)
        }
        TextBox(draft.label, "Name", draft = false) { change(draft.copy(label = it)) }
        if (draft.icon != APP_ICON) IconPicker(draft.icon) { change(draft.copy(icon = it)) }
        HoldButton("Hold to delete", Modifier.fillMaxWidth(), "trash") {
            onDelete()
            sheets.back()
        }
    }
}

class FolderSheet(private val keys: List<DeckKey>) : Sheet("Folder", wide = true) {
    @Composable
    override fun ColumnScope.Content() {
        if (keys.isEmpty()) Text("This folder has no keys yet. Edit the key to add some.", color = LocalPalette.current.muted)
        val columns = columnsFor(keys.size.coerceAtLeast(1), 700f, 400f).coerceIn(2, 5)
        keys.chunked(columns).forEach { row ->
            Row(Modifier.fillMaxWidth().height(104.dp), Arrangement.spacedBy(10.dp)) {
                row.forEach { KeyButton(it, KeyWords.FULL, colour = false, icon = 30.dp, modifier = Modifier.weight(1f)) }
                repeat(columns - row.size) { Box(Modifier.weight(1f)) }
            }
        }
    }
}
