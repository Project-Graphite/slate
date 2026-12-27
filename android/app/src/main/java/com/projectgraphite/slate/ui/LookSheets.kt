package com.projectgraphite.slate.ui

import android.content.Intent
import android.net.Uri
import android.provider.Settings
import android.util.Base64
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.COLUMNS
import com.projectgraphite.slate.board.changes
import com.projectgraphite.slate.board.homeIndex
import com.projectgraphite.slate.board.Layout
import com.projectgraphite.slate.board.MARK_PICTURE
import com.projectgraphite.slate.board.MARK_TEXT
import com.projectgraphite.slate.board.OWN_FONT_FILE
import com.projectgraphite.slate.board.PAGE_LOOKS
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.ROWS
import com.projectgraphite.slate.board.Refused
import com.projectgraphite.slate.board.backupText
import com.projectgraphite.slate.board.looking
import com.projectgraphite.slate.board.over
import com.projectgraphite.slate.board.restored
import com.projectgraphite.slate.link.ActionFailed
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.io.IOException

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
        Text("Android lets Slate open itself only if it may show over other apps.", color = LocalPalette.current.muted, style = Type.small)
        TextButton("Allow it", Modifier.fillMaxWidth(), "check") { asked.launch(Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:${context.packageName}"))) }
    }
}

@Serializable
data class PcPicture(val name: String, val path: String)

suspend fun Slate.fetched(action: String, build: JsonObjectBuilder.() -> Unit): String? = try {
    val bytes = Base64.decode(link.act(action, build).jsonPrimitive.content, Base64.DEFAULT)
    withContext(Dispatchers.IO) { pictures.add(bytes) }.also { if (it == null) notify("That is not a picture", false) }
} catch (error: ActionFailed) {
    notify(error.message.orEmpty(), false)
    null
}

@Composable
fun PictureSources(webAction: String, webHint: String, onChoose: (String) -> Unit) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val context = LocalContext.current
    var address by remember { mutableStateOf("") }
    val picked = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { from ->
        if (from != null) slate.scope.launch {
            val id = withContext(Dispatchers.IO) { slate.pictures.add(context, from) }
            if (id == null) slate.notify("That is not a picture", false) else onChoose(id)
        }
    }
    Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), Arrangement.spacedBy(8.dp)) {
        TextButton("This device", Modifier.weight(1f).fillMaxHeight(), "image") { picked.launch("image/*") }
        TextButton("The PC", Modifier.weight(1f).fillMaxHeight(), "monitor") { sheets.open(PcPicturesSheet(onChoose)) }
    }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        TextBox(address, webHint, Modifier.weight(1f), keyboard = KeyboardType.Uri) { address = it }
        TextButton("Get", enabled = address.isNotBlank()) {
            slate.scope.launch { slate.fetched(webAction) { put("url", address.trim()) }?.let(onChoose) }
        }
    }
}

class PcPicturesSheet(private val onChoose: (String) -> Unit) : Sheet("Pictures on the PC") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        asked("There are no pictures in the PC's Pictures folder.") { slate.listed<PcPicture>("look.pictures") }?.forEach { picture ->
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
fun WallpaperChooser(chosen: String, title: String = "Picture behind the page", onChoose: (String) -> Unit) = Titled(title) {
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
            slate.notify(if (works) "The font is ready. Choose “Your own file” as the font" else "That file is not a font", works)
        }
    }
    TextButton("Choose your own font file", Modifier.fillMaxWidth(), "note") { picked.launch("*/*") }
}

@Composable
fun OwnMark(chosen: String, onChoose: (String) -> Unit) {
    var letters by remember { mutableStateOf(chosen.removePrefix(MARK_TEXT).takeIf { it != chosen }.orEmpty()) }
    TextBox(letters, "Or an emoji, or up to three letters", draft = false) { typed ->
        letters = typed.take(8)
        if (letters.isNotBlank()) onChoose(MARK_TEXT + letters.trim())
    }
    PictureSources("look.icon", "Web address, for its icon") { onChoose(MARK_PICTURE + it) }
}

