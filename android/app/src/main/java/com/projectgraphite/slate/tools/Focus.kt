package com.projectgraphite.slate.tools

import com.projectgraphite.slate.link.wire
import kotlinx.serialization.encodeToString
import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption

private const val MOST_HELD = 40
private const val MOST_TOLD = 6

class Held(private val file: File) {
    private var news = if (file.exists()) wire.decodeFromString<List<String>>(file.readText()) else emptyList()

    @Synchronized
    fun keep(text: String) {
        news = (news - text + text).takeLast(MOST_HELD)
        File("${file.path}.new").run {
            writeText(wire.encodeToString(news))
            Files.move(toPath(), file.toPath(), StandardCopyOption.REPLACE_EXISTING)
        }
    }

    @Synchronized
    fun take(): List<String> = news.also {
        news = emptyList()
        file.delete()
    }
}

fun whileFocused(news: List<String>): NoticeCard? {
    if (news.isEmpty()) return null
    val told = news.takeLast(MOST_TOLD).map { text -> text.lines().filter(String::isNotBlank).joinToString(", ") { it.trim() } }
    return NoticeCard(
        "While you focused", (told + listOfNotNull("And ${news.size - told.size} earlier".takeIf { news.size > told.size })).joinToString("\n"),
        tag = "focus", icon = "focus", lasts = true, whole = true,
    )
}
