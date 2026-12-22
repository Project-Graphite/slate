package com.projectgraphite.slate

import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.view.MotionEvent
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import com.projectgraphite.slate.board.Awake
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.ui.Root
import com.projectgraphite.slate.ui.SlateTheme
import kotlinx.coroutines.delay

class MainActivity : ComponentActivity() {
    private val slate by lazy { (application as App).slate }
    private var touched by mutableLongStateOf(0L)
    private var dimmed by mutableStateOf(false)
    private var resting by mutableStateOf(false)
    private var swallowing = false
    private val fastWifi by lazy {
        if (Build.VERSION.SDK_INT < 29) null
        else applicationContext.getSystemService(WifiManager::class.java)?.createWifiLock(WifiManager.WIFI_MODE_FULL_LOW_LATENCY, "slate:link")?.apply { setReferenceCounted(false) }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        WindowCompat.getInsetsController(window, window.decorView).apply {
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            hide(WindowInsetsCompat.Type.systemBars())
        }
        val powers = power()
        setContent {
            val board by slate.store.board.collectAsStateWithLifecycle()
            val power by powers.collectAsStateWithLifecycle(Power())
            val state by slate.link.state.collectAsStateWithLifecycle()
            val pc by slate.link.topics.pc.value.collectAsStateWithLifecycle()
            val preferences = board.preferences
            val pcResting = pc?.resting == true || state is LinkState.Away
            val chargerOff by slate.bridge.chargerOff.collectAsStateWithLifecycle()

            LaunchedEffect(touched, preferences.dimAfter, preferences.dimTo, pcResting, resting) {
                dim(resting, preferences.dimTo)
                if (!resting && preferences.dimAfter > 0) {
                    delay(if (pcResting) 20_000 else preferences.dimAfter * 60_000L)
                    dim(true, preferences.dimTo)
                }
            }
            LaunchedEffect(preferences, power, pcResting, resting, chargerOff) {
                val wanted = when {
                    resting -> power.plugged || power.level > preferences.lowBattery
                    preferences.sleepWithPc && pcResting -> false
                    else -> when (preferences.awake) {
                        Awake.ALWAYS -> true
                        Awake.CHARGING -> power.plugged || chargerOff
                        Awake.NEVER -> false
                    }
                }
                if (wanted) window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                else window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            }
            LaunchedEffect(preferences.kiosk) {
                repeatOnLifecycle(Lifecycle.State.RESUMED) {
                    do {
                        if (hasWindowFocus()) slate.kiosk.apply(this@MainActivity, preferences.kiosk)
                        delay(1_000)
                    } while (preferences.kiosk)
                }
            }
            LaunchedEffect(power.plugged, dimmed) {
                if (power.plugged && !dimmed) fastWifi?.acquire() else fastWifi?.release()
            }
            SlateTheme(preferences) {
                CompositionLocalProvider(LocalSlate provides slate) { Root(board, power, dimmed) { resting = true } }
            }
        }
    }

    override fun onStart() {
        super.onStart()
        slate.bridge.shown()
    }

    override fun onStop() {
        slate.tabletSound.stop()
        slate.bridge.hidden()
        super.onStop()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) slate.bridge.copied()
    }

    override fun onDestroy() {
        fastWifi?.release()
        super.onDestroy()
    }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) {
            swallowing = dimmed
            resting = false
            touched = event.eventTime
        }
        return swallowing || super.dispatchTouchEvent(event)
    }

    private fun dim(on: Boolean, percent: Int) {
        if (dimmed == on) return
        dimmed = on
        window.attributes = window.attributes.apply {
            screenBrightness = if (on) percent / 100f else WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE
        }
    }
}
