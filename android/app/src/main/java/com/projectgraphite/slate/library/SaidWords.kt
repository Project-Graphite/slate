package com.projectgraphite.slate.library

import com.projectgraphite.slate.link.VoicePiece

data class SaidWord(val text: String, val wrote: VoicePiece? = null) {
    val heard get() = wrote?.heard
}

fun List<VoicePiece>.words(): List<SaidWord> {
    val words = mutableListOf<SaidWord>()
    var text = ""
    var wrote: VoicePiece? = null
    val close = {
        if (text.isNotEmpty()) words += SaidWord(text, wrote)
        text = ""
        wrote = null
    }
    forEach { piece ->
        if (piece.heard != null) {
            text += piece.text
            wrote = piece
        } else piece.text.forEach { if (it.isWhitespace()) close() else text += it }
    }
    close()
    return words
}

fun List<SaidWord>.heardIn(range: IntRange) = slice(range).joinToString(" ") { it.heard ?: it.text }.trim { !it.isLetterOrDigit() }

fun IntRange.touched(at: Int) = when {
    at !in this -> minOf(first, at)..maxOf(last, at)
    first == last -> this
    at == first -> first + 1..last
    at == last -> first..<last
    else -> at..at
}
