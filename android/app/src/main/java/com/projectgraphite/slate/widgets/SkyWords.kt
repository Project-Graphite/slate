package com.projectgraphite.slate.widgets

private val points = listOf("north", "north east", "east", "south east", "south", "south west", "west", "north west")

fun compass(degrees: Double) = "from the ${points[((degrees + 22.5) / 45).toInt() % 8]}"

fun airName(index: Int) = when {
    index <= 20 -> "good"
    index <= 40 -> "fair"
    index <= 60 -> "moderate"
    index <= 80 -> "poor"
    index <= 100 -> "very poor"
    else -> "extremely poor"
}
