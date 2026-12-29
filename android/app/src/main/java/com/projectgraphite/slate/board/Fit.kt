package com.projectgraphite.slate.board

private const val FLOW_CELL_WIDTH = 72f
private const val FLOW_CELL_HEIGHT = 76f
private const val SQUEEZED_CELL_WIDTH = 52f
private const val SQUEEZED_CELL_HEIGHT = 48f

data class ScreenSize(val name: String, val width: Int, val height: Int)

val screenSizes = listOf(
    ScreenSize("Small phone", 320, 640),
    ScreenSize("Phone", 392, 850),
    ScreenSize("Phone sideways", 850, 392),
    ScreenSize("Foldable, open", 882, 1104),
    ScreenSize("Small tablet", 960, 600),
    ScreenSize("Tablet", 1333, 800),
    ScreenSize("Tablet upright", 800, 1333),
)

data class Placed(val tile: Tile, val x: Int, val y: Int, val w: Int, val h: Int)

data class Arrangement(val columns: Int, val rows: Int, val tiles: List<Placed>)

fun Page.columnsFor(width: Float, height: Float): Int {
    val wide = width > height
    val tall = columns < rows
    if (wide != tall && width / columns >= SQUEEZED_CELL_WIDTH && height / rows >= SQUEEZED_CELL_HEIGHT) return columns
    val most = when {
        !wide && !tall -> columns / 2
        wide && tall -> columns * 2
        else -> columns
    }
    return (width / FLOW_CELL_WIDTH).toInt().coerceIn(2, maxOf(2, most))
}

fun Page.rowHeight(arranged: Arrangement, height: Float, gap: Float): Float {
    val own = arranged.columns == columns && height / rows >= SQUEEZED_CELL_HEIGHT
    return maxOf((height + gap) / arranged.rows, if (own) 0f else FLOW_CELL_HEIGHT)
}

fun Page.arrange(columns: Int): Arrangement {
    if (columns == this.columns) return Arrangement(columns, rows, tiles.map { Placed(it, it.x, it.y, it.w, it.h) })
    val set = fitted[columns].orEmpty().mapNotNull { spot -> tiles.firstOrNull { it.id == spot.id }?.let { Placed(it, spot.x, spot.y, spot.w, spot.h) } }
    val taken = set.flatMap { cells(it.x, it.y, it.w, it.h) }.toMutableSet()
    val placed = tiles.filter { tile -> set.none { it.tile.id == tile.id } }.sortedWith(compareBy(Tile::y, Tile::x)).map { tile ->
        val w = if (tile.w * 2 > columns) columns else maxOf(tile.w, tile.kind.minWidth.coerceAtMost(columns))
        val (x, y) = generateSequence(0) { it + 1 }.firstNotNullOf { y ->
            (0..columns - w).firstOrNull { x -> cells(x, y, w, tile.h).none(taken::contains) }?.let { it to y }
        }
        taken += cells(x, y, w, tile.h)
        Placed(tile, x, y, w, tile.h)
    }
    val rows = maxOf((set + placed).maxOfOrNull { it.y + it.h } ?: 0, this.rows)
    if (set.isNotEmpty()) return Arrangement(columns, rows, set + placed)
    val grown = placed.map { tile ->
        taken -= cells(tile.x, tile.y, tile.w, tile.h)
        val free = { w: Int, h: Int -> tile.x + w <= columns && tile.y + h <= rows && cells(tile.x, tile.y, w, h).none(taken::contains) }
        val w = generateSequence(tile.w) { it + 1 }.takeWhile { free(it, tile.h) }.last()
        val h = generateSequence(tile.h) { it + 1 }.takeWhile { free(w, it) }.last()
        taken += cells(tile.x, tile.y, w, h)
        tile.copy(w = w, h = h)
    }
    return Arrangement(columns, rows, grown)
}

data class Footprint(val columns: Int, val cellWidth: Float, val cellHeight: Float, val gap: Float) {
    fun wide(w: Int) = cellWidth * w.coerceAtMost(columns) - gap

    fun high(h: Int) = cellHeight * h - gap
}

fun Page.footprint(width: Float, height: Float, gap: Float): Footprint {
    val columns = columnsFor(width, height)
    return Footprint(columns, (width + gap) / columns, rowHeight(arrange(columns), height, gap), gap)
}

fun Page.fitted(columns: Int): Page {
    if (columns == this.columns) return this
    val arranged = arrange(columns)
    return copy(tiles = arranged.tiles.map { it.tile.copy(x = it.x, y = it.y, w = it.w, h = it.h) }, columns = arranged.columns, rows = arranged.rows, fitted = emptyMap())
}

fun Page.keep(edited: Page) = if (edited.columns == columns) edited else copy(
    fitted = fitted + (edited.columns to edited.tiles.map { Spot(it.id, it.x, it.y, it.w, it.h) }),
    tiles = tiles.filter { tile -> edited.tiles.any { it.id == tile.id } },
)

fun Page.duplicate(name: String): Page {
    val ids = tiles.associate { it.id to newId() }
    return copy(
        id = newId(),
        name = name,
        tiles = tiles.map { it.renewed().copy(id = ids.getValue(it.id)) },
        fitted = fitted.mapValues { (_, spots) -> spots.mapNotNull { spot -> ids[spot.id]?.let { spot.copy(id = it) } } },
    )
}

private fun cells(x: Int, y: Int, w: Int, h: Int) = (y until y + h).flatMap { row -> (x until x + w).map { it to row } }.toSet()
