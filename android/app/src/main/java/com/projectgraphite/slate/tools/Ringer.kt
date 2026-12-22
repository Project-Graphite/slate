package com.projectgraphite.slate.tools

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.media.RingtoneManager
import android.os.Build
import android.provider.Settings
import com.projectgraphite.slate.App
import com.projectgraphite.slate.MainActivity
import com.projectgraphite.slate.R
import com.projectgraphite.slate.board.Tone
import com.projectgraphite.slate.link.LinkState
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.put
import java.time.ZoneId

private const val STOP = "com.projectgraphite.slate.STOP"

private fun Context.broadcast(code: Int, intent: Intent) = PendingIntent.getBroadcast(this, code, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

private fun Context.opening() = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)

fun Context.mayBeExact() = Build.VERSION.SDK_INT < 31 || getSystemService(AlarmManager::class.java).canScheduleExactAlarms()

fun Context.remindAt(time: Long?) {
    val alarms = getSystemService(AlarmManager::class.java)
    val ring = broadcast(1, Intent(this, Ringer::class.java))
    when {
        time == null -> alarms.cancel(ring)
        mayBeExact() -> alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, time, ring)
        else -> alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, time, ring)
    }
}

fun Context.wakeAt(time: Long?) {
    val alarms = getSystemService(AlarmManager::class.java)
    val ring = broadcast(0, Intent(this, Ringer::class.java))
    when {
        time == null -> alarms.cancel(ring)
        mayBeExact() -> alarms.setAlarmClock(AlarmManager.AlarmClockInfo(time, opening()), ring)
        else -> alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, time, ring)
    }
}

fun Context.quiet(title: String) = getSystemService(NotificationManager::class.java).cancel(title.hashCode())

private fun Context.announce(ring: Ring, ownTone: Boolean) {
    val notifications = getSystemService(NotificationManager::class.java)
    val channel = if (!ring.sound || ownTone) "quiet" else if (ring.insists) "alarm" else "timer"
    notifications.createNotificationChannel(
        NotificationChannel(channel, mapOf("quiet" to "Silent timers", "alarm" to "Alarms", "timer" to "Timers")[channel], NotificationManager.IMPORTANCE_HIGH).apply {
            if (ring.sound && !ownTone) setSound(
                RingtoneManager.getDefaultUri(if (ring.insists) RingtoneManager.TYPE_ALARM else RingtoneManager.TYPE_NOTIFICATION),
                AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ALARM).build(),
            )
            else setSound(null, null)
        },
    )
    val built = Notification.Builder(this, channel)
        .setSmallIcon(R.mipmap.ic_launcher)
        .setContentTitle(ring.title)
        .setContentText(ring.text)
        .setCategory(Notification.CATEGORY_ALARM)
        .setContentIntent(opening())
        .setAutoCancel(true)
        .addAction(Notification.Action.Builder(null, "Stop", broadcast(ring.title.hashCode(), Intent(this, Ringer::class.java).setAction(STOP).putExtra("title", ring.title))).build())
    if (ring.insists) built.setFullScreenIntent(opening(), true)
    notifications.notify(ring.title.hashCode(), built.build().apply { if (ring.insists) flags = flags or Notification.FLAG_INSISTENT })
}

class Ringer : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == STOP) return context.quiet(intent.getStringExtra("title").orEmpty())
        val slate = (context.applicationContext as App).slate
        if (intent.action == Intent.ACTION_BOOT_COMPLETED && slate.store.board.value.preferences.startOnBoot && Settings.canDrawOverlays(context)) {
            context.startActivity(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
        val pending = goAsync()
        slate.scope.launch {
            var rings = emptyList<Ring>()
            slate.store.change { board ->
                val now = System.currentTimeMillis()
                val (tools, due) = board.tools.due(now, ZoneId.systemDefault())
                val (reminded, more) = board.copy(tools = tools).reminded(now, ZoneId.systemDefault())
                rings = due + more
                reminded
            }
            context.wakeAt(slate.store.board.value.tools.next())
            context.remindAt(slate.store.board.value.reminderAt(System.currentTimeMillis()))
            val preferences = slate.store.board.value.preferences
            rings.forEach {
                val ownTone = !it.insists && preferences.toneTimer != Tone.OFF
                context.announce(it, ownTone)
                if (it.sheet) slate.ringing(it) else slate.notify(it.text)
                if (ownTone && it.sound) repeat(3) { play(preferences.toneTimer, preferences.volume) }
            }
            val forPc = rings.filter { it.tell || it.then != null }
            if (forPc.isNotEmpty()) {
                slate.link.start()
                if (withTimeoutOrNull(6_000) { slate.link.state.first { it is LinkState.Connected } } == null) {
                    slate.notify("The PC was not reached for ${forPc.joinToString { it.title }}", false)
                } else forPc.forEach { ring ->
                    if (ring.tell) slate.perform("notice.show") { put("text", "${ring.title}: ${ring.text}") }
                    ring.then?.let { action -> slate.attempt(action) {}?.let { slate.notify(it, false) } }
                }
                slate.link.stop()
            }
            delay(800)
            pending.finish()
        }
    }
}
