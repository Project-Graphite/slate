package com.projectgraphite.slate.tools

import java.time.LocalTime

data class Phrase(val lead: String, val words: List<String>)

private val hourWords = listOf("twelve", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven")
private val minuteWords = mapOf(5 to "five", 10 to "ten", 15 to "quarter", 20 to "twenty", 25 to "twenty five", 30 to "half")

private fun english(time: LocalTime): Phrase {
    val total = time.hour * 60 + time.minute
    val near = (total + 2) / 5 * 5
    val minute = near % 60
    val hour = near / 60 % 24
    val words = when {
        minute == 0 && hour == 0 -> listOf("midnight")
        minute == 0 && hour == 12 -> listOf("noon")
        minute == 0 -> listOf(hourWords[hour % 12], "o'clock")
        minute <= 30 -> listOf(minuteWords.getValue(minute), "past", hourWords[hour % 12])
        else -> listOf(minuteWords.getValue(60 - minute), "to", hourWords[(hour + 1) % 12])
    }
    return Phrase(if (near == total) "It's" else if (total > near) "It's just after" else "It's almost", words)
}

private val languages: Map<String, (LocalTime) -> Phrase> = mapOf("en" to ::english)

fun inWords(time: LocalTime, language: String) = (languages[language] ?: ::english)(time)
