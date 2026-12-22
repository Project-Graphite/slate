package com.projectgraphite.slate.link

import java.time.DayOfWeek
import java.util.Locale
import kotlinx.serialization.Serializable

@Serializable
data class Region(
    val zone: String? = null,
    val country: String = "",
    val hours: String = "h23",
    val week: String = "mon",
    val measure: String = "metric",
) {
    fun locale(language: Locale): Locale = Locale.Builder()
        .setLanguage(language.language)
        .setScript(language.script)
        .setRegion(country)
        .setUnicodeLocaleKeyword("hc", hours)
        .setUnicodeLocaleKeyword("fw", week)
        .setUnicodeLocaleKeyword("ms", measure)
        .build()
}

fun Locale.weekStart(): DayOfWeek? = getUnicodeLocaleType("fw")?.let { named -> DayOfWeek.entries.first { it.name.startsWith(named, ignoreCase = true) } }
