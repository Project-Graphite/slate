package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable

@Serializable
data class Clipboard(val running: Boolean = false)
