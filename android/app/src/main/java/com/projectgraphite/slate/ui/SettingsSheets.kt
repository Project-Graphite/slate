package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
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
import com.projectgraphite.slate.Notice
import com.projectgraphite.slate.board.AodPicture
import com.projectgraphite.slate.board.DEVICE
import com.projectgraphite.slate.board.Face
import com.projectgraphite.slate.board.KEPT
import com.projectgraphite.slate.board.LOOKS
import com.projectgraphite.slate.board.Moment
import com.projectgraphite.slate.board.PAGES
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.REST
import com.projectgraphite.slate.board.SOUNDS
import com.projectgraphite.slate.board.Setting
import com.projectgraphite.slate.board.Theme
import com.projectgraphite.slate.board.Tone
import com.projectgraphite.slate.board.Way
import com.projectgraphite.slate.board.defaultBoard
import com.projectgraphite.slate.board.settings
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.Route
import com.projectgraphite.slate.offers
import com.projectgraphite.slate.tools.play
import com.projectgraphite.slate.widgets.ago
import kotlinx.coroutines.launch

private class Area(val title: String, val icon: String, val about: String)

private val areas = listOf(
    Area(LOOKS, "sun", "Colours, cards, text and the picture"),
    Area(PAGES, "dashboard", "Where the dock is and what shows by itself"),
    Area(REST, "moon", "Always-on display, screen off and night clock"),
    Area(SOUNDS, "bell", "Where messages show, sound and vibration"),
    Area(DEVICE, "tablet", "PC, screen, locks, units and backup"),
)

private class Door(val title: String, val icon: String, val about: String, val sheet: () -> Sheet)

private val doors = listOf(
    Door("When you leave", "leave", "Seconds later the music pauses, the screens go off and the PC locks") { LeavingSheet() },
    Door("Senses", "eye", "What this device sees, hears and feels") { SensesSheet() },
    Door("Voice commands", "mic", "What you can say, and what it does") { VoiceCommandsSheet() },
    Door("Rules", "sparkle", "When this happens, do that") { RulesSheet() },
    Door("Layouts", "windows", "Windows, screens and desktops of the PC") { ProfilesSheet() },
    Door("Mods", "expand", "What Slate uses on the PC") { ModsSheet() },
)

@Composable
private fun linkText(state: LinkState) = when (state) {
    is LinkState.Connected -> "Connected to ${state.pc} ${state.route.how}"
    is LinkState.Away -> "${state.pc} is away. ${state.reason}"
    is LinkState.Connecting -> "Connecting to ${state.pc}"
    LinkState.Unpaired -> "No PC is paired"
}

class SettingsSheet(private val sought: String = "") : Sheet("Settings", scrolls = false) {
    override val widest get() = 1_120.dp
    private var area by mutableStateOf(sought.ifEmpty { LOOKS })

    @Composable
    override fun ColumnScope.Content() {
        val sheets = LocalSheets.current
        val narrow = LocalConfiguration.current.screenWidthDp < 600
        if (narrow) Column(Modifier.fillMaxWidth().weight(1f).verticalScroll(rememberScrollState()).padding(bottom = 24.dp), Arrangement.spacedBy(10.dp)) {
            if (sought.isNotEmpty()) AreaContent(sought)
            else {
                areas.forEach { Choice(it.title, null, Modifier.fillMaxWidth(), it.about, it.icon) { sheets.open(AreaSheet(it.title)) } }
                Box(Modifier.height(6.dp))
                doors.forEach { Choice(it.title, null, Modifier.fillMaxWidth(), it.about, it.icon) { sheets.open(it.sheet()) } }
            }
        }
        else Row(Modifier.fillMaxWidth().weight(1f), Arrangement.spacedBy(24.dp)) {
            Column(Modifier.width(196.dp).fillMaxHeight().verticalScroll(rememberScrollState()), Arrangement.spacedBy(4.dp)) {
                areas.forEach { Tab(it.title, it.icon, it.title == area) { area = it.title } }
                Box(Modifier.padding(horizontal = 12.dp, vertical = 10.dp).fillMaxWidth().height(1.dp).background(LocalPalette.current.outline))
                doors.forEach { Tab(it.title, it.icon, null) { sheets.open(it.sheet()) } }
            }
            key(area) { Column(Modifier.weight(1f).fillMaxHeight().verticalScroll(rememberScrollState()).padding(bottom = 24.dp)) { AreaContent(area) } }
        }
    }
}

