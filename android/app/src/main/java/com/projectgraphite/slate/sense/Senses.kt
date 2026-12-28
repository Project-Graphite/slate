package com.projectgraphite.slate.sense

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.view.Surface
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.ui.Sheet
import com.projectgraphite.slate.ui.TrackpadSheet
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.channels.ReceiveChannel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject
import kotlinx.serialization.json.add
import java.util.Base64

private const val REPORT_EVERY = 5_000L
private const val WATCH_WIDTH = 320
private const val SHARP_WIDTH = 640
private const val PHOTO_WIDTH = 1_280
private const val SETTLE = 12
private const val SENT_EVERY = 60
private const val LOOK_EVERY = 3_000L
private const val LOOK_AGAIN = 30_000L
private const val PICTURES = 10
private const val LEARNING = 60_000L
private const val MET = 120_000L
private const val HANDS_EVERY = 150L
private const val KNOCK = "knock"
private val READ = setOf(
    Sensor.TYPE_GYROSCOPE,
    Sensor.TYPE_LIGHT,
    Sensor.TYPE_MAGNETIC_FIELD,
    Sensor.TYPE_PROXIMITY,
    Sensor.TYPE_PRESSURE,
    Sensor.TYPE_AMBIENT_TEMPERATURE,
    Sensor.TYPE_RELATIVE_HUMIDITY,
)

private data class Wanted(
    val wants: Set<String>,
    val missing: Map<String, String>,
    val signs: Set<String>,
    val glance: Boolean,
    val leaving: Boolean,
    val tuned: Map<String, Int>,
    val record: Boolean,
) {
    val able get() = wants - missing.keys
    val knocks get() = record || signs.any { KNOCK in it }

    fun sharp(sensor: String) = tuned[sensor] ?: STANDARD
}

private data class Sensed(
    val states: Map<String, Set<String>> = emptyMap(),
    val present: Boolean? = null,
    val left: Long? = null,
    val unseen: Boolean = false,
    val knows: Boolean = false,
) {
    val all get() = states.values.flatten().toSet()
}

class Senses(private val context: Context, private val slate: Slate) {
    private val asked = MutableStateFlow(0)
    private val scanning = MutableStateFlow(false)
    private val teaching = MutableStateFlow(false)
    private val sensed = MutableStateFlow(Sensed())
    private val sensors = context.getSystemService(SensorManager::class.java)
    private var trackpad: Sheet? = null
    private var rotation = { 0 }
    private var elsewhere = { false }
    private var sight = Sight(STANDARD)
    private var said = ""
    val unlit = MutableStateFlow(false)

    @Volatile private var photo: CompletableDeferred<ByteArray>? = null
    @Volatile private var watching = 0
    @Volatile private var touchedElsewhere = false
    @Volatile private var recording: Recording? = null

    fun allowed() = asked.update { it + 1 }

    fun stay() {
        sight.stay(SystemClock.elapsedRealtime())
        slate.act("senses.stay")
    }

    private fun may(permission: String) = context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    private fun lacks(sensor: String): String? = when (sensor) {
        "camera" -> if (context.cameraId(front = true) == null) "This device has no front camera" else "Allow the camera on the device, under Senses".takeUnless { may(Manifest.permission.CAMERA) }
        "sight" -> lacks("camera") ?: "Install Project Graphite’s Understanding module on this device".takeUnless { slate.understanding.here }
        "motion" -> "This device has no motion sensor".takeIf { sensors.getDefaultSensor(Sensor.TYPE_ACCELEROMETER) == null }
        else -> "This version of Slate does not know this sensor"
    }

