package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.Watching
import com.projectgraphite.slate.widgets.BoardBar
import com.projectgraphite.slate.widgets.ModelRow
import com.projectgraphite.slate.widgets.ProfileRow
import com.projectgraphite.slate.widgets.ServerHeading

class ModelsSheet : Sheet("Local models", wide = true) {
    @Composable
    override fun ColumnScope.Content() {
        val link = LocalSlate.current.link
        Watching(3_000) { listOf(assistants.models) }
        val models by link.topics.assistants.models.value.collectAsStateWithLifecycle()
        val servers = models?.servers ?: return Text("Waiting for the PC.", color = LocalPalette.current.muted)
        if (servers.isEmpty()) Text("Add llama-swap, Ollama or LM Studio in Slate on the PC, under Connections.", color = LocalPalette.current.muted)
        servers.forEach { server ->
            ServerHeading(server, true)
            server.models.forEach { ModelRow(server, it) }
        }
    }
}

class HermesSheet : Sheet("Hermes", wide = true) {
    @Composable
    override fun ColumnScope.Content() {
        val link = LocalSlate.current.link
        val palette = LocalPalette.current
        Watching(10_000) { listOf(assistants.hermes) }
        val hermes by link.topics.assistants.hermes.value.collectAsStateWithLifecycle()
        val now = rememberTick(60_000)
        val known = hermes ?: return Text("Waiting for the PC.", color = palette.muted)
        if (!known.installed) return Text("Hermes was not found on the PC.", color = palette.muted)
        Text(if (known.gateway) "The gateway is running" else "The gateway is not running", style = Type.headline)
        if (known.profiles.isNotEmpty()) Heading("Profiles")
        known.profiles.forEach { ProfileRow(it, now) }
        known.boards.forEach { board ->
            BoardBar(board)
            board.tasks.filter { it.title != null }.forEach { task ->
                Line(task.title.orEmpty(), style = Type.small)
                Line(listOfNotNull(task.status.replace('_', ' ').replaceFirstChar(Char::uppercase), task.assignee).joinToString(", "), style = Type.small, color = palette.muted)
            }
        }
        if (!known.titles && known.boards.isNotEmpty()) Line("Task titles are hidden. Turn them on in Slate on the PC, under Connections", style = Type.small, color = palette.muted)
    }
}
