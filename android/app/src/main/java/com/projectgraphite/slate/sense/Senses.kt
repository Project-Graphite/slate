package com.projectgraphite.slate.sense

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.view.Surface
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.ui.Sheet
import com.projectgraphite.slate.ui.TrackpadSheet
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.channels.ReceiveChannel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject
import kotlinx.serialization.json.add
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Base64
import java.util.Locale

private const val GRIP = "com.samsung.sensor.grip"
private const val COVER = "com.samsung.sensor.hall_effect"
private const val REPORT_EVERY = 5_000L
private const val WATCH_WIDTH = 640
private const val PHOTO_WIDTH = 1_280
private const val SETTLE = 12

private data class Sensed(
    val states: Map<String, Set<String>> = emptyMap(),
    val lux: Float? = null,
    val noise: Float? = null,
    val present: Boolean? = null,
) {
    val all get() = states.values.flatten().toSet()
}

class Senses(private val context: Context, private val slate: Slate) {
    private val asked = MutableStateFlow(0)
    private val scanning = MutableStateFlow(false)
    private val sensed = MutableStateFlow(Sensed())
    private val sensors = context.getSystemService(SensorManager::class.java)
    private val talking = Mutex()
    private var trackpad: Sheet? = null
    private var rotation = { 0 }

    @Volatile private var deaf = false
    @Volatile private var photo: CompletableDeferred<ByteArray>? = null
    @Volatile private var watching = false

    fun allowed() = asked.update { it + 1 }

    private fun may(permission: String) = context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    private fun own(type: String) = sensors.getSensorList(Sensor.TYPE_ALL).firstOrNull { it.stringType == type }

    private fun lacks(sensor: String): String? = when (sensor) {
        "camera" -> if (context.cameraId(front = true) == null) "This device has no front camera" else "Allow the camera on the device, under Senses".takeUnless { may(Manifest.permission.CAMERA) }
        "mic", "voice" -> if (!context.packageManager.hasSystemFeature(PackageManager.FEATURE_MICROPHONE)) "This device has no microphone" else "Allow the microphone on the device, under Senses".takeUnless { slate.mayRecord() }
        "motion" -> "This device has no motion sensor".takeIf { sensors.getDefaultSensor(Sensor.TYPE_ACCELEROMETER) == null }
        "light" -> "This device has no light sensor".takeIf { sensors.getDefaultSensor(Sensor.TYPE_LIGHT) == null }
        "magnet" -> "This device has no magnet sensor".takeIf { sensors.getDefaultSensor(Sensor.TYPE_MAGNETIC_FIELD) == null }
        "touch" -> "This device has no grip or cover sensor".takeIf { own(GRIP) == null && own(COVER) == null }
        else -> "This version of Slate does not know this sensor"
    }

    suspend fun run(turned: () -> Int) {
        rotation = turned
        combine(slate.link.topics.senses.sensing.value, slate.link.state, scanning, asked) { sensing, link, busy, _ ->
            val wants = sensing?.wants.orEmpty().takeIf { link is LinkState.Connected }.orEmpty() - if (busy) setOf("camera") else emptySet()
            Triple(wants, wants.mapNotNull { sensor -> lacks(sensor)?.let { sensor to it } }.toMap(), sensing?.tuned.orEmpty())
        }.distinctUntilChanged().collectLatest { (wants, missing, tuned) ->
            sensed.value = Sensed()
            if (wants.isEmpty()) return@collectLatest
            val able = wants - missing.keys
            val thread = HandlerThread("senses").apply { start() }
            try {
                sense(able, missing, tuned, Handler(thread.looper))
            } finally {
                thread.quitSafely()
            }
        }
    }

    private suspend fun sense(able: Set<String>, missing: Map<String, String>, tuned: Map<String, Int>, handler: Handler) = coroutineScope {
        val sharp = { sensor: String -> tuned[sensor] ?: STANDARD }
        launch { report(able, missing) }
        if ("motion" in able || "light" in able || "camera" in able) launch { motion("motion" in able, sharp("motion"), handler) }
        if ("light" in able) launch { light(sharp("light"), handler) }
        if ("magnet" in able) launch { magnet(sharp("magnet"), handler) }
        if ("touch" in able) launch { touch(handler) }
        if ("mic" in able || "voice" in able) launch { failing("mic") { hear("mic" in able, "voice" in able, sharp("mic")) } }
        if ("camera" in able) launch { failing("camera") { look(sharp("camera")) } }
    }

