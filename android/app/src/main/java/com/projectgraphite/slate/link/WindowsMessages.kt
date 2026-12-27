package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable

@Serializable
data class OpenWindow(
    val id: Long,
    val title: String = "",
    val app: String = "",
    val entry: String? = null,
    val monitor: Int = 1,
    val minimised: Boolean = false,
    val maximised: Boolean = false,
    val front: Boolean = false,
    val top: Boolean = false,
) {
    fun about(screens: Int) = listOfNotNull(
        "In front".takeIf { front },
        if (minimised) "Minimised" else "Maximised".takeIf { maximised },
        "On top".takeIf { top },
        "Screen $monitor".takeIf { screens > 1 },
    ).joinToString(", ")
}

@Serializable
data class OpenWindows(val monitors: Int = 0, val windows: List<OpenWindow> = emptyList()) {
    val byApp get() = windows.groupBy { it.app }
    val front get() = windows.firstOrNull { it.front }

    fun alone(window: OpenWindow) = windows.count { it.app == window.app } == 1
}