    suspend fun run(turned: () -> Int, unseen: () -> Boolean) {
        rotation = turned
        elsewhere = unseen
        combine(slate.link.topics.senses.sensing.value, slate.link.state, scanning, teaching, asked) { sensing, link, busy, taught, _ ->
            val asked = sensing?.wants.orEmpty() + if (taught) setOf("camera") else emptySet()
            val wants = asked.takeIf { link is LinkState.Connected }.orEmpty() - if (busy) setOf("camera", "sight") else emptySet()
            val missing = wants.mapNotNull { sensor -> lacks(sensor)?.let { sensor to it } }.toMap()
            Wanted(wants, missing, sensing?.signs.orEmpty(), sensing?.glance == true, sensing?.leaving == true, sensing?.tuned.orEmpty(), sensing?.record == true)
        }.distinctUntilChanged().collectLatest { wanted ->
            if (sight.sensitivity != wanted.sharp("camera")) sight = Sight(wanted.sharp("camera"))
            sensed.value = Sensed(knows = sight.knows)
            said = ""
            if (wanted.wants.isEmpty()) return@collectLatest
            val thread = HandlerThread("senses").apply { start() }
            recording = if (wanted.record) Recording() else null
            try {
                sense(wanted, Handler(thread.looper))
            } finally {
                thread.quitSafely()
            }
        }
    }

    private suspend fun sense(wanted: Wanted, handler: Handler) = coroutineScope {
        launch { report(wanted) }
        if (wanted.knocks) launch { hands() }
        if ("motion" in wanted.able) launch { motion(wanted, handler) }
        if ("camera" in wanted.able || "sight" in wanted.able) launch {
            opening(wanted).collectLatest { wide ->
                if (wide != 0) failing {
                    coroutineScope {
                        if ("motion" !in wanted.able) launch { motion(wanted, handler) }
                        look(wide, wanted)
                    }
                }
            }
        }
        recording?.let {
            launch { read(it, handler) }
            launch { record(it) }
        }
    }

    private fun CoroutineScope.opening(wanted: Wanted): Flow<Int> {
        val learning = MutableStateFlow(wanted.leaving && !sight.knows)
        if (learning.value) launch {
            withTimeoutOrNull(LEARNING) { sensed.first { it.knows } }
            learning.value = false
        }
        return combine(slate.link.topics.senses.sensing.value, unlit, learning, teaching) { sensing, unlit, learns, taught ->
            when {
                taught -> SHARP_WIDTH
                sensing?.open != true && !learns && !(wanted.glance && unlit) -> 0
                "sight" in wanted.able -> SHARP_WIDTH
                else -> WATCH_WIDTH
            }
        }.distinctUntilChanged()
    }

    private suspend fun hands() {
        while (true) {
            touchedElsewhere = elsewhere()
            delay(HANDS_EVERY)
        }
    }

    private suspend fun sample(wanted: Map<Sensor, Int>, handler: Handler, wait: Int = 0, feel: (SensorEvent) -> Unit) {
        val listener = object : SensorEventListener {
            override fun onSensorChanged(event: SensorEvent) = feel(event)

            override fun onAccuracyChanged(sensor: Sensor, accuracy: Int) = Unit
        }
        wanted.forEach { (sensor, every) -> sensors.registerListener(listener, sensor, every, wait, handler) }
        try {
            awaitCancellation()
        } finally {
            sensors.unregisterListener(listener)
        }
    }

    private suspend fun read(recording: Recording, handler: Handler) = sample(
        sensors.getSensorList(Sensor.TYPE_ALL)
            .filter { it.type in READ || it.type >= Sensor.TYPE_DEVICE_PRIVATE_BASE }
            .distinctBy { it.type }
            .associateWith { if (it.type == Sensor.TYPE_GYROSCOPE) 20_000 else SensorManager.SENSOR_DELAY_NORMAL },
        handler,
    ) { event ->
        if (event.sensor.type == Sensor.TYPE_GYROSCOPE) recording.turn(event.timestamp / 1_000_000, Force(event.values[0], event.values[1], event.values[2]))
        else recording.read(event.sensor.stringType.substringAfterLast('.'), event.values)
    }

    private suspend fun record(recording: Recording) {
        val send = { recording.pack()?.let { lines -> slate.link.send("senses.recorded") { put("lines", lines) } } }
        try {
            while (true) {
                repeat(SENT_EVERY) {
                    delay(1_000)
                    recording.next(slate.link.pcNow(), sensed.value.all, sensed.value.present, touchedElsewhere || SystemClock.uptimeMillis() - slate.pressedAt < 1_000)
                }
                send()
            }
        } finally {
            send()
        }
    }

