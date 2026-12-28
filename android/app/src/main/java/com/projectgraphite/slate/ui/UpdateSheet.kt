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
        Text("This PC can send Slate $version to your device, which currently runs ${BuildConfig.VERSION_NAME}.")
        Text("Android may ask for permission to install apps. Slate reopens automatically if it can display over other apps. Otherwise, reopen Slate after the update.", color = LocalPalette.current.muted)
        TextButton(if (running) "Updating" else "Update now", Modifier.fillMaxWidth(), "download", strong = true, enabled = !running, onClick = update::start)
    }
}