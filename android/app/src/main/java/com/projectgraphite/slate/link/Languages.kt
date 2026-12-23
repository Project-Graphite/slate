package com.projectgraphite.slate.link

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap

object Languages {
    val all = listOf(
        "en" to "English", "ar" to "العربية", "cs" to "Čeština", "de" to "Deutsch", "el" to "Ελληνικά", "es" to "Español", "fa" to "فارسی",
        "fr" to "Français", "hi" to "हिन्दी", "id" to "Bahasa Indonesia", "it" to "Italiano", "ja" to "日本語", "ko" to "한국어",
        "nl" to "Nederlands", "pl" to "Polski", "pt" to "Português", "pt-BR" to "Português (Brasil)", "ro" to "Română", "ru" to "Русский",
        "th" to "ไทย", "tr" to "Türkçe", "uk" to "Українська", "vi" to "Tiếng Việt", "zh" to "简体中文", "zh-Hant" to "繁體中文",
    )
    val rightToLeft = setOf("ar", "fa")

    fun chosen(setting: String, tablet: Locale): String {
        if (setting != "auto") return setting
        val language = tablet.language.let { if (it == "in") "id" else it }
        val variant = when {
            language == "zh" && (tablet.script == "Hant" || tablet.country in setOf("TW", "HK", "MO")) -> "zh-Hant"
            language == "pt" && tablet.country == "BR" -> "pt-BR"
            else -> language
        }
        return variant.takeIf { code -> all.any { it.first == code } } ?: "en"
    }
}

fun pluralForm(language: String, count: Long): String {
    val ten = count % 10
    val hundred = count % 100
    return when (language) {
        "ja", "ko", "zh", "zh-Hant", "th", "vi", "id" -> "other"
        "fr", "pt-BR", "hi", "fa" -> if (count < 2) "one" else "other"
        "cs" -> if (count == 1L) "one" else if (count in 2..4) "few" else "other"
        "pl" -> if (count == 1L) "one" else if (ten in 2..4 && hundred !in 12..14) "few" else "many"
        "ru", "uk" -> if (ten == 1L && hundred != 11L) "one" else if (ten in 2..4 && hundred !in 12..14) "few" else "many"
        "ro" -> if (count == 1L) "one" else if (count == 0L || hundred in 1..19) "few" else "other"
        "ar" -> when {
            count == 0L -> "zero"
            count == 1L -> "one"
            count == 2L -> "two"
            hundred in 3..10 -> "few"
            hundred in 11..99 -> "many"
            else -> "other"
        }
        else -> if (count == 1L) "one" else "other"
    }
}

val placeholder = Regex("""\{(n|\d)\}""")

class Words(private val language: String, private val entries: JsonObject) {
    private class Pattern(val start: String, val end: String, val english: Regex, val names: List<String>, val translation: JsonElement)

    private val patterns by lazy {
        entries.entries.filter { placeholder.containsMatchIn(it.key) }.sortedByDescending { placeholder.replace(it.key, "").length }.map { (english, translation) ->
            val names = placeholder.findAll(english).map { it.groupValues[1] }.toList()
            val parts = english.split(placeholder)
            val regex = parts.drop(1).foldIndexed(Regex.escape(parts.first())) { index, all, part -> all + (if (names[index] == "n") """(\d+)""" else "(.+?)") + Regex.escape(part) }
            Pattern(parts.first(), parts.last(), Regex(regex, RegexOption.DOT_MATCHES_ALL), names, translation)
        }
    }
    private val answered = ConcurrentHashMap<String, String>()

    fun of(text: String): String {
        (entries[text] as? JsonPrimitive)?.let { return it.content }
        if (text.none(Char::isLetter)) return text
        answered[text]?.let { return it }
        if (answered.size > 2_000) answered.clear()
        return matched(text).also { answered[text] = it }
    }

    private fun matched(text: String): String {
        for (pattern in patterns) {
            if (!text.startsWith(pattern.start) || !text.endsWith(pattern.end)) continue
            val found = pattern.english.matchEntire(text) ?: continue
            val values = pattern.names.zip(found.groupValues.drop(1)).toMap()
            val translation = when (val chosen = pattern.translation) {
                is JsonPrimitive -> chosen.content
                else -> {
                    val forms = chosen.jsonObject
                    val form = values["n"]?.toLongOrNull()?.let { pluralForm(language, it) }
                    ((forms[form] ?: forms["other"]) as? JsonPrimitive)?.content ?: continue
                }
            }
            return placeholder.replace(translation) { values[it.groupValues[1]]?.let(::of) ?: it.value }
        }
        return text
    }

    companion object {
        fun read(language: String, text: String) = Words(language, Json.parseToJsonElement(text).jsonObject)
    }
}