private class AreaSheet(private val area: String) : Sheet(area) {
    @Composable
    override fun ColumnScope.Content() = AreaContent(area)
}

@Composable
private fun Tab(title: String, icon: String, on: Boolean?, onClick: () -> Unit) {
    val palette = LocalPalette.current
    val ink = if (on == true) palette.ink else palette.muted
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(ControlShape).background(if (on == true) palette.raised else palette.surface)
            .selectable(on == true, role = if (on == null) Role.Button else Role.Tab, onClick = rememberPress(onClick)).padding(horizontal = 12.dp, vertical = 8.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        Glyph(icon, tint = ink, size = 20.dp)
        Text(title, Modifier.weight(1f), ink, Type.strong)
        if (on == null) Glyph("forward", tint = palette.faint, size = 14.dp)
    }
}

@Composable
private fun Laid(picture: @Composable () -> Unit, beside: @Composable () -> Unit, main: @Composable () -> Unit) = BoxWithConstraints(Modifier.fillMaxWidth()) {
    val wide = maxWidth
    if (wide >= 700.dp) Row(horizontalArrangement = Arrangement.spacedBy(28.dp)) {
        Column(Modifier.weight(1f), Arrangement.spacedBy(20.dp)) { main() }
        Column(Modifier.width(wide * 0.41f), Arrangement.spacedBy(20.dp)) {
            picture()
            beside()
        }
    } else Column(verticalArrangement = Arrangement.spacedBy(20.dp)) {
        picture()
        main()
        beside()
    }
}

@Composable
private fun rememberChange(): (Setting, String) -> Unit {
    val slate = LocalSlate.current
    return { setting, chosen ->
        if (slate.store.change { it.copy(preferences = setting.write(it.preferences, chosen)) } && (setting.way == Way.SOUND || setting.way == Way.LEVEL)) slate.scope.launch {
            play(if (setting.way == Way.SOUND) Tone.valueOf(chosen) else Tone.RISING, slate.store.board.value.preferences.volume)
        }
    }
}

@Composable
private fun One(key: String) {
    val board by LocalSlate.current.store.board.collectAsStateWithLifecycle()
    val change = rememberChange()
    val setting = settings.first { it.key == key }
    if (setting.matters(board.preferences) && LocalContext.current.offers(setting)) SettingView(setting, board.preferences) { change(setting, it) }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Chips(vararg keys: String) {
    val board by LocalSlate.current.store.board.collectAsStateWithLifecycle()
    if (settings.any { it.key in keys && it.matters(board.preferences) }) FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) { keys.forEach { One(it) } }
}

@Composable
private fun Link(title: String, detail: String, icon: String, sheet: () -> Sheet) {
    val sheets = LocalSheets.current
    Choice(title, null, Modifier.fillMaxWidth(), detail, icon) { sheets.open(sheet()) }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun <T> BringBack(hint: String, gone: List<T>, title: (T) -> String, icon: (T) -> String, back: Preferences.(T) -> Preferences) {
    if (gone.isEmpty()) return
    val store = LocalSlate.current.store
    Text(hint, color = LocalPalette.current.muted, style = Type.small)
    FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) {
        gone.forEach { one -> Choice(title(one), null, icon = icon(one)) { store.change { it.copy(preferences = it.preferences.back(one)) } } }
    }
}

@Composable
private fun AreaContent(area: String) {
    val board by LocalSlate.current.store.board.collectAsStateWithLifecycle()
    when (area) {
        LOOKS -> LookArea(board.preferences)
        PAGES -> PagesArea(board.preferences)
        REST -> RestArea(board.preferences)
        SOUNDS -> SoundsArea()
        DEVICE -> DeviceArea()
    }
}

