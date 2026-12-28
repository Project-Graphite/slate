package com.projectgraphite.slate.library

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageInstaller
import android.os.Build
import android.util.Log
import androidx.core.content.ContextCompat
import androidx.core.content.IntentCompat
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.tools.CardButton
import com.projectgraphite.slate.tools.CardEvent
import com.projectgraphite.slate.tools.NoticeCard
import com.projectgraphite.slate.ui.UpdateSheet
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.ReceiveChannel
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import java.io.EOFException
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream

fun InputStream.copyExactly(to: OutputStream, size: Long) {
    val part = ByteArray(64 * 1024)
    var left = size
    while (left > 0) {
        val read = read(part, 0, minOf(left, part.size.toLong()).toInt())
        if (read < 0) throw EOFException("Incomplete update. Try again")
        to.write(part, 0, read)
        left -= read
    }
}

class AppUpdate(private val context: Context, private val slate: Slate) {
    private val questions = Channel<Intent>(Channel.CONFLATED)
    val asking: ReceiveChannel<Intent> = questions
    private val busy = MutableStateFlow(false)
    val running: StateFlow<Boolean> = busy
    private var offered = ""
    @Volatile private var asked: Int? = null

    fun offer(version: String) {
        if (version == offered) return
        offered = version
        val card = NoticeCard("Slate $version is ready for this device", "Get the update from your PC. Tap for details.", tag = "update", opens = true, lasts = true, buttons = listOf(CardButton("Update now")))
        slate.cards.say(card) { event ->
            if (event == CardEvent.Opened) slate.sheets.open(UpdateSheet(version))
            if (event is CardEvent.Pressed) start()
            true
        }
    }

    fun start() {
        if (!busy.compareAndSet(false, true)) return
        slate.scope.launch {
            try {
                do {
                    val mayInstall = context.packageManager.canRequestPackageInstalls()
                    val why = settle(withContext(Dispatchers.IO) { fetch() })
                    val allowedNow = why != null && !mayInstall && context.packageManager.canRequestPackageInstalls()
                    if (why != null && !allowedNow) slate.notify(why, false)
                } while (allowedNow)
            } catch (error: ActionFailed) {
                slate.notify(error.message.orEmpty(), false)
            } catch (error: IOException) {
                slate.notify(slate.link.why(error), false)
            } finally {
                asked = null
                busy.value = false
                slate.kiosk.aside = false
            }
        }
    }

    fun returned() {
        val unanswered = asked ?: return
        asked = null
        try {
            context.packageManager.packageInstaller.abandonSession(unanswered)
        } catch (error: SecurityException) {
            Log.i("Slate", "The update was answered already", error)
        }
    }

    private suspend fun fetch(): Int = slate.link.stream("app").use { from ->
        val size = from.reply.getValue("size").jsonPrimitive.long
        val installer = context.packageManager.packageInstaller
        val id = installer.createSession(PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
            setAppPackageName(context.packageName)
            setSize(size)
            if (Build.VERSION.SDK_INT >= 31) setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        })
        try {
            installer.openSession(id).use { session ->
                session.openWrite("Slate.apk", 0, size).use { to ->
                    from.input.copyExactly(to, size)
                    session.fsync(to)
                }
            }
        } catch (error: IOException) {
            installer.abandonSession(id)
            throw error
        }
        id
    }

    private suspend fun settle(id: Int): String? = callbackFlow {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
                    PackageInstaller.STATUS_PENDING_USER_ACTION -> IntentCompat.getParcelableExtra(intent, Intent.EXTRA_INTENT, Intent::class.java)?.let {
                        asked = id
                        questions.trySend(it)
                    }
                    PackageInstaller.STATUS_SUCCESS -> trySend(null)
                    PackageInstaller.STATUS_FAILURE_ABORTED -> trySend("Allow the update on this device and try again")
                    else -> trySend(intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE) ?: "Android did not install the update")
                }
            }
        }
        val answer = "${context.packageName}.UPDATED"
        ContextCompat.registerReceiver(context, receiver, IntentFilter(answer), ContextCompat.RECEIVER_NOT_EXPORTED)
        val told = PendingIntent.getBroadcast(context, id, Intent(answer).setPackage(context.packageName), PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0)
        context.packageManager.packageInstaller.openSession(id).use { it.commit(told.intentSender) }
        awaitClose { context.unregisterReceiver(receiver) }
    }.first()
}