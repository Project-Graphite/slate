package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable

@Serializable
data class Docker(val running: Boolean = false)

@Serializable
data class ContainerUse(val cpu: Double? = null, val mb: Long = 0)
