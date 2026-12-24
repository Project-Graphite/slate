package com.projectgraphite.slate

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Intent

private const val CHANNEL = "waiting"

class Waiting : Service() {
    override fun onBind(intent: Intent?) = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        getSystemService(NotificationManager::class.java).createNotificationChannel(NotificationChannel(CHANNEL, "While the screen is off", NotificationManager.IMPORTANCE_MIN))
        startForeground(1, Notification.Builder(this, CHANNEL).setSmallIcon(R.drawable.ic_mark).setContentTitle("Connected to the PC while the screen is off").build())
        return START_NOT_STICKY
    }
}
