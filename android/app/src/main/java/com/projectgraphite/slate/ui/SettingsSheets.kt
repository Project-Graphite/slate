package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.BuildConfig
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.BRIDGE
import com.projectgraphite.slate.board.CARDS
import com.projectgraphite.slate.board.DEVICE
import com.projectgraphite.slate.board.Face
import com.projectgraphite.slate.board.HERE
import com.projectgraphite.slate.board.LAYOUT
import com.projectgraphite.slate.board.LOOKS
import com.projectgraphite.slate.board.PAGES
import com.projectgraphite.slate.board.PICTURE
import com.projectgraphite.slate.board.Part
import com.projectgraphite.slate.board.RARE
import com.projectgraphite.slate.board.RESULTS
import com.projectgraphite.slate.board.SCREEN
import com.projectgraphite.slate.board.SOUNDS
import com.projectgraphite.slate.board.STYLES
import com.projectgraphite.slate.board.Setting
import com.projectgraphite.slate.board.TEXT
import com.projectgraphite.slate.board.Tone
import com.projectgraphite.slate.board.defaultBoard
import com.projectgraphite.slate.board.over
import com.projectgraphite.slate.board.settings
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.Route
import com.projectgraphite.slate.offers
import com.projectgraphite.slate.tools.play
import com.projectgraphite.slate.widgets.ago
import kotlinx.coroutines.launch

private const val AUTOMATIONS = "Automations"

private class Area(val title: String, val icon: String, val about: String)

private val areas = listOf(
    Area(LOOKS, "sun", "Colours, text, cards and picture"),
    Area(PAGES, "dashboard", "Dock, turning pages and layouts"),
    Area(SCREEN, "moon", "Always-on display, night clock and battery"),
    Area(SOUNDS, "bell", "Results, sounds and notifications"),
    Area(AUTOMATIONS, "sparkle", "Senses and rules"),
    Area(DEVICE, "tablet", "Connection, mods, lock and language"),
    Area(RARE, "settings", "Most people leave these as they are"),
)

@Composable
private fun linkText(state: LinkState) = when (state) {
    is LinkState.Connected -> "Connected to ${state.pc} ${state.route.how}"
    is LinkState.Away -> "${state.pc} is away. ${state.reason}"
    is LinkState.Connecting -> "Connecting to ${state.pc}"
    LinkState.Unpaired -> "No PC is paired"
}

class SettingsSheet : Sheet("Settings", wide = true, scrolls = false) {
    private var area by mutableStateOf(areas.first())
    private var query by mutableStateOf("")

    @Composable
    override fun ColumnScope.Content() {
        val sheets = LocalSheets.current
        val narrow = LocalConfiguration.current.screenWidthDp < 600
        val sought = query.trim()
        Row(Modifier.fillMaxWidth().weight(1f), Arrangement.spacedBy(24.dp)) {
            Column(
                (if (narrow) Modifier.weight(1f) else Modifier.width(210.dp)).fillMaxHeight().verticalScroll(rememberScrollState()).padding(bottom = 24.dp),
                Arrangement.spacedBy(if (narrow) 10.dp else 4.dp),
            ) {
                TextBox(query, "Search settings", draft = false) { query = it }
                if (narrow && sought.isNotEmpty()) Found(sought)
                else areas.forEach { one ->
                    if (narrow) Choice(one.title, null, Modifier.fillMaxWidth(), one.about) { sheets.open(AreaSheet(one.title)) }
                    else AreaTab(one, sought.isEmpty() && one == area) {
                        query = ""
                        area = one
                    }
                }
            }
            if (!narrow) key(area, sought.isEmpty()) {
                Column(Modifier.weight(1f).fillMaxHeight().verticalScroll(rememberScrollState()).padding(bottom = 24.dp), Arrangement.spacedBy(10.dp)) {
                    if (sought.isEmpty()) AreaContent(area.title) else Found(sought)
                }
            }
        }
    }
}

private class AreaSheet(private val area: String) : Sheet(area) {
    @Composable
    override fun ColumnScope.Content() = AreaContent(area)
}

