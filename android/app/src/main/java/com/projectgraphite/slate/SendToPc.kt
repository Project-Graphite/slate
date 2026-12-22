package com.projectgraphite.slate

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.os.Bundle
import android.widget.Toast
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.fitsSnippet
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.put

class SendToPc : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val text = intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)?.toString().orEmpty()
        if (!fitsSnippet(text)) return done("There is no text here that the PC can take")
        AlertDialog.Builder(this)
            .setTitle("Send to PC?")
            .setMessage(text.take(200))
            .setPositiveButton("Send") { _, _ -> send(text) }
            .setNegativeButton("Cancel") { _, _ -> finish() }
            .setOnCancelListener { finish() }
            .show()
    }

    private fun send(text: String) {
        val slate = (application as App).slate
        slate.scope.launch {
            slate.link.start()
            try {
                withTimeoutOrNull(8_000) { slate.link.state.first { it is LinkState.Connected } }
                slate.link.act("clip.copy") { put("text", text) }
                done("Sent to the PC")
            } catch (failed: ActionFailed) {
                done(failed.message.orEmpty())
            } finally {
                slate.link.stop()
            }
        }
    }

    private fun done(said: String) {
        Toast.makeText(applicationContext, said, Toast.LENGTH_SHORT).show()
        finish()
    }
}