@Composable
private fun LookArea(preferences: Preferences) {
    val store = LocalSlate.current.store
    Laid(
        { Miniature(preferences, Modifier.fillMaxWidth().aspectRatio(1.6f)) { SamplePage(preferences) } },
        {
            WallpaperChooser(preferences.wallpaper) { chosen -> store.change { it.copy(preferences = it.preferences.copy(wallpaper = chosen)) } }
            One("wallpaperPhotos")
            One("picture")
            One("font")
            if (preferences.font == Face.OWN) FontChooser()
            One("textSize")
        },
    ) {
        One("black")
        One("accent")
        One("ownAccent")
        One("covers")
        One("cards")
    }
}

@Composable
private fun PagesArea(preferences: Preferences) {
    var page by remember { mutableIntStateOf(0) }
    val turning = preferences.swipes to preferences.motion
    var before by remember { mutableStateOf(turning) }
    LaunchedEffect(turning) {
        if (before != turning) page = 1 - page
        before = turning
    }
    Laid(
        { Miniature(preferences, Modifier.fillMaxWidth().aspectRatio(1.6f)) { SamplePage(preferences, page) } },
        { One("turning") },
    ) {
        One("side")
        One("dock")
        One("dockAway")
        ByItself("moments", "mute, pause or leave a call, next to the dock", { SampleMoments() }) {
            if (preferences.moments) BringBack("Tap a button to bring it back.", Moment.entries.filter { it.name in preferences.quietMoments }, Moment::title, Moment::icon) { copy(quietMoments = quietMoments - it.name) }
        }
        ByItself("gamePage", "its sound, recording and speed, for as long as it runs", { SampleGame() }) {
            if (preferences.gamePage) BringBack("Tap a game to give it its page back.", preferences.gamesWithoutPage, { it }, { "undo" }) { copy(gamesWithoutPage = gamesWithoutPage - it) }
        }
    }
}

@Composable
private fun ByItself(key: String, about: String, picture: @Composable () -> Unit, back: @Composable () -> Unit) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp), Alignment.Top) {
    Box(Modifier.size(148.dp, 92.dp).clip(ControlShape).background(LocalPalette.current.raised)) { picture() }
    Column(Modifier.weight(1f), Arrangement.spacedBy(8.dp)) {
        One(key)
        Text("Shows by itself: $about.", color = LocalPalette.current.muted, style = Type.small)
        back()
    }
}

@Composable
private fun RestArea(preferences: Preferences) {
    val store = LocalSlate.current.store
    Laid(
        {
            val dark = preferences.copy(theme = Theme.DARK, black = true)
            Miniature(if (preferences.aod) dark else preferences, Modifier.fillMaxWidth().aspectRatio(1.6f), if (preferences.aod) 1_100.dp else PAGE_WIDE) { SampleRest(preferences) }
        },
        {
            One("aod")
            Chips("aodMusic", "aodWeather", "aodEvents", "aodBatteries")
            One("aodPicture")
            if (preferences.aod) when (preferences.aodPicture) {
                AodPicture.OWN -> WallpaperChooser(preferences.aodOwn, "Picture behind the clock") { chosen -> store.change { it.copy(preferences = it.preferences.copy(aodOwn = chosen)) } }
                AodPicture.FOLDER -> Text("Shows the folder of the photo frame. Choose it in Slate on the PC, under Mods.", color = LocalPalette.current.muted, style = Type.small)
                else -> Unit
            }
            One("aodClock")
            One("restBars")
            One("dimTo")
        },
    ) {
        One("homeAfter")
        One("dimAfter")
        One("offAfter")
        One("screenOff")
        Titled("Night clock") {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
                Box(Modifier.size(132.dp, 82.dp).clip(ControlShape)) { SampleNight() }
                Column(Modifier.weight(1f), Arrangement.spacedBy(8.dp)) { Chips("nightAt", "nightDark", "nightAway") }
            }
        }
        if (preferences.nightAt) Column {
            One("nightFrom")
            One("nightTo")
        }
    }
}

