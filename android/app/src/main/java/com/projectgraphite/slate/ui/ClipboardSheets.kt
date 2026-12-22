package com.projectgraphite.slate.ui

import android.content.ClipboardManager
import android.util.Base64
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.SNIPPET_NAME
import com.projectgraphite.slate.link.SNIPPET_TEXT
import com.projectgraphite.slate.link.Snippet
import com.projectgraphite.slate.link.firstLine
import com.projectgraphite.slate.link.fitsName
import com.projectgraphite.slate.link.fitsSnippet
import kotlinx.coroutines.launch
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put

@Composable
private fun clipboardNow() = LocalSlate.current.link.topics.clipboard.value.collectAsStateWithLifecycle().value

@Composable
fun ClipPicture(id: Long, modifier: Modifier = Modifier) {
    val link = LocalSlate.current.link
    val loaded by produceState<Result<ByteArray>?>(null, id) {
        value = null
        value = try {
            Result.success(Base64.decode(link.act("clip.picture").jsonPrimitive.content, Base64.DEFAULT))
        } catch (error: ActionFailed) {
            Result.failure(error)
        }
    }
    val image = remember(loaded) { loaded?.getOrNull()?.let(::decodeImage) }
    if (image != null) Image(image, "Copied picture", modifier, contentScale = ContentScale.Fit)
    else Hint(if (loaded == null) "Getting the picture" else loaded?.exceptionOrNull()?.message ?: "The picture could not be read", modifier)
}

class ClipboardSheet : Sheet("Clipboard") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val clipboard = clipboardNow() ?: return Text("Waiting for the PC", color = palette.muted)
        Heading("Copied on the PC")
        when {
            clipboard.hidden -> Text("The app that copied this marked it private, so Slate does not read it.", color = palette.muted)
            clipboard.text != null -> Choice(clipboard.summary, false, Modifier.fillMaxWidth(), "${clipboard.length} letters") { sheets.open(CopiedTextSheet()) }
            clipboard.picture != null -> ClipPicture(clipboard.picture, Modifier.fillMaxWidth().height(180.dp).clickable(onClickLabel = "Show the picture") { sheets.open(CopiedPictureSheet()) })
            else -> Text(clipboard.summary, color = palette.muted)
        }
        clipboard.text?.takeIf { clipboard.length == it.codePointCount(0, it.length) }?.let { text ->
            TextButton("Copy to this tablet", Modifier.fillMaxWidth(), "download") {
                slate.bridge.copyHere(text)
                slate.notify("Copied to this tablet", true)
            }
        }
        TextButton("Send this tablet's clipboard", Modifier.fillMaxWidth(), "send", onClick = slate.bridge::sendClipboard)
        TextButton("Copy text to the PC", Modifier.fillMaxWidth(), "copy") { sheets.open(SendTextSheet()) }
        Heading("Snippets")
        if (clipboard.snippets.isEmpty()) Text("Saved snippets stay on the PC. Tap one to paste it into the window in front.", color = palette.muted)
        clipboard.snippets.forEach { snippet ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Choice(snippet.name, false, Modifier.weight(1f), firstLine(snippet.text)) { slate.act("clip.paste") { put("name", snippet.name) } }
                GlyphButton("edit", "Edit ${snippet.name}") { sheets.open(SnippetSheet(snippet)) }
            }
        }
        if (clipboard.savable) TextButton("Save what is copied", Modifier.fillMaxWidth(), "download") { sheets.open(SaveCopiedSheet()) }
        TextButton("New snippet", Modifier.fillMaxWidth(), "plus") { sheets.open(SnippetSheet(null)) }
    }
}

class CopiedTextSheet : Sheet("Copied text", wide = true) {
    @Composable
    override fun ColumnScope.Content() {
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val clipboard = clipboardNow()
        val text = clipboard?.text ?: return Text("The text is no longer on the PC's clipboard.", color = palette.muted)
        if (clipboard.savable) TextButton("Save as a snippet", Modifier.fillMaxWidth(), "download") { sheets.open(SaveCopiedSheet()) }
        if (clipboard.length > text.codePointCount(0, text.length)) Text("Only the start of ${clipboard.length} letters is shown.", color = palette.muted, style = Type.small)
        Text(text, style = Type.body)
    }
}

