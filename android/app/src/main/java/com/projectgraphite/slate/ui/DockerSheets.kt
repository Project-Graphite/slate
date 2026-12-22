package com.projectgraphite.slate.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.ComposeProject
import com.projectgraphite.slate.link.Container
import com.projectgraphite.slate.link.ContainerLogs
import com.projectgraphite.slate.link.ContainerUse
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.StateDot
import com.projectgraphite.slate.widgets.stateText
import kotlinx.serialization.json.put
import java.util.Locale

fun usageText(use: ContainerUse): String {
    val memory = if (use.mb < 1_024) "${use.mb} MB" else "%.1f GB".format(Locale.ROOT, use.mb / 1_024.0)
    return use.cpu?.let { "%.1f%%, %s".format(Locale.ROOT, it, memory) } ?: memory
}

class DockerSheet : Sheet("Docker", wide = true) {
    override fun topics(topics: Topics) = listOf(topics.docker, topics.dockerStats)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val docker by slate.link.topics.docker.value.collectAsStateWithLifecycle()
        val use by slate.link.topics.dockerStats.value.collectAsStateWithLifecycle()
        val known = docker ?: return Text("Waiting for the PC", color = LocalPalette.current.muted)
        if (!known.running) {
            Text(known.why, color = LocalPalette.current.muted)
            if (known.installed) TextButton("Start Docker Desktop", Modifier.fillMaxWidth(), "power") { slate.act("docker.launch") }
            return
        }
        if (known.containers.isEmpty()) Text("No containers", color = LocalPalette.current.muted)
        known.projects.forEach { project ->
            Heading("${project.title}, ${project.containers.count { it.up }} of ${project.containers.size} running")
            if (project.name.isNotEmpty()) ProjectButtons(project)
            project.containers.forEach { ContainerRow(it, use?.get(it.id)) }
        }
    }
}

@Composable
private fun ProjectButtons(project: ComposeProject) {
    val slate = LocalSlate.current
    val send = { act: String -> slate.act(act) { put("project", project.name) } }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        if (project.containers.any { !it.up }) TextButton("Start all", Modifier.weight(1f), "play") { send("docker.start") }
        if (project.containers.any { it.up }) {
            TextButton("Pause all", Modifier.weight(1f), "pause") { send("docker.pause") }
            HoldButton("Hold to restart", Modifier.weight(1f), "refresh") { send("docker.restart") }
        }
        if (project.containers.any { it.up || it.paused }) HoldButton("Hold to stop", Modifier.weight(1f), "power") { send("docker.stop") }
    }
}

@Composable
private fun ContainerRow(container: Container, use: ContainerUse?) {
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).clip(ControlShape).clickable { sheets.open(ContainerSheet(container.id, container.name)) }.padding(horizontal = 4.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        StateDot(container)
        Column(Modifier.weight(1f)) {
            Line(container.service ?: container.name)
            val ports = container.ports.joinToString(", ") { "${it.host} to ${it.container}" }
            Line(if (ports.isEmpty()) container.status else "${container.status}, $ports", style = Type.small, color = if (container.troubled) palette.danger else palette.muted)
        }
        if (use != null) Line(usageText(use), style = Type.label)
        Glyph("forward", tint = palette.faint)
    }
}

class ContainerSheet(private val id: String, name: String) : Sheet(name) {
    override fun topics(topics: Topics) = listOf(topics.docker, topics.dockerStats)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val docker by slate.link.topics.docker.value.collectAsStateWithLifecycle()
        val use by slate.link.topics.dockerStats.value.collectAsStateWithLifecycle()
        val container = docker?.containers?.firstOrNull { it.id == id }
            ?: return Text(docker?.why?.ifEmpty { null } ?: "This container is gone. It may have been recreated.", color = palette.muted)
        val send = { act: String -> slate.act(act) { put("container", id) } }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            StateDot(container)
            Line(stateText(container), Modifier.weight(1f), Type.headline, if (container.troubled) palette.danger else palette.ink)
            use?.get(id)?.let { Line(usageText(it), style = Type.strong) }
        }
        Text(container.status, color = palette.muted, style = Type.small)
        Text(container.image, color = palette.muted, style = Type.small)
        if (container.paused) TextButton("Resume", Modifier.fillMaxWidth(), "play") { send("docker.unpause") }
        else if (!container.up) TextButton("Start", Modifier.fillMaxWidth(), "play") { send("docker.start") }
        if (container.up) TextButton("Pause", Modifier.fillMaxWidth(), "pause") { send("docker.pause") }
        if (container.up || container.paused || container.state == "restarting") {
            HoldButton("Hold to restart", Modifier.fillMaxWidth(), "refresh") { send("docker.restart") }
            HoldButton("Hold to stop", Modifier.fillMaxWidth(), "power") { send("docker.stop") }
        }
        if (container.up && container.webPorts.isNotEmpty()) {
            Heading("Open on the PC")
            container.webPorts.forEach { port ->
                TextButton("localhost:$port", Modifier.fillMaxWidth(), "link") { slate.act("link") { put("url", "http://localhost:$port") } }
            }
        }
        Heading("Logs")
        TextButton("Last log lines", Modifier.fillMaxWidth(), "note") { sheets.open(LogsSheet(id, container.name)) }
    }
}

class LogsSheet(private val id: String, name: String) : Sheet("$name log", wide = true, scrolls = false) {
    @Composable
    override fun ColumnScope.Content() {
        val link = LocalSlate.current.link
        val palette = LocalPalette.current
        var asked by remember { mutableIntStateOf(0) }
        var lines by remember { mutableStateOf<List<String>?>(null) }
        var failed by remember { mutableStateOf<String?>(null) }
        val list = rememberLazyListState()
        LaunchedEffect(asked) {
            try {
                lines = wire.decodeFromJsonElement(ContainerLogs.serializer(), link.act("docker.logs") { put("container", id); put("lines", 200) }).lines
                failed = null
                list.scrollToItem(maxOf(lines.orEmpty().size - 1, 0))
            } catch (error: ActionFailed) {
                failed = error.message
            }
        }
        TextButton("Read again", Modifier.fillMaxWidth(), "refresh") { asked++ }
        failed?.let { Text(it, color = palette.danger) }
        val shown = lines ?: return if (failed == null) Text("Reading", color = palette.muted) else Unit
        if (shown.isEmpty()) Text("The log is empty", color = palette.muted)
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), list) {
            items(shown) { Text(it, style = Type.small.copy(fontFamily = FontFamily.Monospace)) }
        }
    }
}
