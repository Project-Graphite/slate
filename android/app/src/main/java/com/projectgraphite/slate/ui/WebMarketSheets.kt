package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.StockChart
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.Sparkline
import com.projectgraphite.slate.widgets.amount
import com.projectgraphite.slate.widgets.converted
import com.projectgraphite.slate.widgets.percentText
import kotlinx.serialization.json.put

@Composable
private fun Fact(name: String, value: String) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
    Line(name, Modifier.weight(1f), color = LocalPalette.current.muted)
    Line(value, style = Type.strong)
}

class StockSheet(private val code: String, name: String) : Sheet(name, wide = true) {
    override val topics = listOf("stocks")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val stocks by slate.link.topics.web.stocks.value.collectAsStateWithLifecycle()
        val quote = stocks?.quotes?.firstOrNull { it.code == code }
        var span by remember { mutableIntStateOf(30) }
        var why by remember { mutableStateOf<String?>(null) }
        val chart by produceState<StockChart?>(null, span) {
            value = null
            why = null
            value = try {
                wire.decodeFromJsonElement(StockChart.serializer(), slate.link.act("stocks.chart") {
                    put("code", code)
                    put("span", span)
                })
            } catch (error: ActionFailed) {
                why = error.message
                null
            }
        }
        if (quote != null) {
            Figure(amount(quote.price), Modifier.fillMaxWidth().height(64.dp))
            Fact("Change", "${amount(quote.change)} (${percentText(quote.percent)})")
            Fact("Previous close", amount(quote.previous))
            Fact("Market", if (quote.open) "Open" else "Closed")
            Fact("As of", quote.time)
            Heading("Today")
            Sparkline(quote.line, quote.change < 0, Modifier.fillMaxWidth().height(100.dp), quote.previous)
        }
        Heading("History")
        Options(listOf(30, 90, 250), span, { "$it days" }) { span = it }
        chart?.let {
            Sparkline(it.points, it.points.last() < it.points.first(), Modifier.fillMaxWidth().height(160.dp))
            Fact(it.from, amount(it.points.first()))
            Fact(it.to, amount(it.points.last()))
        } ?: Text(why ?: "Reading the history", color = palette.muted)
    }
}

class CoinSheet(private val id: String, name: String) : Sheet(name, wide = true) {
    override val topics = listOf("crypto")

    @Composable
    override fun ColumnScope.Content() {
        val crypto by LocalSlate.current.link.topics.web.crypto.value.collectAsStateWithLifecycle()
        val coin = crypto?.coins?.firstOrNull { it.id == id } ?: return Text("Waiting for the PC", color = LocalPalette.current.muted)
        coin.price?.let { Figure(amount(it), Modifier.fillMaxWidth().height(64.dp), crypto?.currency.orEmpty()) }
        coin.percent?.let { Fact("Last 24 hours", percentText(it)) }
        Heading("Last day")
        Sparkline(coin.day, (coin.percent ?: 0.0) < 0, Modifier.fillMaxWidth().height(100.dp))
        Heading("Last week")
        Sparkline(coin.week, coin.week.size > 1 && coin.week.last() < coin.week.first(), Modifier.fillMaxWidth().height(140.dp))
    }
}

class RatesSheet : Sheet("Exchange rates", wide = true) {
    override val topics = listOf("rates")

    @Composable
    override fun ColumnScope.Content() {
        val palette = LocalPalette.current
        val rates by LocalSlate.current.link.topics.web.rates.value.collectAsStateWithLifecycle()
        val known = rates?.takeIf { it.setup } ?: return Text("Add your currencies in Slate on the PC, under Connections", color = palette.muted)
        val all = linkedMapOf(known.base to 1.0).apply { known.rows.forEach { put(it.code, it.rate) } }
        var typed by remember { mutableStateOf("1") }
        var from by remember { mutableStateOf(known.base) }
        Heading("Convert")
        TextBox(typed, "Amount", keyboard = KeyboardType.Decimal) { typed = it }
        Options(all.keys.toList(), from, { it }) { from = it }
        val value = typed.replace(',', '.').toDoubleOrNull()
        val rate = all[from]
        if (value != null && rate != null) all.filterKeys { it != from }.forEach { (code, to) -> Fact(code, amount(converted(value, rate, to))) }
        known.rows.forEach { row ->
            Heading("${row.code} for 1 ${known.base}")
            Fact(row.source, row.date)
            Sparkline(row.line, (row.percent ?: 0.0) < 0, Modifier.fillMaxWidth().height(72.dp))
        }
        (known.missing + listOfNotNull(known.why)).forEach { Text(it, color = palette.muted, style = Type.small) }
    }
}
