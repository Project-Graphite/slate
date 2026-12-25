package com.projectgraphite.slate.library

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Link
import com.projectgraphite.slate.link.wire
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.io.IOException
import java.net.ConnectException
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder

private const val MODULE = "com.projectgraphite.understanding"
private const val DOOR = "http://127.0.0.1:47890"
private const val JSON = "application/json"
private const val SITUATION = "situation"
private const val NOTHING = "nothing"
private const val TRIES = 30
private val QUESTIONS = MapSerializer(String.serializer(), MapSerializer(String.serializer(), ListSerializer(String.serializer())))

@Serializable
data class SeenThing(val name: String, val sure: Float)

@Serializable
data class SeenAnswer(val answer: String, val sure: Float)

@Serializable
data class Seen(val things: List<SeenThing> = emptyList(), val answers: Map<String, SeenAnswer> = emptyMap()) {
    fun names(least: Float): Set<String> {
        val sure = things.filter { it.sure >= least }.map(SeenThing::name)
        val situation = answers[SITUATION]?.takeIf { it.answer != NOTHING && it.sure >= least }?.answer
        return sure.toSet() + listOfNotNull("people".takeIf { sure.count { name -> name == "person" } > 1 }, situation)
    }

    fun words(least: Float): String {
        val counted = things.filter { it.sure >= least }.groupingBy(SeenThing::name).eachCount().map { (name, count) -> if (count == 1) name else "$name ×$count" }
        val situation = names(least) - things.map(SeenThing::name).toSet() - "people"
        return (counted + situation).joinToString(", ").ifEmpty { "nothing I know" }.let { "I see: $it" }
    }
}

@Serializable
private data class Shown(val shown: Map<String, Map<String, Int>> = emptyMap())

@Serializable
private data class ModuleState(val questions: Map<String, Shown> = emptyMap())

class Understanding(private val context: Context, private val link: Link) {
    val here get() = try {
        context.packageManager.getPackageInfo(MODULE, 0)
        true
    } catch (_: PackageManager.NameNotFoundException) {
        false
    }

    suspend fun relay(call: JsonObject) {
        val text = { key: String -> call[key]?.jsonPrimitive?.contentOrNull.orEmpty() }
        val (status, body) = try {
            ask(text("method"), text("path"), JSON, call["body"].toString().toByteArray())
        } catch (_: IOException) {
            0 to JsonNull
        }
        link.send("meaning.answer") {
            put("id", call["id"] ?: JsonNull)
            put("status", status)
            put("body", body)
        }
    }

    suspend fun look(jpeg: ByteArray): Seen = wire.decodeFromJsonElement(Seen.serializer(), asked("POST", "/look?for=slate", "image/jpeg", jpeg))

    suspend fun situations(): Map<String, Int> {
        val names = wire.decodeFromJsonElement(QUESTIONS, asked("GET", "/questions/slate", missing = JsonObject(emptyMap())))[SITUATION].orEmpty().keys - NOTHING
        val shown = wire.decodeFromJsonElement(ModuleState.serializer(), asked("GET", "/")).questions["slate"]?.shown?.get(SITUATION).orEmpty()
        return (names + NOTHING).associateWith { shown[it] ?: 0 }
    }

    suspend fun know(names: Set<String>) {
        if (names.isEmpty()) asked("DELETE", "/questions/slate")
        else asked("PUT", "/questions/slate", JSON, wire.encodeToString(QUESTIONS, mapOf(SITUATION to names.associateWith { listOf(it, "a person, $it") } + (NOTHING to listOf("a person sitting at a desk", "an empty room")))).toByteArray())
    }

    suspend fun show(name: String, jpeg: ByteArray) {
        asked("POST", "/questions/slate/$SITUATION/${URLEncoder.encode(name, "UTF-8")}", "image/jpeg", jpeg)
    }

    suspend fun forget(name: String) {
        asked("DELETE", "/questions/slate/$SITUATION/${URLEncoder.encode(name, "UTF-8")}")
        know(situations().keys - NOTHING - name)
    }

    private suspend fun asked(method: String, path: String, kind: String = JSON, body: ByteArray? = null, missing: JsonElement? = null): JsonElement {
        val (status, answer) = try {
            ask(method, path, kind, body)
        } catch (error: IOException) {
            throw ActionFailed("Understanding did not answer: ${error.message}")
        }
        if (status == 404 && missing != null) return missing
        if (status != 200) throw ActionFailed((answer as? JsonObject)?.get("problem")?.jsonPrimitive?.contentOrNull ?: "Understanding could not do that")
        return answer
    }

    private suspend fun ask(method: String, path: String, kind: String, body: ByteArray?): Pair<Int, JsonElement> = withContext(Dispatchers.IO) {
        repeat(TRIES) {
            try {
                return@withContext once(method, path, kind, body)
            } catch (_: ConnectException) {
                if (it == 0) context.startForegroundService(Intent().setClassName(MODULE, "$MODULE.app.Understanding"))
                delay(200)
            }
        }
        once(method, path, kind, body)
    }

    private fun once(method: String, path: String, kind: String, body: ByteArray?): Pair<Int, JsonElement> {
        val open = URL(DOOR + path).openConnection() as HttpURLConnection
        open.requestMethod = method
        open.readTimeout = 10_000
        if (body != null) {
            open.doOutput = true
            open.setRequestProperty("Content-Type", kind)
            open.outputStream.use { it.write(body) }
        }
        val status = open.responseCode
        return status to wire.parseToJsonElement((if (status < 400) open.inputStream else open.errorStream).use { it.readBytes().decodeToString() })
    }
}
