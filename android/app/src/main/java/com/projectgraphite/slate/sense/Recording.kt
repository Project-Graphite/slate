package com.projectgraphite.slate.sense

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject
import java.io.ByteArrayOutputStream
import java.io.DataOutputStream
import java.util.Base64
import java.util.zip.GZIPOutputStream
import kotlin.math.max
import kotlin.math.roundToInt

private const val JOLTED = 0.35f

private fun ByteArray.text(): String = Base64.getEncoder().encodeToString(this)

private fun Float.short() = (this * 1_000).toLong() / 1_000.0

private class Samples(private val steps: Int) {
    var mean: Force? = null
        private set
    private var count = 0
    private var began = 0L
    private val bytes = ByteArrayOutputStream()
    private val out = DataOutputStream(bytes)

    fun add(at: Long, force: Force) {
        if (count++ == 0) began = at
        mean = (mean ?: force.copy()).lean(force, 1f / count)
        out.writeShort((at - began).toInt())
        for (part in listOf(force.x, force.y, force.z)) out.writeShort((part * steps).roundToInt().coerceIn(-32_768, 32_767))
    }

    fun text() = bytes.toByteArray().text()
}

private class Second {
    val force = Samples(500)
    val turn = Samples(1_000)
    var jolt = 0f
    var turned = 0f
    var picture: Picture? = null
    var pictures = 0
    var moving = 0
    var searches = 0
    var faces = 0
    val heard = mutableListOf<String>()
    var said = JsonObject(emptyMap())
    val jolted get() = jolt > JOLTED
}

class Recording {
    private val read = sortedMapOf<String, List<Double>>()
    private val lines = StringBuilder()
    private var now = Second()
    private var before: Second? = null
    private var jolted = false
    private var last: Force? = null

    @Synchronized
    fun feel(at: Long, force: Force) {
        now.jolt = max(now.jolt, force.from(last ?: force))
        now.force.add(at, force)
        last = force.copy()
    }

    @Synchronized
    fun turn(at: Long, turn: Force) {
        now.turned = max(now.turned, turn.size)
        now.turn.add(at, turn)
    }

    @Synchronized
    fun read(sensor: String, values: FloatArray) {
        read[sensor] = values.map { it.short() }
    }

    @Synchronized
    fun see(picture: Picture, moving: Boolean) {
        now.picture = Picture(picture.width, picture.height, picture.light.copyOf())
        now.pictures++
        if (moving) now.moving++
    }

    @Synchronized
    fun search(found: Boolean) {
        now.searches++
        if (found) now.faces++
    }

    @Synchronized
    fun hear(name: String) {
        now.heard += name
    }

    @Synchronized
    fun next(at: Long, states: Set<String>, present: Boolean?, touched: Boolean) {
        val done = now
        now = Second()
        done.said = buildJsonObject {
            put("at", at)
            putJsonArray("states") { states.forEach { add(it) } }
            put("present", present)
            put("touched", touched)
            putJsonArray("heard") { done.heard.forEach { add(it) } }
            done.force.mean?.let { mean -> putJsonArray("force") { listOf(mean.x, mean.y, mean.z).forEach { add(it.short()) } } }
            put("jolt", done.jolt.short())
            put("turned", done.turned.short())
            putJsonObject("read") { read.forEach { (sensor, values) -> putJsonArray(sensor) { values.forEach { add(it) } } } }
            put("pictures", done.pictures)
            put("moving", done.moving)
            put("searches", done.searches)
            put("faces", done.faces)
            done.picture?.let { put("picture", ByteArray(it.light.size) { cell -> it.light[cell].roundToInt().toByte() }.text()) }
        }
        before?.let {
            val near = jolted || it.jolted || done.jolted
            lines.append(if (near) JsonObject(it.said + mapOf("forces" to JsonPrimitive(it.force.text()), "turns" to JsonPrimitive(it.turn.text()))) else it.said).append('\n')
            jolted = it.jolted
        }
        before = done
    }

    @Synchronized
    fun pack(): String? {
        if (lines.isEmpty()) return null
        val packed = ByteArrayOutputStream()
        GZIPOutputStream(packed).use { it.write(lines.toString().toByteArray()) }
        lines.clear()
        return packed.toByteArray().text()
    }
}
