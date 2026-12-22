package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable

@Serializable
data class Monitors(val running: Boolean = false)
