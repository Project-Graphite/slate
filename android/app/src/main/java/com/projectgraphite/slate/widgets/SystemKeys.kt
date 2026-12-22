package com.projectgraphite.slate.widgets

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Reading
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

private fun taskManager(about: String) = KeyAction.Do(
    "keys",
    buildJsonObject {
        put("keys", "ctrl+shift+esc")
        put("about", about)
    },
)

private fun reading(reading: Reading, icon: String, hot: Int? = null) = Ready("Readings", reading.title, icon, taskManager(reading.name), topics = { listOf(stats) }) {
    val stats by link.topics.stats.value.collectAsStateWithLifecycle()
    stats?.shown(reading)?.let { Face(on = hot != null && it.level >= hot, label = "${reading.title} ${it.text}") }
}

@Composable
private fun Slate.restartFace(): Face? {
    val machine by link.topics.machine.value.collectAsStateWithLifecycle()
    return machine?.let { Face(on = it.restart != null, label = if (it.restart != null) "Restart waiting" else "No restart waiting") }
}

val systemKeys = listOf(
    reading(Reading.CPU, "dashboard", 90),
    reading(Reading.CPU_TEMP, "sun", 85),
    reading(Reading.CPU_POWER, "bolt"),
    reading(Reading.FAN, "refresh"),
    reading(Reading.GPU, "monitor", 90),
    reading(Reading.GPU_TEMP, "sun", 80),
    reading(Reading.GPU_POWER, "bolt"),
    reading(Reading.VRAM, "image"),
    reading(Reading.RAM, "laptop"),
    reading(Reading.DISK, "folder", 90),
    reading(Reading.NETWORK, "download"),
    reading(Reading.UPTIME, "power"),
    Ready("Readings", "Waiting restart", "refresh", taskManager("restart"), topics = { listOf(machine) }) { restartFace() },
    Ready(
        "System",
        "Restart Explorer",
        "refresh",
        KeyAction.Do("process.restart", buildJsonObject { put("name", "explorer.exe") }),
        careful = true,
    ),
    Ready("System", "Open C:", "folder", KeyAction.Do("disk.open", buildJsonObject { put("drive", "C:") })),
)
