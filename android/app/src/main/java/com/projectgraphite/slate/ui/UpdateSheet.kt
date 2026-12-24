package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.BuildConfig
import com.projectgraphite.slate.LocalSlate

class UpdateSheet(private val version: String) : Sheet("Update Slate on this device") {
    @Composable
    override fun ColumnScope.Content() {
        val update = LocalSlate.current.appUpdate
        val running by update.running.collectAsStateWithLifecycle()
        Text("The PC has Slate $version, and this device has ${BuildConfig.VERSION_NAME}. The PC hands the new one over.")
        Text("Android may ask once whether Slate may install apps. Slate opens again by itself when it may show over other apps, otherwise open it again.", color = LocalPalette.current.muted)
        TextButton(if (running) "Updating" else "Update now", Modifier.fillMaxWidth(), "download", strong = true, enabled = !running, onClick = update::start)
    }
}