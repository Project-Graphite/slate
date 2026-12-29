package com.projectgraphite.slate.ui

import android.content.Intent
import android.net.Uri
import android.provider.Settings
import android.util.Base64
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.MARK_PICTURE
import com.projectgraphite.slate.board.MARK_TEXT
import com.projectgraphite.slate.board.OWN_FONT_FILE
import com.projectgraphite.slate.board.Refused
import com.projectgraphite.slate.board.backupText
import com.projectgraphite.slate.board.over
import com.projectgraphite.slate.board.restored
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.widgets.icon
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.io.IOException
import kotlinx.coroutines.flow.filter

private const val UNLOCKED_FOR = 120_000L
const val SETTINGS_PIN = "settings"

@Composable
fun rememberGuard(): (() -> Unit) -> Unit {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    return { then ->
        if (slate.kiosk.guards(SETTINGS_PIN) && System.currentTimeMillis() - slate.unlockedAt > UNLOCKED_FOR) sheets.open(PinSheet(then)) else then()
    }
}

class PinSheet(private val then: () -> Unit) : Sheet("Enter the PIN") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        var pin by remember { mutableStateOf("") }
        TextBox(pin, "PIN", keyboard = KeyboardType.NumberPassword) { typed ->
            pin = typed
            if (slate.kiosk.unlocks(typed, SETTINGS_PIN)) {
                slate.unlockedAt = System.currentTimeMillis()
                sheets.back()
                then()
            }
        }
    }
}

class SettingsPinSheet : Sheet("PIN for settings and editing") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        var pin by remember { mutableStateOf("") }
        var set by remember { mutableStateOf(slate.kiosk.guards(SETTINGS_PIN)) }
        if (set) HoldButton("Hold to remove the PIN", Modifier.fillMaxWidth(), "lock") {
            slate.kiosk.setPin("", SETTINGS_PIN)
            set = false
        } else {
            TextBox(pin, "4 to 8 digits", keyboard = KeyboardType.NumberPassword) { typed -> pin = typed.filter(Char::isDigit).take(8) }
            TextButton("Set the PIN", Modifier.fillMaxWidth(), "lock", enabled = pin.length >= 4) {
                slate.kiosk.setPin(pin, SETTINGS_PIN)
                slate.unlockedAt = System.currentTimeMillis()
                pin = ""
                set = true
            }
        }
    }
}

@Composable
fun StartOnBoot() {
    val context = LocalContext.current
    val on = LocalSlate.current.store.board.collectAsStateWithLifecycle().value.preferences.startOnBoot
    var allowed by remember { mutableStateOf(Settings.canDrawOverlays(context)) }
    val asked = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { allowed = Settings.canDrawOverlays(context) }
    if (on && !allowed) {
        Text("Allow Slate to display over other apps so it can open automatically.", color = LocalPalette.current.muted, style = Type.small)
        TextButton("Allow it", Modifier.fillMaxWidth(), "check") { asked.launch(Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:${context.packageName}"))) }
    }
}

@Serializable
data class PcPicture(val name: String, val path: String)

suspend fun Slate.fetched(action: String, build: JsonObjectBuilder.() -> Unit): String? = try {
    val bytes = Base64.decode(link.act(action, build).jsonPrimitive.content, Base64.DEFAULT)
    withContext(Dispatchers.IO) { pictures.add(bytes) }.also { if (it == null) notify("Not a picture", false) }
} catch (error: ActionFailed) {
    notify(error.message.orEmpty(), false)
    null
}

@Composable
fun PictureSources(webAction: String, webHint: String, onChoose: (String) -> Unit) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val context = LocalContext.current
    var address by remember { mutableStateOf<String?>(null) }
    val picked = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { from ->
        if (from != null) slate.scope.launch {
            val id = withContext(Dispatchers.IO) { slate.pictures.add(context, from) }
            if (id == null) slate.notify("Not a picture", false) else onChoose(id)
        }
    }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        Source("This device", "tablet") { picked.launch("image/*") }
        Source("The PC", "monitor") { sheets.open(PcPicturesSheet(onChoose)) }
        Source("Web", "link", address != null) { address = if (address == null) "" else null }
    }
    address?.let { typed ->
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            TextBox(typed, webHint, Modifier.weight(1f), keyboard = KeyboardType.Uri) { address = it }
            TextButton("Get", enabled = typed.isNotBlank()) {
                slate.scope.launch { slate.fetched(webAction) { put("url", typed.trim()) }?.let(onChoose) }
            }
        }
    }
}