    private suspend fun failing(work: suspend () -> Unit) {
        while (true) {
            try {
                work()
            } catch (error: ActionFailed) {
                if (error.message != said) slate.note("Senses: ${error.message}", false)
                said = error.message.orEmpty()
            }
            delay(15_000)
        }
    }

    private fun states(sensor: String, now: Set<String>) = sensed.update { if (it.states[sensor].orEmpty() == now) it else it.copy(states = it.states + (sensor to now)) }

    private fun tell(name: String) {
        recording?.hear(name)
        slate.link.send("senses.heard") { put("name", name) }
    }

    private fun hidden() = sensed.value.all.let { "face down" in it || "held" in it }

    private suspend fun report(wanted: Wanted): Nothing = sensed.collectLatest { now ->
        while (true) {
            slate.link.send("senses.report") {
                putJsonArray("states") { now.all.forEach { add(it) } }
                putJsonArray("watching") { wanted.able.forEach { add(it) } }
                putJsonObject("missing") { wanted.missing.forEach { (sensor, why) -> put(sensor, why) } }
                now.present?.let { put("present", it) }
                now.left?.let { put("left", SystemClock.elapsedRealtime() - it) }
                put("unseen", now.unseen)
                put("knows", now.knows)
                if (slate.pressedAt != 0L) put("touched", SystemClock.uptimeMillis() - slate.pressedAt)
            }
            delay(REPORT_EVERY)
        }
    }

    private suspend fun motion(wanted: Wanted, handler: Handler) {
        val told = "motion" in wanted.able
        val knocks = if (told && wanted.knocks) Knocks(wanted.sharp("motion"), ::tell) else null
        val posture = Posture { if (told) tell(it) }
        var shown = posture.states
        states("motion", shown)
        val force = Force(0f, 0f, 0f)
        val (every, wait) = if (knocks != null) 5_000 to 50_000 else 50_000 to 0
        try {
            sample(listOfNotNull(sensors.getDefaultSensor(Sensor.TYPE_ACCELEROMETER)).associateWith { every }, handler, wait) { event ->
                val at = event.timestamp / 1_000_000
                force.set(event.values[0], event.values[1], event.values[2])
                recording?.feel(at, force)
                posture.feel(at, force)
                if (posture.states !== shown) {
                    shown = posture.states
                    states("motion", shown)
                }
                if (knocks != null) {
                    if (touchedElsewhere || SystemClock.uptimeMillis() - slate.pressedAt < 400 || "held" in shown) knocks.touched(at)
                    knocks.feel(at, force)
                }
            }
        } finally {
            sensed.update { it.copy(states = it.states - "motion") }
        }
    }

    private fun least(sensitivity: Int) = 0.9f - sensitivity * 0.1f

    private fun met(): Boolean {
        val used = slate.link.topics.senses.sensing.value.value?.used ?: 0
        return slate.link.pcNow() - used < MET || slate.pressedAt != 0L && SystemClock.uptimeMillis() - slate.pressedAt < MET
    }

