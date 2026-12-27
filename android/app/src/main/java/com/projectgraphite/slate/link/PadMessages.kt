package com.projectgraphite.slate.link

import android.util.AtomicFile
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.tools.Alarm
import com.projectgraphite.slate.tools.Countdown
import com.projectgraphite.slate.tools.Note
import com.projectgraphite.slate.tools.Pomodoro
import com.projectgraphite.slate.tools.Quiet
import com.projectgraphite.slate.tools.Ring
import com.projectgraphite.slate.tools.Stopwatch
import com.projectgraphite.slate.tools.Until
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import java.io.File

@Serializable
data class Clocks(
    val timers: List<Countdown> = emptyList(),
    val pomodoro: Pomodoro = Pomodoro(),
    val quiet: Quiet = Quiet(),
    val stopwatch: Stopwatch = Stopwatch(),
    val alarms: List<Alarm> = emptyList(),
    val dates: List<Until> = emptyList(),
    val ringing: List<Ring> = emptyList(),
    val missed: List<Ring> = emptyList(),
    val wake: Boolean = false,
    val wakeProblem: String? = null,
    val next: Long? = null,
) {
    val timing get() = timers.any { it.running } || pomodoro.running || stopwatch.running
}

@Serializable
data class Notebook(val notes: List<Note> = emptyList())

@Serializable
data class PrayerTime(val name: String, val at: Long)

@Serializable
data class Prayers(
    val method: String = "mwl",
    val asr: String = "standard",
    val high: String = "angle",
    val notice: String = "off",
    val typed: String = "",
    val place: String? = null,
    val estimated: Boolean = false,
    val today: List<PrayerTime> = emptyList(),
    val tomorrow: List<PrayerTime> = emptyList(),
)

@Serializable
data class KeysOn(val on: List<JsonObject> = emptyList())

class PadTopics : TopicFamily() {
    val timers = Topic("timers", Clocks.serializer())
    val notes = Topic("notes", Notebook.serializer())
    val prayers = Topic("prayers", Prayers.serializer())
    val keys = Topic("keyson", KeysOn.serializer())
    override val all: List<Topic<*>> = listOf(timers, notes, prayers, keys)
    override val kept: Set<Topic<*>> = all.toSet()
    override val shownBy: Map<Kind, List<Topic<*>>> = mapOf(
        Kind.TIMER to listOf(timers),
        Kind.FOCUS to listOf(timers),
        Kind.NOTE to listOf(notes),
        Kind.PRAYER to listOf(prayers),
    )
}

fun Topics.keepPad(folder: File, scope: CoroutineScope) {
    val files = pad.all.associate { it.key to AtomicFile(File(folder, "pad-${it.key}.json")) }
    files.filterValues { it.baseFile.exists() }.forEach { (key, file) ->
        val last = wire.parseToJsonElement(String(file.readFully()))
        accept(key, if (last is JsonObject) JsonObject(last - "ringing") else last)
    }
    scope.launch(Dispatchers.IO) {
        heard.collect { key ->
            val file = files[key] ?: return@collect
            val stream = file.startWrite()
            stream.write(latest[key].toString().toByteArray())
            file.finishWrite(stream)
        }
    }
}