@Composable
private fun SoundsArea() {
    val slate = LocalSlate.current
    val notices by slate.notices.collectAsStateWithLifecycle()
    Laid(
        { One("noticePlace") },
        {
            Titled("What was done") {
                if (notices.isEmpty()) Text("Every action shows here with its result.", color = LocalPalette.current.muted, style = Type.small)
                DoneRows(notices.takeLast(4))
                if (notices.size > 4) Link("All of it", "The last ${notices.size}", "clock") { DoneSheet() }
            }
        },
    ) {
        One("results")
        One("sound")
        One("toneTimer")
        One("volume")
        One("vibration")
    }
}

@Composable
private fun DeviceArea() {
    val slate = LocalSlate.current
    val store = slate.store
    val board by store.board.collectAsStateWithLifecycle()
    val state by slate.link.state.collectAsStateWithLifecycle()
    val preferences = board.preferences
    val phone = LocalConfiguration.current.smallestScreenWidthDp < 600
    val change = rememberChange()
    Laid(
        { Titled("PC") { Link((state as? LinkState.Connected)?.pc ?: "PC", linkText(state), "monitor") { PcSheet() } } },
        {
            Titled("Locks") {
                One("locked")
                Link("Lock to Slate", if (preferences.kiosk) "On" else "Off", "lock") { KioskSheet() }
                Link("PIN for settings and editing", if (slate.kiosk.guards(SETTINGS_PIN)) "On" else "Off", "lock") { SettingsPinSheet() }
            }
            Titled("Pages") {
                Link("Saved pages and backup", if (board.saved.isEmpty()) "Save, switch, back up" else board.saved.joinToString(", ") { it.name }, "download") { LayoutsSheet() }
                if (!preferences.locked) HoldButton("Hold to bring back the first pages", Modifier.fillMaxWidth(), "refresh") { store.changeUndoably { it.copy(pages = defaultBoard(slate.abilities(), phone = phone).pages) } }
                UndoButton(board)
            }
            Text("Slate ${BuildConfig.VERSION_NAME}. Weather by Open-Meteo.", color = LocalPalette.current.muted, style = Type.small)
        },
    ) {
        One("orientation")
        One("awake")
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            One("autoBrightness")
            One("startOnBoot")
            StartOnBoot()
        }
        One("measures")
        One("hours")
        settings.filter { it.part == KEPT && it.matters(preferences) }.takeIf { it.isNotEmpty() }?.let { kept ->
            Titled("As you set it earlier") {
                kept.forEach { setting ->
                    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(setting.title, style = Type.strong)
                            Text(setting.said(preferences), color = LocalPalette.current.muted, style = Type.small)
                        }
                        TextButton("Back to usual") { change(setting, setting.choices.first().first) }
                    }
                }
            }
        }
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
        if (state is LinkState.Away) TextButton("Pair again", Modifier.fillMaxWidth(), "link") {
            sheets.close()
            link.addAnother(true)
        }
        TextButton("Computers", Modifier.fillMaxWidth(), "monitor") { sheets.open(ComputersSheet()) }
        HoldButton("Hold to forget this PC", Modifier.fillMaxWidth(), "trash", onHeld = link::forget)
    }
}

class DoneSheet : Sheet("What was done") {
    @Composable
    override fun ColumnScope.Content() {
        val notices by LocalSlate.current.notices.collectAsStateWithLifecycle()
        if (notices.isEmpty()) Text("Every action shows here with its result.", color = LocalPalette.current.muted)
        DoneRows(notices)
    }
}

@Composable
private fun DoneRows(notices: List<Notice>) {
    val palette = LocalPalette.current
    val now = rememberTick(60_000)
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
        } else Text("Android pins the app, and Slate hides Android's buttons again as soon as a swipe brings them up. To close every other way out too, follow “Lock the device” in Slate's README on the PC once.", color = palette.muted)
    }
}
