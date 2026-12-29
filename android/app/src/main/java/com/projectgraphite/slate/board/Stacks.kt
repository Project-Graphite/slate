package com.projectgraphite.slate.board

import androidx.compose.runtime.mutableStateMapOf

val shownInStacks = mutableStateMapOf<String, String>()
private val mattered = HashMap<String, String>()
private val turnedByHand = HashSet<String>()

fun Tile.turnTo(child: Tile) {
    shownInStacks[id] = child.id
    turnedByHand += id
}

fun Tile.turnToWhatMatters(child: Tile?) {
    if (mattered[id] == child?.id) return
    if (child != null) {
        mattered[id] = child.id
        shownInStacks[id] = child.id
    } else {
        mattered -= id
        if (id !in turnedByHand) shownInStacks -= id
    }
    turnedByHand -= id
}

fun Tile.visible() = if (kind != Kind.STACK) this else stack.firstOrNull { it.id == shownInStacks[id] } ?: stack.firstOrNull() ?: this

fun Tile.filled() = if (kind != Kind.IN_USE) listOf(this) else shownInUse[id].orEmpty() + this
