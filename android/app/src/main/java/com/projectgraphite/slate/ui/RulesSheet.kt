package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.link.OpenProgram
import com.projectgraphite.slate.tools.ANY_FULL_SCREEN
import com.projectgraphite.slate.tools.Rule
import com.projectgraphite.slate.tools.Shown
import com.projectgraphite.slate.tools.change
import com.projectgraphite.slate.tools.turn

@Composable
fun RuleDriver(board: Board, here: String, editing: Boolean, goTo: (String) -> Unit) {
    val front by LocalSlate.current.link.topics.front.value.collectAsStateWithLifecycle()
    var shown by remember { mutableStateOf<Shown?>(null) }
    val page by rememberUpdatedState(here)
    LaunchedEffect(front?.program, front?.full, board.tools.rules) {
        val app = front ?: return@LaunchedEffect
        if (editing || board.tools.rules.isEmpty()) return@LaunchedEffect
        val next = turn(board.tools.rules.filter { rule -> board.pages.any { it.id == rule.page } }, app.program, app.full, page, shown, board.tools.comeBack)
        shown = next.shown
        next.goTo?.let(goTo)
    }
}

class RulesSheet : Sheet("Pages that follow the PC") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val names = board.pages.associate { it.id to it.name }
        Text("When an app comes to the front on the PC, its page shows by itself.", color = LocalPalette.current.muted)
        board.tools.rules.forEach { rule ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Line(rule.title)
                    Line(names[rule.page] ?: "That page is gone", style = Type.small, color = LocalPalette.current.muted)
                }
                GlyphButton("trash", "Remove the rule for ${rule.title}") { slate.change { it.copy(rules = it.rules - rule) } }
            }
        }
        TextButton("Add an app", Modifier.fillMaxWidth(), "plus") { sheets.open(ProgramSheet()) }
        Heading("When that app is left")
        Options(listOf(true, false), board.tools.comeBack, { if (it) "Go back" else "Stay there" }) { back -> slate.change { it.copy(comeBack = back) } }
    }
}

private class ProgramSheet : Sheet("Which app") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val open by produceState<List<OpenProgram>?>(null) { value = slate.ask("front.list") }
        Choice("Any app in full screen", false, Modifier.fillMaxWidth(), "Most games") { sheets.open(PageChoiceSheet(ANY_FULL_SCREEN, "Any app in full screen")) }
        val found = open ?: return Line("Reading what is open on the PC", color = LocalPalette.current.muted)
        found.forEach { program ->
            Choice(program.title, false, Modifier.fillMaxWidth(), program.program) { sheets.open(PageChoiceSheet(program.program, program.title)) }
        }
    }
}

private class PageChoiceSheet(private val program: String, private val name: String) : Sheet("Show which page") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        board.pages.forEach { page ->
            Choice(page.name, false, Modifier.fillMaxWidth()) {
                slate.change { tools -> tools.copy(rules = tools.rules.filter { it.program != program } + Rule(program, name, page.id)) }
                sheets.back()
                sheets.back()
            }
        }
    }
}
