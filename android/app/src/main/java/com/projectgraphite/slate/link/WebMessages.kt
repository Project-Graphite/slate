package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.JsonPrimitive

@Serializable
data class StockQuote(
    val code: String = "",
    val name: String = "",
    val price: Double = 0.0,
    val previous: Double = 0.0,
    val change: Double = 0.0,
    val percent: Double = 0.0,
    val time: String = "",
    val open: Boolean = false,
    val line: List<Double> = emptyList(),
)

@Serializable
data class Stocks(val setup: Boolean = false, val quotes: List<StockQuote> = emptyList(), val at: Long = 0, val why: String? = null)

@Serializable
data class StockChart(val from: String = "", val to: String = "", val points: List<Double> = emptyList())

@Serializable
data class Coin(
    val id: String = "",
    val symbol: String = "",
    val name: String = "",
    val price: Double? = null,
    val percent: Double? = null,
    val day: List<Double> = emptyList(),
    val week: List<Double> = emptyList(),
)

@Serializable
data class Crypto(val setup: Boolean = false, val currency: String = "", val coins: List<Coin> = emptyList(), val at: Long = 0, val why: String? = null)

@Serializable
data class Rate(
    val code: String = "",
    val rate: Double = 0.0,
    val percent: Double? = null,
    val date: String = "",
    val source: String = "",
    val line: List<Double> = emptyList(),
)

@Serializable
data class Rates(
    val setup: Boolean = false,
    val base: String = "",
    val rows: List<Rate> = emptyList(),
    val missing: List<String> = emptyList(),
    val why: String? = null,
)

@Serializable
data class NewsItem(
    val id: String = "",
    val source: String = "",
    val group: String = "",
    val kind: String = "",
    val title: String = "",
    val at: Long = 0,
    val meta: String = "",
    val picture: Boolean = false,
    val link: Boolean = false,
    val read: Boolean = false,
)

@Serializable
data class News(val setup: Boolean = false, val items: List<NewsItem> = emptyList(), val errors: List<String> = emptyList())

@Serializable
data class Article(
    val title: String = "",
    val source: String = "",
    val at: Long = 0,
    val meta: String = "",
    val paragraphs: List<String> = emptyList(),
    val why: String? = null,
)

@Serializable
data class Site(
    val id: String = "",
    val name: String = "",
    val up: Boolean? = null,
    val code: Int? = null,
    val ms: Long? = null,
    val why: String? = null,
    val expires: Long? = null,
    val since: Long? = null,
    val checked: Long? = null,
    val history: List<Long?>? = null,
    val alerts: Boolean = false,
)

@Serializable
data class Websites(val setup: Boolean = false, val sites: List<Site> = emptyList())

@Serializable
data class PushedRow(val label: String? = null, val value: JsonPrimitive? = null, val state: String? = null)

@Serializable
data class Pushed(
    val value: JsonPrimitive? = null,
    val title: String? = null,
    val unit: String = "",
    val sub: String? = null,
    val icon: String? = null,
    val state: String? = null,
    val progress: Double? = null,
    val min: Double? = null,
    val max: Double? = null,
    val spark: List<Double> = emptyList(),
    val items: List<PushedRow> = emptyList(),
    val at: Long = 0,
    val until: Long? = null,
)

@Serializable
data class Message(val id: Long = 0, val title: String = "", val text: String = "", val level: String = "info", val at: Long = 0)

@Serializable
data class Inbox(val messages: List<Message> = emptyList())

@Serializable
data class WidgetOption(val key: String = "", val title: String = "", val default: String = "", val choices: List<String> = emptyList())

@Serializable
data class OwnWidget(
    val folder: String = "",
    val name: String = "",
    val options: List<WidgetOption> = emptyList(),
    val topics: List<String> = emptyList(),
    val actions: List<String> = emptyList(),
    val allowed: List<String> = emptyList(),
    val why: String? = null,
)

@Serializable
data class OwnFile(val kind: String = "", val data: String = "")

@Serializable
data class Snapshot(val jpeg: String = "")

class WebTopics : TopicFamily() {
    val stocks = Topic("stocks", Stocks.serializer())
    val crypto = Topic("crypto", Crypto.serializer())
    val rates = Topic("rates", Rates.serializer())
    val news = Topic("news", News.serializer())
    val websites = Topic("websites", Websites.serializer())
    val pushed = Topic("pushed", MapSerializer(String.serializer(), Pushed.serializer()))
    val inbox = Topic("inbox", Inbox.serializer())

    override val all = listOf<Topic<*>>(stocks, crypto, rates, news, websites, pushed, inbox)
    override val shownBy = mapOf<Kind, List<Topic<*>>>(
        Kind.STOCKS to listOf(stocks),
        Kind.CRYPTO to listOf(crypto),
        Kind.RATES to listOf(rates),
        Kind.NEWS to listOf(news),
        Kind.WEBSITES to listOf(websites),
        Kind.PUSHED to listOf(pushed),
        Kind.INBOX to listOf(inbox),
    )
    override val pace = mapOf<Topic<*>, Int>(stocks to 15_000, crypto to 60_000, rates to 600_000, news to 30_000, websites to 5_000)
    override val kept = setOf<Topic<*>>(rates, news, pushed, inbox)
}
