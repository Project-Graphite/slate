package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.board.Page

fun pageFor(pages: List<Page>, current: String, wanted: String): String? {
    val at = pages.indexOfFirst { it.id == current }.coerceAtLeast(0)
    return when (wanted.lowercase()) {
        "next" -> pages.getOrNull((at + 1) % pages.size.coerceAtLeast(1))?.id
        "prev" -> pages.getOrNull((at + pages.size - 1) % pages.size.coerceAtLeast(1))?.id
        else -> (pages.firstOrNull { it.name.equals(wanted, ignoreCase = true) } ?: pages.firstOrNull { it.id == wanted } ?: wanted.toIntOrNull()?.let { pages.getOrNull(it - 1) })?.id
    }
}