@Composable
private fun RowScope.Source(name: String, icon: String, open: Boolean = false, onClick: () -> Unit) {
    val palette = LocalPalette.current
    val ink = if (open) palette.onInk else palette.ink
    Column(
        Modifier.weight(1f).height(64.dp).clip(ControlShape).background(if (open) palette.accent else palette.raised).clickable(role = Role.Button, onClick = rememberPress(onClick)),
        Arrangement.spacedBy(5.dp, Alignment.CenterVertically), Alignment.CenterHorizontally,
    ) {
        Glyph(icon, tint = ink, size = 20.dp)
        Line(name, style = Type.label, color = ink)
    }
}

class PcPicturesSheet(private val onChoose: (String) -> Unit) : Sheet("Pictures on the PC") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        asked("No pictures in the PC's Pictures folder.") { slate.listed<PcPicture>("look.pictures") }?.forEach { picture ->
            Choice(picture.name, null, Modifier.fillMaxWidth()) {
                slate.scope.launch {
                    slate.fetched("look.picture") { put("path", picture.path) }?.let {
                        onChoose(it)
                        sheets.back()
                    }
                }
            }
        }
    }
}

@Composable
fun WallpaperChooser(chosen: String, title: String = "Wallpaper", onChoose: (String) -> Unit) = Titled(title) {
    PictureSources("look.web", "Address of a picture", onChoose)
    if (chosen.isNotEmpty()) TextButton("No picture", Modifier.fillMaxWidth(), "close") { onChoose("") }
}

@Composable
fun FontChooser() {
    val slate = LocalSlate.current
    val context = LocalContext.current
    val picked = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { from ->
        if (from != null) slate.scope.launch {
            if (!slate.link.synced) return@launch slate.sync.away()
            val works = withContext(Dispatchers.IO) { context.contentResolver.openInputStream(from)?.use { slate.pictures.typeface(it.readBytes()) } == true }
            if (works) slate.sync.offer(OWN_FONT_FILE)
            slate.notify(if (works) "Font ready. Choose “Your own file” as the font" else "Not a font", works)
        }
    }
    TextButton("Choose your own font file", Modifier.fillMaxWidth(), "note") { picked.launch("*/*") }
}

@Composable
fun OwnMark(chosen: String, onChoose: (String) -> Unit) {
    LetterMark(chosen, onChoose)
    PictureMark(onChoose)
}

@Composable
fun LetterMark(chosen: String, onChoose: (String) -> Unit) {
    var letters by remember { mutableStateOf(chosen.removePrefix(MARK_TEXT).takeIf { it != chosen }.orEmpty()) }
    TextBox(letters, "Emoji or up to three letters", draft = false) { typed ->
        letters = typed.take(8)
        if (letters.isNotBlank()) onChoose(MARK_TEXT + letters.trim())
    }
}

@Composable
fun PictureMark(onChoose: (String) -> Unit) = Column(verticalArrangement = Arrangement.spacedBy(10.dp)) { PictureSources("look.icon", "Website address for the icon") { onChoose(MARK_PICTURE + it) } }

@Composable
fun Backup() {
    val slate = LocalSlate.current
    val store = slate.store
    val context = LocalContext.current
    val saving = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { to ->
        if (to != null) slate.scope.launch {
            val latest = store.board.value
            try {
                withContext(Dispatchers.IO) { context.contentResolver.openOutputStream(to, "wt")?.use { it.write(backupText(latest, latest.files(), slate.pictures::bytes).toByteArray()) } }
                slate.notify("Backup saved", true)
            } catch (error: IOException) {
                slate.notify("Backup not saved: ${error.message}", false)
            }
        }
    }
    val opening = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { from ->
        if (from != null) slate.scope.launch {
            try {
                val text = withContext(Dispatchers.IO) { context.contentResolver.openInputStream(from)?.use { it.readBytes().decodeToString() }.orEmpty() }
                val back = restored(text, store.board.value)
                if (!slate.link.synced) return@launch slate.sync.away()
                withContext(Dispatchers.IO) { back.files.forEach(slate.pictures::put) }
                if (store.changeUndoably { back.board }) slate.notify("Backup restored", true)
            } catch (error: IOException) {
                slate.notify("Couldn't read file: ${error.message}", false)
            } catch (refused: Refused) {
                slate.notify(refused.message.orEmpty(), false)
            }
        }
    }
    Titled("Backup") {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton("Save", Modifier.weight(1f), "download") { saving.launch("slate-backup.json") }
            TextButton("Restore", Modifier.weight(1f), "refresh") { opening.launch(arrayOf("*/*")) }
        }
        Text("Includes pages, settings, notes, timers and pictures. Passwords and keys are always excluded.", color = LocalPalette.current.muted, style = Type.small)
    }
}
