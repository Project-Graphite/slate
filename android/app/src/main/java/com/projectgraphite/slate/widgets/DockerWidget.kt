package com.projectgraphite.slate.widgets

import androidx.compose.runtime.remember
import com.projectgraphite.slate.ui.expecting
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.DOCKER_PORTS
import com.projectgraphite.slate.board.DOCKER_STOPPED
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.Container
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ContainerSheet
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.DockerSheet
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type

val dockerKeys = listOf(
    Ready("PC", "Docker", "docker", does("docker.launch"), topics = { listOf(docker) }) {
        val docker by link.topics.docker.value.collectAsStateWithLifecycle()
        docker?.let { if (it.running) Face(on = true, note = it.summary()) else Face(note = if (it.installed) "Not running" else "Not installed") }
    },
)

@Composable
fun DockerWidget(tile: Tile) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val docker by slate.link.topics.docker.value.collectAsStateWithLifecycle()
    val known = docker
    Card(title = "Docker", detail = DockerSheet(), corner = known?.takeIf { it.running }?.let { { Line(it.summary(), style = Type.small, color = palette.muted) } }) {
        if (known == null) return@Card Hint("Waiting for the PC")
        if (!known.running) return@Card Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
            Text(known.why, color = palette.muted, style = Type.small, textAlign = TextAlign.Center, maxLines = 2)
            if (known.installed) {
                val (starting, expect) = expecting(false)
                TextButton(if (starting) "Starting Docker" else "Start Docker", icon = "power", enabled = !starting) { expect(true) { slate.perform("docker.launch") } }
            }
        }
        val stopped = tile.shows(DOCKER_STOPPED)
        val projects = remember(known.projects, stopped) { known.projects.map { it to it.containers.filter { container -> stopped || container.up || container.paused } }.filter { it.second.isNotEmpty() } }
        if (projects.isEmpty()) return@Card Hint(if (known.containers.isEmpty()) "No containers" else "Nothing is running")
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val wide = maxWidth > 300.dp
            LazyColumn(Modifier.fillMaxSize()) {
                projects.forEach { (project, containers) ->
                    item("project ${project.name}") { Line(project.title, Modifier.padding(top = 6.dp, bottom = 2.dp), Type.label, palette.muted) }
                    items(containers, { it.id }) { container ->
                        Row(
                            Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(ControlShape).clickable { sheets.open(ContainerSheet(container.id, container.name)) },
                            Arrangement.spacedBy(10.dp),
                            Alignment.CenterVertically,
                        ) {
                            StateDot(container)
                            Line(container.service ?: container.name, Modifier.weight(1f))
                            if (wide && tile.shows(DOCKER_PORTS) && container.webPorts.isNotEmpty()) Line(container.webPorts.take(2).joinToString(" ") { ":$it" }, style = Type.small, color = palette.muted)
                            if (wide || container.troubled) Line(stateText(container), style = Type.small, color = if (container.troubled) palette.danger else palette.muted)
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun StateDot(container: Container) {
    val palette = LocalPalette.current
    Box(Modifier.size(8.dp).clip(CircleShape).background(if (container.troubled) palette.danger else if (container.up) palette.accent else if (container.paused) palette.muted else palette.outline))
}

fun stateText(container: Container) = when {
    container.health == "unhealthy" -> "Unhealthy"
    container.health == "starting" -> "Starting"
    container.up -> "Running"
    else -> container.state.replaceFirstChar(Char::uppercase)
}
