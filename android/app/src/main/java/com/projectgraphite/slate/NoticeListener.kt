package com.projectgraphite.slate

import android.app.Notification
import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import androidx.core.app.NotificationManagerCompat

fun Context.mayListen() = packageName in NotificationManagerCompat.getEnabledListenerPackages(this)

fun listenerComponent(context: Context) = ComponentName(context, NoticeListener::class.java)

class NoticeListener : NotificationListenerService() {
    private val bridge get() = (application as App).slate.bridge

    override fun onListenerConnected() = bridge.listen()

    override fun onListenerDisconnected() = bridge.listen()

    override fun onNotificationPosted(posted: StatusBarNotification) {
        val notification = posted.notification
        val extras = notification.extras
        val app = try {
            packageManager.getApplicationLabel(packageManager.getApplicationInfo(posted.packageName, 0)).toString()
        } catch (_: PackageManager.NameNotFoundException) {
            posted.packageName
        }
        bridge.forward(
            TabletNotice(
                key = posted.key,
                packageName = posted.packageName,
                app = app,
                title = extras.getCharSequence(Notification.EXTRA_TITLE)?.toString().orEmpty(),
                text = (extras.getCharSequence(Notification.EXTRA_BIG_TEXT) ?: extras.getCharSequence(Notification.EXTRA_TEXT))?.toString().orEmpty(),
                passing = posted.isOngoing || notification.flags and Notification.FLAG_GROUP_SUMMARY != 0,
            ),
        )
    }
}
