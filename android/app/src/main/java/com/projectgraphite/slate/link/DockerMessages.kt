package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable

@Serializable
data class Docker(val running: Boolean = false, val installed: Boolean = false, val why: String = "", val projects: List<ComposeProject> = emptyList()) {
    val containers get() = projects.flatMap { it.containers }

    fun summary() = containers.count { it.up }.let { up -> if (containers.isEmpty()) "No containers" else "$up of ${containers.size} running" }
}

@Serializable
data class ComposeProject(val name: String = "", val containers: List<Container> = emptyList()) {
    val title get() = name.ifEmpty { "Other containers" }
}

@Serializable
data class Container(
    val id: String,
    val name: String,
    val service: String? = null,
    val image: String = "",
    val state: String = "",
    val status: String = "",
    val health: String? = null,
    val ports: List<ContainerPort> = emptyList(),
) {
    val up get() = state == "running"
    val paused get() = state == "paused"
    val troubled get() = health == "unhealthy" || state == "restarting" || state == "dead"
    val webPorts get() = ports.filter { it.kind == "tcp" }.map { it.host }.distinct()
}

@Serializable
data class ContainerPort(val host: Int, val container: Int, val kind: String = "tcp")

@Serializable
data class ContainerUse(val cpu: Double? = null, val mb: Long = 0)

@Serializable
data class ContainerLogs(val name: String = "", val lines: List<String> = emptyList())
