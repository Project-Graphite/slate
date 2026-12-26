package com.projectgraphite.slate.board

import androidx.compose.runtime.mutableStateMapOf

val shownInStacks = mutableStateMapOf<String, String>()

fun Tile.visible() = if (kind != Kind.STACK) this else stack.firstOrNull { it.id == shownInStacks[id] } ?: stack.firstOrNull() ?: this

fun Tile.filled() = if (kind != Kind.IN_USE) listOf(this) else shownInUse[id].orEmpty() + this