    private suspend fun look(wide: Int, wanted: Wanted) = coroutineScope {
        val glimpse = Glimpse()
        val faces = Faces()
        val recognised = Recognised()
        var recognising: Job? = null
        var recognisedAt = 0L
        var changed = true
        sight.open(SystemClock.elapsedRealtime(), met())
        watching = wide
        try {
            context.watch(wide, rotation, sight::every) { image, degrees ->
                photo?.let {
                    photo = null
                    it.complete(image.jpeg(degrees))
                }
                val at = SystemClock.elapsedRealtime()
                val picture = glimpse.of(image, degrees)
                sight.see(at, picture, hidden()) {
                    "looking" in wanted.signs && (!wanted.glance || unlit.value) && faces.any(image, degrees).also { recording?.search(it) }
                }
                recording?.see(picture, sight.moving)
                sensed.update {
                    if (watching == 0) it
                    else it.copy(
                        states = it.states + ("camera" to if (sight.looking) setOf("looking") else emptySet()),
                        present = if (sight.left != null) false else true.takeIf { sight.present == true },
                        left = sight.left, unseen = sight.unseen, knows = sight.knows,
                    )
                }
                if (sight.moving) changed = true
                if ("sight" in wanted.able && recognising?.isActive != true && at - recognisedAt >= if (changed || recognised.unsure) LOOK_EVERY else LOOK_AGAIN) {
                    recognisedAt = at
                    changed = sight.moving
                    val jpeg = image.jpeg(degrees)
                    recognising = launch {
                        recognised.see(
                            try {
                                slate.understanding.look(jpeg).names(least(wanted.sharp("sight")))
                            } catch (_: ActionFailed) {
                                emptySet()
                            },
                        )
                        states("sight", recognised.names.map { "sees $it" }.toSet())
                    }
                }
            }
        } finally {
            watching = 0
            sensed.update { it.copy(states = it.states - "camera" - "sight", present = null, left = null, unseen = false) }
        }
    }

    private suspend fun alone(use: suspend () -> Unit) {
        scanning.value = true
        try {
            while (watching != 0) delay(50)
            use()
        } finally {
            scanning.value = false
        }
    }

    suspend fun scan(surface: Surface, shots: ReceiveChannel<CompletableDeferred<ByteArray>>) = alone { context.preview(surface, rotation, shots) }

    private suspend fun shoot(): ByteArray = coroutineScope {
        if (scanning.value) throw ActionFailed("The camera is busy")
        val taken = CompletableDeferred<ByteArray>()
        val sharp = watching == SHARP_WIDTH
        if (sharp) photo = taken
        val opened = if (sharp) null else launch {
            var frames = 0
            alone { context.watch(PHOTO_WIDTH, rotation) { image, degrees -> if (++frames == SETTLE) taken.complete(image.jpeg(degrees)) } }
        }
        try {
            withTimeoutOrNull(8_000) { taken.await() } ?: throw ActionFailed("No image from the camera. Try again")
        } finally {
            opened?.cancel()
        }
    }

    suspend fun teach(name: String) {
        lacks("sight")?.let { throw ActionFailed(it) }
        teaching.value = true
        try {
            withTimeoutOrNull(8_000) { while (watching != SHARP_WIDTH) delay(50) } ?: throw ActionFailed("No image from the camera. Try again")
            repeat(PICTURES) {
                slate.understanding.show(name, shoot())
                delay(700)
            }
        } finally {
            teaching.value = false
        }
    }

    suspend fun follow(scope: CoroutineScope): Nothing = slate.link.calls.collect { call ->
        if (call["t"]?.jsonPrimitive?.contentOrNull == "sense") scope.launch {
            try {
                perform(call)
            } catch (error: ActionFailed) {
                slate.note("Senses: ${error.message}", false)
            }
        }
    }

    private suspend fun perform(call: JsonObject) {
        when (call["do"]?.jsonPrimitive?.contentOrNull) {
            "say" -> slate.news(call["text"]?.jsonPrimitive?.contentOrNull.orEmpty())
            "photo" -> {
                lacks("camera")?.let { throw ActionFailed(it) }
                val taken = shoot()
                slate.link.act("senses.frame") {
                    put("jpeg", Base64.getEncoder().encodeToString(taken))
                    put("why", call["why"]?.jsonPrimitive?.contentOrNull)
                }
            }
            "see" -> {
                lacks("sight")?.let { throw ActionFailed(it) }
                slate.notify(slate.understanding.look(shoot()).words(least(STANDARD)))
            }
            "trackpad" -> {
                val open = trackpad
                if (call["on"]?.jsonPrimitive?.booleanOrNull == true) {
                    if (slate.sheets.stack.isEmpty()) TrackpadSheet().let {
                        trackpad = it
                        slate.sheets.open(it)
                    }
                } else if (open != null) {
                    trackpad = null
                    if (slate.sheets.stack.lastOrNull() === open) slate.sheets.back()
                }
            }
        }
    }
}
