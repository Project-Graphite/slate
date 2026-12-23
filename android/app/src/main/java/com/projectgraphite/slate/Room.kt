package com.projectgraphite.slate

import android.content.Context
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import com.projectgraphite.slate.board.Setting
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow

private val sensed = mapOf("nightDark" to Sensor.TYPE_LIGHT, "autoBrightness" to Sensor.TYPE_LIGHT, "nightNear" to Sensor.TYPE_PROXIMITY)

fun Context.offers(setting: Setting) = sensed[setting.key]?.let { getSystemService(SensorManager::class.java).getDefaultSensor(it) != null } ?: true

private fun Context.readings(type: Int): Flow<Pair<Float, Float>> = callbackFlow {
    val sensors = getSystemService(SensorManager::class.java)
    val sensor = sensors.getDefaultSensor(type) ?: return@callbackFlow run { awaitClose { } }
    val listener = object : SensorEventListener {
        override fun onSensorChanged(event: SensorEvent) {
            trySend(event.values[0] to sensor.maximumRange)
        }

        override fun onAccuracyChanged(sensor: Sensor, accuracy: Int) {}
    }
    sensors.registerListener(listener, sensor, SensorManager.SENSOR_DELAY_NORMAL)
    awaitClose { sensors.unregisterListener(listener) }
}

suspend fun Context.watchLight(changed: (Float) -> Unit) = readings(Sensor.TYPE_LIGHT).collect { changed(it.first) }

suspend fun Context.watchHand(came: () -> Unit) {
    var near = true
    readings(Sensor.TYPE_PROXIMITY).collect { (distance, range) ->
        val now = distance < minOf(range, 5f)
        if (now && !near) came()
        near = now
    }
}
