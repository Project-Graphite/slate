package com.projectgraphite.slate

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.provider.Settings

class Boot : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val wanted = intent.action == Intent.ACTION_MY_PACKAGE_REPLACED || intent.action == Intent.ACTION_BOOT_COMPLETED && (context.applicationContext as App).slate.store.board.value.preferences.startOnBoot
        if (wanted && Settings.canDrawOverlays(context)) {
            context.startActivity(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }
}
