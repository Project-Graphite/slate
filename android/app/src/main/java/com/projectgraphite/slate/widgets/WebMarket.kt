package com.projectgraphite.slate.widgets

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items as items
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.COIN_SPAN
import com.projectgraphite.slate.board.MARKET_LINE
import com.projectgraphite.slate.board.RED_MARKS
import com.projectgraphite.slate.board.STOCK_LOOK
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.CoinSheet
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.RatesSheet
import com.projectgraphite.slate.ui.Sheet
import com.projectgraphite.slate.ui.StockSheet
import com.projectgraphite.slate.ui.Type

data class Priced(
    val id: String,
    val title: String,
    val detail: String,
    val price: String,
    val percent: Double?,
    val line: List<Double>,
    val base: Double? = null,
    val sheet: () -> Sheet,
)

@Composable
fun PricedList(tile: Tile, rows: List<Priced>) {
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val redOnRise = tile[RED_MARKS] == "up"
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth > 260.dp
        val detailed = maxWidth > 180.dp
        LazyColumn(Modifier.fillMaxSize()) {
            items(rows, { it.id }) { row ->
                val red = redFor(row.percent, redOnRise)
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(ControlShape).clickable { sheets.open(row.sheet()) },
                    Arrangement.spacedBy(10.dp),
                    Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f)) {
                        Line(row.title, style = Type.strong)
                        if (row.detail.isNotEmpty()) Line(row.detail, style = Type.small, color = palette.muted)
                    }
                    if (wide && tile.shows(MARKET_LINE)) Sparkline(row.line, red, Modifier.width(72.dp).height(28.dp), row.base)
                    Column(horizontalAlignment = Alignment.End) {
                        if (detailed) Line(row.price, style = Type.strong)
                        row.percent?.let { Line(percentText(it), style = Type.small, color = if (red) palette.danger else palette.muted) }
                    }
                }
            }
        }
    }
}

private const val SET_UP = "in Slate on the PC, under Connections"

@Composable
fun StocksWidget(tile: Tile) {
    val stocks by LocalSlate.current.link.topics.web.stocks.value.collectAsStateWithLifecycle()
    Card(title = "Stocks") {
        val known = stocks ?: return@Card Hint("Waiting for the PC")
        if (!known.setup) return@Card Hint("Add your stock codes $SET_UP")
        if (known.quotes.isEmpty()) return@Card Hint(known.why ?: "Reading the prices")
        val rows = known.quotes.map { quote ->
            Priced(quote.code, quote.name, if (quote.open) quote.code else "${quote.code}, closed", amount(quote.price), quote.percent, quote.line, quote.previous) { StockSheet(quote.code, quote.name) }
        }
        val across = tile[STOCK_LOOK].toIntOrNull() ?: return@Card PricedList(tile, rows)
        PricedGrid(tile, rows, across)
    }
}

@Composable
private fun PricedGrid(tile: Tile, rows: List<Priced>, across: Int) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val redOnRise = tile[RED_MARKS] == "up"
    Box(Modifier.fillMaxSize()) {
        LazyVerticalGrid(GridCells.Fixed(across), Modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            items(rows, { it.id }) { row ->
                val red = redFor(row.percent, redOnRise)
                Column(Modifier.clip(ControlShape).clickable { sheets.open(row.sheet()) }) {
                    Line(row.title, style = Type.small, color = palette.muted)
                    Line(listOfNotNull(row.price, row.percent?.let(::percentText)).joinToString(" "), style = Type.strong, color = if (red) palette.danger else palette.ink)
                    Sparkline(row.line, red, Modifier.fillMaxWidth().height(36.dp), row.base)
                }
            }
        }
        GlyphButton("refresh", "Refresh the prices", Modifier.align(Alignment.BottomEnd)) { slate.act("stocks.refresh") }
    }
}

@Composable
fun CryptoWidget(tile: Tile) {
    val crypto by LocalSlate.current.link.topics.web.crypto.value.collectAsStateWithLifecycle()
    Card(title = "Crypto") {
        val known = crypto ?: return@Card Hint("Waiting for the PC")
        if (!known.setup) return@Card Hint("Add your coins $SET_UP")
        if (known.coins.isEmpty()) return@Card Hint(known.why ?: "Reading the prices")
        PricedList(
            tile,
            known.coins.map { coin ->
                Priced(coin.id, coin.symbol, coin.name, coin.price?.let { "${amount(it)} ${known.currency}" } ?: "-", coin.percent, if (tile[COIN_SPAN] == "week") coin.week else coin.day) { CoinSheet(coin.id, coin.name) }
            },
        )
    }
}

@Composable
fun RatesWidget(tile: Tile) {
    val rates by LocalSlate.current.link.topics.web.rates.value.collectAsStateWithLifecycle()
    Card(title = rates?.base?.takeIf { it.isNotEmpty() }?.let { "1 $it" } ?: "Exchange rates", detail = RatesSheet()) {
        val known = rates ?: return@Card Hint("Waiting for the PC")
        if (!known.setup) return@Card Hint("Add your currencies $SET_UP")
        if (known.rows.isEmpty()) return@Card Hint(known.why ?: "Reading the rates")
        PricedList(tile, known.rows.map { rate -> Priced(rate.code, rate.code, rate.date, amount(rate.rate), rate.percent, rate.line) { RatesSheet() } })
    }
}
