package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable

@Serializable
data class Capture(
    val by: String = "nvidia",
    val running: Boolean = false,
    val recording: Boolean = false,
    val since: Long? = null,
    val replay: Boolean = false,
    val seconds: Int = 0,
    val stats: Boolean = false,
)
