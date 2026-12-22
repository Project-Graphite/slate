package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable

@Serializable
data class OpenWindows(val running: Boolean = false)
