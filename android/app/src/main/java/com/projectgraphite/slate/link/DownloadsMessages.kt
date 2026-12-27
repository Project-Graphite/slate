package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable

@Serializable
data class Download(
    val id: String,
    val name: String = "",
    val from: String = "",
    val stage: String = "downloading",
    val game: Boolean = false,
    val have: Long = 0,
    val full: Long = 0,
    val speed: Long? = null,
    val left: Long? = null,
    val why: String = "",
    val pauses: Boolean? = null,
    val opens: Boolean = false,
) {
    val moves get() = stage in setOf("downloading", "installing", "verifying", "preparing")
    val file get() = id.startsWith("file:")
    val fraction get() = if (full > 0) (have.toFloat() / full).coerceIn(0f, 1f) else null
}

@Serializable
data class Downloads(val pause: String? = null, val items: List<Download> = emptyList()) {
    val moving get() = items.filter(Download::moves)
}