@Composable
private fun AreaTab(area: Area, on: Boolean, onClick: () -> Unit) {
    val palette = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(ControlShape).background(if (on) palette.raised else palette.surface)
            .selectable(on, role = Role.Tab, onClick = rememberPress(onClick)).padding(horizontal = 12.dp, vertical = 8.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        Glyph(area.icon, tint = if (on) palette.ink else palette.muted, size = 20.dp)
        Text(area.title, color = if (on) palette.ink else palette.muted, style = Type.strong)
    }
}

@Composable
private fun Parts(shown: List<Setting>, around: @Composable (Part, @Composable () -> Unit) -> Unit) {
    val slate = LocalSlate.current
    val store = slate.store
    val context = LocalContext.current
    val board by store.board.collectAsStateWithLifecycle()
    shown.filter(context::offers).groupBy { it.part }.forEach { (part, all) ->
        around(part) {
            SettingCard(all, board.preferences) { setting, chosen ->
                store.change { it.copy(preferences = setting.write(it.preferences, chosen)) }
                if (setting.key.startsWith("tone")) slate.scope.launch { play(Tone.valueOf(chosen), board.preferences.volume) }
            }
        }
    }
}

@Composable
private fun Found(sought: String) {
    val found = settings.filter { setting -> (listOf(setting.title, setting.part.title, setting.part.area) + setting.choices.map { it.second }).any { tr(it).contains(sought, ignoreCase = true) } }
    if (found.isEmpty()) Text("No setting is called that.", color = LocalPalette.current.muted)
    Parts(found) { part, card ->
        Heading(part.title)
        card()
    }
}

@Composable
private fun Link(title: String, detail: String, sheet: () -> Sheet) {
    val sheets = LocalSheets.current
    Choice(title, null, Modifier.fillMaxWidth(), detail) { sheets.open(sheet()) }
}

@Composable
private fun AreaContent(area: String) {
    val slate = LocalSlate.current
    val store = slate.store
    val board by store.board.collectAsStateWithLifecycle()
    val state by slate.link.state.collectAsStateWithLifecycle()
    val preferences = board.preferences
    if (area == AUTOMATIONS) {
        Link("Senses", "What this device sees, hears and feels starts things") { SensesSheet() }
        Link("Rules", "When this happens, do that") { RulesSheet() }
    }
    if (area == DEVICE) {
        Link("PC", linkText(state)) { PcSheet() }
        Link("Mods", "What Slate uses on the PC, on or off") { ModsSheet() }
        Link("Lock to Slate", if (preferences.kiosk) "On" else "Off") { KioskSheet() }
    }
    Parts(settings.filter { it.part.area == area && it.matters(preferences) }) { part, card ->
        if (part == PICTURE) WallpaperChooser(preferences.wallpaper) { chosen -> store.change { it.copy(preferences = it.preferences.copy(wallpaper = chosen)) } }
        else Heading(part.title)
        if (part == CARDS) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            STYLES.forEach { (title, look) -> TextButton(title, Modifier.weight(1f)) { store.change { it.copy(preferences = it.preferences.over(look)) } } }
        }
        card()
        when (part) {
            TEXT -> if (preferences.font == Face.OWN) FontChooser()
            LAYOUT -> {
                Link("Layouts and backup", if (board.saved.isEmpty()) "Save, switch, back up" else board.saved.joinToString(", ") { it.name }) { LayoutsSheet() }
                val phone = LocalConfiguration.current.smallestScreenWidthDp < 600
                if (!preferences.locked) HoldButton("Hold to bring back the first layout", Modifier.fillMaxWidth(), "refresh") { store.changeUndoably { it.copy(pages = defaultBoard(slate.abilities(), phone = phone).pages) } }
                UndoButton(board)
            }
            RESULTS -> {
                val notices by slate.notices.collectAsStateWithLifecycle()
                Link("What was done", notices.lastOrNull()?.text ?: "Nothing yet") { DoneSheet() }
            }
            BRIDGE -> if (preferences.tabletNotices) Link("Apps whose notifications the PC shows", if (preferences.tabletNoticesAll) "All apps" else "${preferences.tabletNoticeApps.size} chosen") { TabletNoticesSheet() }
            HERE -> StartOnBoot()
        }
    }
    if (area == DEVICE) {
        SettingsPin()
        Text("Slate ${BuildConfig.VERSION_NAME}. Weather by Open-Meteo.", color = LocalPalette.current.muted, style = Type.small)
    }
}
class PcSheet : Sheet("PC") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val link = slate.link
        val state by link.state.collectAsStateWithLifecycle()
        val sheets = LocalSheets.current
        Text(linkText(state))
        if ((state as? LinkState.Connected)?.route == Route.WIFI) Text("Slate changes to the USB cable by itself when this device is plugged into the PC. Switch USB cable on in Slate's window on the PC, under Devices.", color = LocalPalette.current.muted)
        if (state is LinkState.Away && link.trust.macs.isNotEmpty()) TextButton("Wake the PC", Modifier.fillMaxWidth(), "power", onClick = slate.bridge::wakeThePc)
        if (state is LinkState.Away) TextButton("Try again", Modifier.fillMaxWidth(), "refresh", onClick = link::retry)
        TextButton("Computers", Modifier.fillMaxWidth(), "monitor") { sheets.open(ComputersSheet()) }
        HoldButton("Hold to forget this PC", Modifier.fillMaxWidth(), "trash", link::forget)
    }
}

