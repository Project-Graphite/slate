package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable

@Serializable
data class Network(
    val online: Boolean? = null,
    val link: NetworkLink? = null,
    val targets: List<PingTarget> = emptyList(),
    val wake: List<WakeDevice> = emptyList(),
)

@Serializable
data class NetworkLink(
    val kind: String,
    val name: String,
    val signal: Int? = null,
    val speed: Long = 0,
    val ip: String = "",
    val router: String? = null,
    val ms: Int? = null,
)

@Serializable
data class PingTarget(
    val name: String,
    val web: Boolean = false,
    val ms: Int? = null,
    val avg: Int? = null,
    val loss: Int? = null,
    val code: Int? = null,
    val history: List<Int?> = emptyList(),
)

@Serializable
data class WakeDevice(val name: String, val mac: String)
