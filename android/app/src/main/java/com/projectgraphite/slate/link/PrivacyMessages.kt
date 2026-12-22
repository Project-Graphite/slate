package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable

@Serializable
data class Privacy(val mic: List<String> = emptyList(), val camera: List<String>? = null, val muted: Boolean? = null) {
    fun listening(quiet: List<String>) = mic - quiet.toSet()

    fun heard(quiet: List<String>) = muted != true && listening(quiet).isNotEmpty()
}
