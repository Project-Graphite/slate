package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.BuildConfig
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.STYLES
import com.projectgraphite.slate.board.over
import com.projectgraphite.slate.board.defaultBoard
import com.projectgraphite.slate.board.SAFETY
import com.projectgraphite.slate.board.WALLPAPER
import com.projectgraphite.slate.board.settings
import com.projectgraphite.slate.board.NIGHT
import com.projectgraphite.slate.board.clockMinutes
import com.projectgraphite.slate.board.groupAbout
import com.projectgraphite.slate.board.screenGroups
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.Route
import com.projectgraphite.slate.offers
import com.projectgraphite.slate.widgets.ago

private val groups = settings.groupBy { it.group }

@Composable
private fun linkText(state: LinkState) = when (state) {
    is LinkState.Connected -> "Connected to ${state.pc} ${state.route.how}"
    is LinkState.Away -> "${state.pc} is away. ${state.reason}"
    is LinkState.Connecting -> "Connecting to ${state.pc}"
    LinkState.Unpaired -> "No PC is paired"
}

class SettingsSheet : Sheet("Settings") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val state by slate.link.state.collectAsStateWithLifecycle()
        val notices by slate.notices.collectAsStateWithLifecycle()
        val preferences = board.preferences
        val into = { title: String, detail: String, sheet: () -> Sheet -> Triple(title, detail, sheet) }
        val rows = groups.keys.filter { it == NIGHT || it !in screenGroups }.map { group ->
            if (group == NIGHT) into("Screen and night", "Night clock, always-on display and brightness") { GroupSheet("Screen and night", screenGroups) }
            else into(group, groupAbout.getValue(group)) { GroupSheet(group, listOf(group)) }
        } + into("Mods", "What Slate uses on the PC, on or off") { ModsSheet() } +
            into("Layouts and backup", if (board.saved.isEmpty()) "Save, switch, back up" else board.saved.joinToString(", ") { it.name }) { LayoutsSheet() } +
            into("Rules", "When this happens, do that") { RulesSheet() } +
            into("Senses", "What this device sees, hears and feels starts things") { SensesSheet() } +
            into("This device's notifications", if (preferences.tabletNoticesAll) "All apps" else "${preferences.tabletNoticeApps.size} chosen") { TabletNoticesSheet() } +
            into("Lock to Slate", if (preferences.kiosk) "On" else "Off") { KioskSheet() } +
            into("What was done", notices.lastOrNull()?.text ?: "Nothing yet") { DoneSheet() } +
            into("PC", linkText(state)) { PcSheet() }
        rows.forEach { (title, detail, sheet) -> Choice(title, null, Modifier.fillMaxWidth(), detail) { sheets.open(sheet()) } }
        Heading("Layout")
        val phone = LocalConfiguration.current.smallestScreenWidthDp < 600
        if (!preferences.locked) HoldButton("Hold to bring back the first layout", Modifier.fillMaxWidth(), "refresh") { slate.store.changeUndoably { it.copy(pages = defaultBoard(slate.abilities(), phone = phone).pages) } }
        UndoButton(board)
        Text("Slate ${BuildConfig.VERSION_NAME}. Weather by Open-Meteo.", color = LocalPalette.current.muted, style = Type.small)
    }
}

class GroupSheet(title: String, private val shown: List<String>) : Sheet(title) {
    @Composable
    override fun ColumnScope.Content() {
        val store = LocalSlate.current.store
        val context = LocalContext.current
        val board by store.board.collectAsStateWithLifecycle()
        if (WALLPAPER in shown) WallpaperChooser(board.preferences.wallpaper) { chosen -> store.change { it.copy(preferences = it.preferences.copy(wallpaper = chosen)) } }
        if (STYLES.first().second.keys.all { key -> shown.any { group -> groups.getValue(group).any { it.key == key } } }) {
            Heading("One tap looks")
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                STYLES.forEach { (title, look) -> TextButton(title, Modifier.weight(1f)) { store.change { it.copy(preferences = it.preferences.over(look)) } } }
            }
        }
        shown.forEach { group ->
            if (shown.size > 1) Text(group, Modifier.padding(top = 12.dp), style = Type.headline)
            groups.getValue(group).filter(context::offers).forEach { setting ->
                Heading(setting.title)
                val value = setting.read(board.preferences)
                val write = { chosen: String -> store.change { it.copy(preferences = setting.write(it.preferences, chosen)) } }
                if (setting.typed != null) {
                    TextBox(value, setting.typed, draft = false) { write(it) }
                    if (group == NIGHT && clockMinutes(value) == null) Text("Write the time like ${setting.typed}", color = LocalPalette.current.danger)
                } else Options(setting.choices, setting.choices.firstOrNull { it.first == value }, { it?.second.orEmpty() }) { chosen -> if (chosen != null) write(chosen.first) }
                if (setting.key == "font") FontChooser()
                if (setting.key == "startOnBoot") StartOnBoot()
            }
        }
        if (SAFETY in shown) SettingsPin()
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
        } else Text("Android pins the app. Holding Back and Recents together unpins it for a moment. To close that way out too, follow “Lock the device” in Slate's README on the PC once.", color = palette.muted)
    }
}