class PageLookSheet(private val id: String) : Sheet("Look of this page") {
    @Composable
    override fun ColumnScope.Content() {
        val store = LocalSlate.current.store
        val board by store.board.collectAsStateWithLifecycle()
        val page = board.pages.firstOrNull { it.id == id } ?: return
        val shown = remember(board.preferences, page.look) { board.preferences.over(page.look) }
        val set = { edit: Map<String, String>.() -> Map<String, String> ->
            store.change { known -> known.pages.first { it.id == id }.let { known.update(it.copy(look = it.look.edit())) } }
        }
        Miniature(shown, Modifier.fillMaxWidth().aspectRatio(1.6f)) { SamplePage(shown) }
        Box(Modifier.padding(top = 8.dp)) { WallpaperChooser(page.look["wallpaper"].orEmpty()) { chosen -> set { if (chosen.isEmpty()) this - "wallpaper" else this + ("wallpaper" to chosen) } } }
        PAGE_LOOKS.filter { it.matters(shown) || page.look.changes(it) }.forEach { setting ->
            Box(Modifier.padding(top = 8.dp)) {
                SettingView(setting, shown, if (page.look.changes(setting)) ({ set { looking(setting, "") } }) else null) { chosen -> set { looking(setting, chosen) } }
            }
        }
        if (page.look.isNotEmpty()) TextButton("As everywhere", Modifier.fillMaxWidth(), "undo") { set { emptyMap() } }
    }
}

private val grids = listOf(4 to ROWS, 6 to 12, COLUMNS to ROWS, 16 to 10, 16 to 12, 20 to 12)

@Composable
fun PageExtras(page: Page) {
    val slate = LocalSlate.current
    val store = slate.store
    val sheets = LocalSheets.current
    val board by store.board.collectAsStateWithLifecycle()
    val change = { edit: (Page) -> Page -> store.change { known -> known.update(edit(known.pages.first { it.id == page.id })) } }
    TextButton("Look of this page", Modifier.fillMaxWidth(), "image") { sheets.open(PageLookSheet(page.id)) }
    val drops = board.dropped?.id == page.id
    TextButton("Make this the home page", Modifier.fillMaxWidth(), "home", enabled = !drops && board.preferences.homePage != page.id) {
        store.change { it.copy(preferences = it.preferences.copy(homePage = page.id)) }
    }
    TextButton(if (drops) "Put this page back in the dock" else "Drop this page from the top", Modifier.fillMaxWidth(), if (drops) "undo" else "arrowDown", enabled = board.pages[board.homeIndex()].id != page.id) {
        store.change { it.copy(preferences = it.preferences.copy(dropPage = if (drops) "" else page.id)) }
    }
    Heading("Grid")
    Options(grids, page.columns to page.rows, { "${it.first} by ${it.second}" }) { (columns, rows) ->
        val sized = page.sized(columns, rows)
        if (sized == null) slate.notify("Move or shrink the widgets first, they do not fit", false) else change { sized }
    }
    if (page.fitted.isNotEmpty()) TextButton("Arrange other screen sizes by themselves again", Modifier.fillMaxWidth(), "refresh") { change { it.copy(fitted = emptyMap()) } }
}

class LayoutsSheet : Sheet("Saved pages and backup") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val store = slate.store
        val context = LocalContext.current
        val palette = LocalPalette.current
        val board by store.board.collectAsStateWithLifecycle()
        var name by remember { mutableStateOf("") }
        val saving = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { to ->
            if (to != null) slate.scope.launch {
                val latest = store.board.value
                try {
                    withContext(Dispatchers.IO) { context.contentResolver.openOutputStream(to, "wt")?.use { it.write(backupText(latest, latest.files(), slate.pictures::bytes).toByteArray()) } }
                    slate.notify("The backup is saved", true)
                } catch (error: IOException) {
                    slate.notify("The backup was not saved: ${error.message}", false)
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
                    if (store.changeUndoably { back.board }) slate.notify("The backup is back", true)
                } catch (error: IOException) {
                    slate.notify("The file could not be read: ${error.message}", false)
                } catch (refused: Refused) {
                    slate.notify(refused.message.orEmpty(), false)
                }
            }
        }
        Heading("Saved pages")
        if (board.saved.isEmpty()) Text("Save the pages you have now under a name, and switch between them.", color = palette.muted)
        board.saved.forEach { layout ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Choice(layout.name, layout.pages == board.pages, Modifier.weight(1f)) { store.changeUndoably { it.copy(pages = layout.pages) } }
                GlyphButton("trash", "Delete ${layout.name}") { store.changeUndoably { it.copy(saved = it.saved - layout) } }
            }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            TextBox(name, "Name", Modifier.weight(1f)) { name = it }
            TextButton(if (board.saved.any { it.name == name.trim() }) "Replace" else "Save", enabled = name.isNotBlank()) {
                store.changeUndoably { known -> known.copy(saved = known.saved.filter { it.name != name.trim() } + Layout(name.trim(), known.pages)) }
                name = ""
            }
        }
        UndoButton(board)
        Heading("Backup")
        Text("Pages, settings, notes, timers and pictures. Passwords and keys are never in it.", color = palette.muted)
        TextButton("Save to a file", Modifier.fillMaxWidth(), "download") { saving.launch("slate-backup.json") }
        TextButton("Bring back from a file", Modifier.fillMaxWidth(), "refresh") { opening.launch(arrayOf("*/*")) }
    }
}
