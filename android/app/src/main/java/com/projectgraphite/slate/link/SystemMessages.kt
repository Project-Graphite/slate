package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable

@Serializable
data class Core(val load: Int = 0, val mhz: Int = 0)

@Serializable
data class Cores(val base: Int = 0, val cores: List<Core> = emptyList())

@Serializable
data class Vram(val total: Double = 0.0, val used: Double = 0.0)

@Serializable
data class GpuProgram(val name: String, val mb: Long = 0, val load: Int = 0)

@Serializable
data class Card(
    val name: String = "GPU",
    val asleep: Boolean = false,
    val load: Int? = null,
    val temp: Int? = null,
    val watts: Int? = null,
    val fan: Int? = null,
    val rpm: Int? = null,
    val mhz: Int? = null,
    val used: Double? = null,
    val total: Double? = null,
)

@Serializable
data class Graphics(
    val name: String = "GPU",
    val clock: Int? = null,
    val clockMax: Int? = null,
    val memoryClock: Int? = null,
    val memoryClockMax: Int? = null,
    val fans: List<Int> = emptyList(),
    val watts: Int? = null,
    val limit: Int? = null,
    val encoder: Int? = null,
    val decoder: Int? = null,
    val encoding: Int? = null,
    val fps: Int? = null,
    val vram: Vram? = null,
    val processes: List<GpuProgram> = emptyList(),
    val rpm: Int? = null,
    val cards: List<Card> = emptyList(),
)

@Serializable
data class Memory(
    val used: Double = 0.0,
    val total: Double = 0.0,
    val committed: Double = 0.0,
    val limit: Double = 0.0,
    val peak: Double = 0.0,
    val cached: Double = 0.0,
    val paged: Double = 0.0,
    val nonpaged: Double = 0.0,
)

@Serializable
data class Adapter(
    val name: String,
    val device: String = "",
    val up: Boolean = false,
    val link: Long = 0,
    val down: Long? = null,
    val sent: Long? = null,
    val todayDown: Long? = null,
    val todayUp: Long? = null,
)

@Serializable
data class Connections(val name: String, val count: Int)

@Serializable
data class Adapters(val adapters: List<Adapter> = emptyList(), val apps: List<Connections> = emptyList())

@Serializable
data class DiskHealth(
    val index: Int,
    val name: String = "Disk",
    val letters: List<String> = emptyList(),
    val temp: Int? = null,
    val spare: Int? = null,
    val wear: Int? = null,
    val written: Double? = null,
    val hours: Long? = null,
    val healthy: Boolean? = null,
    val problem: String? = null,
)

@Serializable
data class Health(val disks: List<DiskHealth> = emptyList())

@Serializable
data class StartupApp(val id: String, val name: String, val command: String = "", val on: Boolean = false, val locked: Boolean = false)

@Serializable
data class Machine(
    val booted: Long = 0,
    val installed: Long? = null,
    val windows: String = "Windows",
    val build: String = "",
    val restart: String? = null,
)

@Serializable
data class ProcessInfo(
    val title: String? = null,
    val path: String? = null,
    val priority: String? = null,
    val efficiency: Boolean? = null,
    val started: Long = 0,
    val parent: String? = null,
    val count: Int = 1,
    val threads: Long = 0,
    val handles: Long = 0,
)