class DoneSheet : Sheet("What was done") {
    @Composable
    override fun ColumnScope.Content() {
        val palette = LocalPalette.current
        val notices by LocalSlate.current.notices.collectAsStateWithLifecycle()
        val now = rememberTick(60_000)
        if (notices.isEmpty()) Text("Every action shows here with its result.", color = palette.muted)
        notices.asReversed().forEach { notice ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Glyph(noticeIcon(notice.worked), tint = if (notice.worked == false) palette.danger else palette.muted)
                Column(Modifier.weight(1f)) {
                    Text(notice.text)
                    Line(ago(now - notice.at), style = Type.small, color = palette.muted)
                }
            }
        }
    }
}

fun noticeIcon(worked: Boolean?) = when (worked) {
    true -> "check"
    false -> "close"
    null -> "info"
}

class VisitSheet(private val leave: () -> Unit) : Sheet("Enter the PIN") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        var pin by remember { mutableStateOf("") }
        TextBox(pin, "PIN to unlock", keyboard = KeyboardType.NumberPassword) { typed ->
            pin = typed
            if (slate.kiosk.unlocks(typed)) {
                slate.sheets.close()
                leave()
            }
        }
    }
}

class KioskSheet : Sheet("Lock to Slate") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val on = board.preferences.kiosk
        var pin by remember { mutableStateOf("") }
        val set = { kiosk: Boolean ->
            pin = ""
            if (!kiosk && !slate.link.synced) slate.store.release()
            else slate.store.change { it.copy(preferences = it.preferences.copy(kiosk = kiosk)) }
        }
        Text(if (on) "This device stays in Slate." else "Home, Recents and notifications stop working until you turn this off here or on the PC.")
        if (on && slate.kiosk.hasPin) TextBox(pin, "PIN to unlock", keyboard = KeyboardType.NumberPassword) { typed ->
            pin = typed
            if (slate.kiosk.unlocks(typed)) set(false)
        }
        else if (on) HoldButton("Hold to unlock", Modifier.fillMaxWidth(), "lock") { set(false) }
        else {
            TextBox(pin, "PIN to unlock, if you want one", keyboard = KeyboardType.NumberPassword) { typed -> pin = typed.filter(Char::isDigit).take(8) }
            TextButton("Lock to Slate", Modifier.fillMaxWidth(), "lock", strong = true, enabled = pin.isEmpty() || pin.length >= 4) {
                slate.kiosk.setPin(pin)
                set(true)
            }
        }
        Heading("How firm it is")
        if (slate.kiosk.complete) {
            Text("Slate manages this profile, so there is no way out except the one above.", color = palette.muted)
            if (!on) HoldButton("Hold to stop managing this profile", Modifier.fillMaxWidth(), "close") { slate.kiosk.giveUp() }
        } else Text("Android pins the app, and Slate hides Android's buttons again as soon as a swipe brings them up. To close every other way out too, follow “Lock the device” in Slate's README on the PC once.", color = palette.muted)
    }
}