class CopiedPictureSheet : Sheet("Copied picture", wide = true) {
    @Composable
    override fun ColumnScope.Content() {
        val picture = clipboardNow()?.picture ?: return Text("The picture is no longer on the PC's clipboard.", color = LocalPalette.current.muted)
        ClipPicture(picture, Modifier.fillMaxWidth())
    }
}

class SendTextSheet : Sheet("Copy to the PC") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val context = LocalContext.current
        val scope = rememberCoroutineScope()
        var text by remember { mutableStateOf("") }
        TextBox(text, "Text to copy", lines = 8) { text = it }
        TextButton("Use this tablet's clipboard", Modifier.fillMaxWidth(), "clipboard") {
            val copied = context.getSystemService(ClipboardManager::class.java).primaryClip?.getItemAt(0)?.coerceToText(context)?.toString()
            if (copied.isNullOrEmpty()) slate.notify("There is no text on this tablet's clipboard") else text = copied
        }
        if (text.isNotEmpty() && !fitsSnippet(text)) Text("That is over $SNIPPET_TEXT letters, which is too long.", color = LocalPalette.current.danger)
        TextButton("Copy to the PC", Modifier.fillMaxWidth(), "send", strong = true, enabled = fitsSnippet(text)) {
            scope.launch { if (slate.perform("clip.copy") { put("text", text) }) sheets.back() }
        }
    }
}

class SaveCopiedSheet : Sheet("Save as a snippet") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val scope = rememberCoroutineScope()
        val known = clipboardNow()?.snippets.orEmpty()
        var name by remember { mutableStateOf("") }
        TextBox(name, "Name") { name = it.take(SNIPPET_NAME) }
        if (known.any { it.name == name.trim() }) Text("This replaces the snippet with that name.", color = LocalPalette.current.muted)
        TextButton("Save what is copied", Modifier.fillMaxWidth(), "check", strong = true, enabled = fitsName(name)) {
            scope.launch { if (slate.perform("clip.save") { put("name", name.trim()) }) sheets.back() }
        }
    }
}

class SnippetSheet(private val snippet: Snippet?) : Sheet(snippet?.name ?: "New snippet") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val scope = rememberCoroutineScope()
        val known = clipboardNow()?.snippets.orEmpty()
        var name by remember { mutableStateOf(snippet?.name.orEmpty()) }
        var text by remember { mutableStateOf(snippet?.text.orEmpty()) }
        if (snippet != null) TextButton("Paste into the window in front", Modifier.fillMaxWidth(), "send") { slate.act("clip.paste") { put("name", snippet.name) } }
        Heading("Name")
        TextBox(name, "Name") { name = it.take(SNIPPET_NAME) }
        Heading("Text")
        TextBox(text, "Text", lines = 8) { text = it }
        if (name.trim() != snippet?.name && known.any { it.name == name.trim() }) Text("This replaces the snippet with that name.", color = LocalPalette.current.muted)
        if (text.isNotEmpty() && !fitsSnippet(text)) Text("That is over $SNIPPET_TEXT letters, which is too long.", color = LocalPalette.current.danger)
        TextButton("Save", Modifier.fillMaxWidth(), "check", strong = true, enabled = fitsName(name) && fitsSnippet(text)) {
            scope.launch {
                val saved = slate.perform("clip.save") {
                    put("name", name.trim())
                    put("text", text)
                }
                if (saved && snippet != null && snippet.name != name.trim()) slate.perform("clip.forget") { put("name", snippet.name) }
                if (saved) sheets.back()
            }
        }
        if (snippet != null) HoldButton("Hold to remove", Modifier.fillMaxWidth(), "trash") {
            scope.launch { if (slate.perform("clip.forget") { put("name", snippet.name) }) sheets.back() }
        }
    }
}