    private suspend fun failing(sensor: String, work: suspend () -> Unit) {
        var said = ""
        while (true) {
            try {
                work()
            } catch (error: ActionFailed) {
                sensed.update { it.copy(states = it.states - sensor, present = if (sensor == "camera") null else it.present) }
                if (error.message != said) slate.notify("Senses: ${error.message}", false)
                said = error.message.orEmpty()
            }
            delay(15_000)
        }
    }

    private fun states(sensor: String, now: Set<String>) = sensed.update { if (it.states[sensor].orEmpty() == now) it else it.copy(states = it.states + (sensor to now)) }

    private fun tell(name: String, detail: String = "") = slate.link.send("senses.heard") {
        put("name", name)
        put("detail", detail)
    }

    private fun hidden() = sensed.value.all.let { "face down" in it || "closed" in it }

    private fun touched() = SystemClock.uptimeMillis() - slate.touchedAt < 400

    private suspend fun report(able: Set<String>, missing: Map<String, String>) {
        var told: Sensed? = null
        var at = 0L
        while (true) {
            val now = sensed.value
            val since = SystemClock.elapsedRealtime() - at
            if (told == null || now.states != told.states || now.present != told.present || since >= REPORT_EVERY) {
                told = now
                at = SystemClock.elapsedRealtime()
                slate.link.send("senses.report") {
                    putJsonArray("states") { now.all.forEach { add(it) } }
                    putJsonArray("watching") { able.forEach { add(it) } }
                    putJsonObject("missing") { missing.forEach { (sensor, why) -> put(sensor, why) } }
                    now.lux?.let { put("lux", it) }
                    now.noise?.let { put("noise", it) }
                    now.present?.let { put("present", it) }
                }
            }
            delay(150)
        }
    }

    private suspend fun listen(sensor: Sensor?, micros: Int, handler: Handler, changed: (Long, FloatArray) -> Unit) {
        if (sensor == null) return
        val listener = object : SensorEventListener {
            override fun onSensorChanged(event: SensorEvent) = changed(event.timestamp / 1_000_000, event.values)

            override fun onAccuracyChanged(sensor: Sensor, accuracy: Int) = Unit
        }
        sensors.registerListener(listener, sensor, micros, handler)
        try {
            awaitCancellation()
        } finally {
            sensors.unregisterListener(listener)
        }
    }

    private suspend fun motion(wanted: Boolean, sensitivity: Int, handler: Handler) {
        val knocks = Knocks(sensitivity, ::tell)
        val posture = Posture { if (wanted) tell(it) }
        listen(sensors.getDefaultSensor(Sensor.TYPE_ACCELEROMETER), if (wanted) 5_000 else 20_000, handler) { at, values ->
            val force = Force(values[0], values[1], values[2])
            posture.feel(at, force)
            states("motion", posture.states)
            if (!wanted) return@listen
            if (touched() || "held" in posture.states) knocks.touched(at)
            knocks.feel(at, force)
        }
    }

    private suspend fun light(sensitivity: Int, handler: Handler) = coroutineScope {
        val signs = LightSigns(sensitivity, ::tell)
        var lux: Float? = null
        launch { listen(sensors.getDefaultSensor(Sensor.TYPE_LIGHT), SensorManager.SENSOR_DELAY_FASTEST, handler) { _, values -> lux = values[0] } }
        while (true) {
            if (touched() || hidden()) signs.touched()
            else lux?.let { signs.see(SystemClock.elapsedRealtime(), it) }
            states("light", setOfNotNull("dark".takeIf { signs.dark }))
            sensed.update { it.copy(lux = signs.usual) }
            delay(50)
        }
    }

    private suspend fun magnet(sensitivity: Int, handler: Handler) {
        val magnet = Magnet(sensitivity)
        listen(sensors.getDefaultSensor(Sensor.TYPE_MAGNETIC_FIELD), 50_000, handler) { at, values ->
            magnet.feel(at, Force(values[0], values[1], values[2]))
            states("magnet", setOfNotNull(magnet.state))
        }
    }

    private suspend fun touch(handler: Handler) = coroutineScope {
        val grip = Grip()
        launch { listen(own(GRIP), SensorManager.SENSOR_DELAY_NORMAL, handler) { at, values -> states("grip", setOfNotNull("gripped".takeIf { grip.feel(at, values[0].toInt()) })) } }
        launch { listen(own(COVER), SensorManager.SENSOR_DELAY_NORMAL, handler) { _, values -> states("cover", setOfNotNull("closed".takeIf { values[0] == 0f })) } }
    }

