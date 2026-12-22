package com.projectgraphite.slate.link

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

const val SNIPPET_NAME = 60
const val SNIPPET_TEXT = 20_000

@Serializable
data class Snippet(val name: String, val text: String = "")

@Serializable
data class Clipboard(
    @SerialName("private") val hidden: Boolean = false,
    val text: String? = null,
    val length: Int = 0,
    val picture: Long? = null,
    val other: Boolean = false,
    val snippets: List<Snippet> = emptyList(),
) {
    val summary
        get() = when {
            hidden -> "Private, not shown"
            text != null -> firstLine(text).ifEmpty { "Blank text" }
            picture != null -> "A picture"
            other -> "Files or other data"
            else -> "Nothing copied"
        }

    val savable get() = text != null && length <= SNIPPET_TEXT
}

fun firstLine(text: String) = text.trimStart().substringBefore('\n').trimEnd().take(80)

fun fitsSnippet(text: String) = text.isNotEmpty() && text.codePointCount(0, text.length) <= SNIPPET_TEXT

fun fitsName(name: String) = name.trim().let { it.isNotEmpty() && it.codePointCount(0, it.length) <= SNIPPET_NAME }
