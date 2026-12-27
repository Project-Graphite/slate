package com.projectgraphite.slate.ui

import android.content.Intent
import android.net.Uri
import android.os.SystemClock
import android.provider.Settings
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.tools.CardButton
import com.projectgraphite.slate.tools.CardEvent
import com.projectgraphite.slate.tools.CardTone
import com.projectgraphite.slate.tools.NoticeCard
import kotlinx.coroutines.delay
import java.time.Instant
import java.time.ZoneId

private const val JUST_STARTED = 5 * 60_000L
private const val LATE_EVENING = 22 * 60 + 30
private const val EARLY_MORNING = 4 * 60
private const val READ = 30_000L

enum class Offer { BOOT, NIGHT }

fun Preferences.offer(running: Long, minute: Int): Offer? = when {
    locked || kiosk -> null
    Offer.BOOT.name !in offered && !startOnBoot && running < JUST_STARTED -> Offer.BOOT
    Offer.NIGHT.name !in offered && !nightAt && !nightDark && nightAway == 0 && (minute >= LATE_EVENING || minute < EARLY_MORNING) -> Offer.NIGHT
    else -> null
}

fun Preferences.answered(offer: Offer, yes: Boolean) = copy(
    offered = offered - offer.name + offer.name,
    startOnBoot = startOnBoot || yes && offer == Offer.BOOT,
    nightAt = nightAt || yes && offer == Offer.NIGHT,
)

private fun Offer.card(preferences: Preferences) = when (this) {
    Offer.BOOT -> NoticeCard("Open Slate when this device starts?", "Then it is here after a restart without a tap.", CardTone.ASKS, icon = "power")
    Offer.NIGHT -> NoticeCard(
        "Show only a dim clock at night?", "From ${preferences.nightFrom} until ${preferences.nightTo} the screen is dark but for the time. A touch brings your page back.", CardTone.ASKS, icon = "moon",
    )
}.copy(tag = "offer:$name", lasts = true, buttons = listOf(CardButton("Yes"), CardButton("No")))

@Composable
fun Offers(preferences: Preferences, free: Boolean) {
    val slate = LocalSlate.current
    val context = LocalContext.current
    val games by slate.link.topics.games.value.collectAsStateWithLifecycle()
    val clocks by slate.link.topics.pad.timers.value.collectAsStateWithLifecycle()
    val now = Instant.ofEpochMilli(rememberTick(60_000)).atZone(ZoneId.systemDefault())
    val offer = if (!free || games?.running != null || clocks?.pomodoro?.running == true || slate.playing) null
    else preferences.offer(SystemClock.elapsedRealtime(), now.hour * 60 + now.minute)
    var read by remember { mutableStateOf<Offer?>(null) }
    LaunchedEffect(offer) {
        read?.takeIf { it != offer && it.name !in preferences.offered }?.let { past -> slate.prefer { answered(past, false) } }
        read = null
        slate.cards.keep("offer", if (offer == null) emptyMap() else mapOf(offer.card(preferences) to { event: CardEvent ->
            val yes = event == CardEvent.Pressed(0)
            slate.prefer { answered(offer, yes) }
            if (yes && offer == Offer.BOOT && !Settings.canDrawOverlays(context)) context.startActivity(Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:${context.packageName}")))
            true
        }))
        if (offer == null) return@LaunchedEffect
        delay(READ)
        read = offer
    }
}