    @SuppressLint("MissingPermission")
    private suspend fun hear(signs: Boolean, voice: Boolean, sensitivity: Int) = withContext(Dispatchers.IO) {
        val smallest = AudioRecord.getMinBufferSize(HEARING_RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
        val recorder = AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION, HEARING_RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, maxOf(smallest, HEARING_STEP * 16))
        try {
            if (recorder.state != AudioRecord.STATE_INITIALIZED) throw ActionFailed("The device microphone could not be opened")
            recorder.startRecording()
            val hearing = Hearing(sensitivity, if (voice) ::send else null) { name, detail -> if (signs) tell(name, detail) }
            val samples = ShortArray(HEARING_STEP)
            var kept = 0
            while (true) {
                ensureActive()
                val count = recorder.read(samples, kept, samples.size - kept)
                if (count < 0) throw ActionFailed("The device microphone stopped")
                kept += count
                if (kept < samples.size) continue
                kept = 0
                if (deaf || slate.tabletSound.speaking.value) continue
                hearing.hear(samples)
                if (signs) states("mic", hearing.states)
                sensed.update { it.copy(noise = hearing.loudness) }
            }
        } finally {
            recorder.release()
        }
    }

    private fun send(clip: ShortArray) {
        val bytes = ByteBuffer.allocate(clip.size * 2).order(ByteOrder.LITTLE_ENDIAN).apply { asShortBuffer().put(clip) }.array()
        slate.link.send("senses.clip") { put("sound", Base64.getEncoder().encodeToString(bytes)) }
    }

    private suspend fun look(sensitivity: Int) {
        val sight = Sight(sensitivity, ::tell)
        watching = true
        try {
            context.watch(WATCH_WIDTH, rotation) { image, faces, degrees ->
                photo?.let {
                    photo = null
                    it.complete(image.jpeg(degrees))
                }
                sight.see(SystemClock.elapsedRealtime(), image.brightness().turned(degrees), faces, hidden() || "held" in sensed.value.all)
                states("camera", sight.states)
                sensed.update { it.copy(present = sight.present) }
            }
        } finally {
            watching = false
        }
    }

    suspend fun scan(surface: Surface, shots: ReceiveChannel<CompletableDeferred<ByteArray>>) {
        scanning.value = true
        try {
            while (watching) delay(50)
            context.preview(surface, rotation, shots)
        } finally {
            scanning.value = false
        }
    }

    private suspend fun shoot(): ByteArray = coroutineScope {
        if (scanning.value) throw ActionFailed("The camera is busy scanning")
        val taken = CompletableDeferred<ByteArray>()
        if (watching) photo = taken
        val opened = if (watching) null else launch {
            var frames = 0
            context.watch(PHOTO_WIDTH, rotation) { image, _, degrees -> if (++frames == SETTLE) taken.complete(image.jpeg(degrees)) }
        }
        try {
            withTimeoutOrNull(8_000) { taken.await() } ?: throw ActionFailed("The camera gave no picture")
        } finally {
            opened?.cancel()
        }
    }

    private suspend fun speak(text: String) = talking.withLock {
        val ready = CompletableDeferred<Boolean>()
        val done = CompletableDeferred<Unit>()
        val voice = TextToSpeech(context) { ready.complete(it == TextToSpeech.SUCCESS) }
        try {
            if (!ready.await()) throw ActionFailed("This device has no voice to speak with")
            voice.language = Locale.US
            voice.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
                override fun onStart(id: String) = Unit

                override fun onDone(id: String) {
                    done.complete(Unit)
                }

                @Deprecated("Deprecated in Java")
                override fun onError(id: String) {
                    done.complete(Unit)
                }
            })
            deaf = true
            if (voice.speak(text, TextToSpeech.QUEUE_FLUSH, null, "senses") != TextToSpeech.SUCCESS) throw ActionFailed("The device could not speak")
            withTimeoutOrNull(60_000) { done.await() }
        } finally {
            deaf = false
            voice.shutdown()
        }
    }

    suspend fun follow(scope: CoroutineScope): Nothing = slate.link.calls.collect { call ->
        if (call["t"]?.jsonPrimitive?.contentOrNull == "sense") scope.launch {
            try {
                perform(call)
            } catch (error: ActionFailed) {
                slate.notify("Senses: ${error.message}", false)
            }
        }
    }

    private suspend fun perform(call: JsonObject) {
        val text = call["text"]?.jsonPrimitive?.contentOrNull.orEmpty()
        when (call["do"]?.jsonPrimitive?.contentOrNull) {
            "say" -> slate.notify(text)
            "speak" -> {
                slate.notify(text, sound = false)
                speak(text)
            }
            "photo" -> {
                lacks("camera")?.let { throw ActionFailed(it) }
                val taken = shoot()
                slate.link.act("senses.frame") {
                    put("jpeg", Base64.getEncoder().encodeToString(taken))
                    put("why", call["why"]?.jsonPrimitive?.contentOrNull)
                }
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
