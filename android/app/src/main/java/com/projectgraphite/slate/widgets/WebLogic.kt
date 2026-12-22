package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.link.NewsItem
import com.projectgraphite.slate.link.Pushed
import java.math.BigDecimal
import java.math.MathContext
import java.util.Locale
import kotlin.math.abs

fun amount(value: Double): String = when {
    abs(value) >= 100_000 -> "%,.0f".format(Locale.ROOT, value)
    abs(value) >= 100 -> "%,.2f".format(Locale.ROOT, value)
    abs(value) >= 1 -> "%.4f".format(Locale.ROOT, value).trimEnd('0').padEnd("%.2f".format(Locale.ROOT, value).length, '0')
    value == 0.0 -> "0"
    else -> BigDecimal(value).round(MathContext(4)).toPlainString()
}

fun percentText(percent: Double) = "%+.2f%%".format(Locale.ROOT, percent)

fun redFor(change: Double?, redOnRise: Boolean) = change != null && if (redOnRise) change > 0 else change < 0

fun converted(value: Double, from: Double, to: Double) = value / from * to

fun newsShown(items: List<NewsItem>, kind: String, only: String, unread: Boolean) = items.filter { item ->
    (kind == "all" || item.kind == kind) &&
        (only.isBlank() || item.source.equals(only.trim(), ignoreCase = true) || item.group.equals(only.trim(), ignoreCase = true)) &&
        !(unread && item.read)
}

fun pushedText(pushed: Pushed): String {
    val value = pushed.value ?: return ""
    val number = if (value.isString) null else value.content.toDoubleOrNull()
    return if (number == null) value.content else if (number % 1.0 == 0.0 && abs(number) < 1e15) "%,.0f".format(Locale.ROOT, number) else amount(number)
}

fun pushedLook(pushed: Pushed, chosen: String): String = when {
    chosen != "auto" -> chosen
    pushed.items.isNotEmpty() -> "list"
    pushed.progress != null || pushed.max != null -> "gauge"
    pushed.value?.isString == false && pushed.value.content.toDoubleOrNull() != null -> "number"
    pushed.value?.isString == false -> "light"
    else -> "text"
}

fun gaugeFraction(pushed: Pushed): Float? {
    pushed.progress?.let { return (if (it > 1) it / 100 else it).toFloat().coerceIn(0f, 1f) }
    val value = pushed.value?.content?.toDoubleOrNull() ?: return null
    val low = pushed.min ?: 0.0
    val high = pushed.max ?: 100.0
    return if (high > low) ((value - low) / (high - low)).toFloat().coerceIn(0f, 1f) else null
}

fun pageFor(pages: List<Page>, current: String, wanted: String): String? {
    val at = pages.indexOfFirst { it.id == current }.coerceAtLeast(0)
    return when (wanted.lowercase()) {
        "next" -> pages.getOrNull((at + 1) % pages.size.coerceAtLeast(1))?.id
        "prev" -> pages.getOrNull((at + pages.size - 1) % pages.size.coerceAtLeast(1))?.id
        else -> (pages.firstOrNull { it.name.equals(wanted, ignoreCase = true) } ?: pages.firstOrNull { it.id == wanted } ?: wanted.toIntOrNull()?.let { pages.getOrNull(it - 1) })?.id
    }
}

fun permitted(rules: List<String>, action: String) = rules.any { if (it.endsWith(".*")) action.startsWith(it.dropLast(1)) else it == action }

class TouchGate(private val now: () -> Long) {
    private var touched: Long? = null

    fun touch() {
        touched = now()
    }

    fun take(): Boolean {
        val at = touched ?: return false
        touched = null
        return now() - at <= 1_500
    }
}

fun withScript(html: String, script: String): String {
    val start = html.trimStart('\uFEFF', ' ', '\t', '\r', '\n')
    val body = if (start.startsWith("<!doctype", ignoreCase = true)) start.substringAfter('>') else start
    return "<!doctype html><script>${script.replace("</", "<\\/")}</script>$body"
}
