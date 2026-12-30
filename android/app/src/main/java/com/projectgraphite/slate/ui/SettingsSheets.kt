package com.projectgraphite.slate.ui

import android.provider.Settings
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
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
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.BuildConfig
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Notice
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Face
import com.projectgraphite.slate.board.Hold
import com.projectgraphite.slate.board.KEPT
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Section
import com.projectgraphite.slate.board.Setting
import com.projectgraphite.slate.board.Tone
import com.projectgraphite.slate.board.Use
import com.projectgraphite.slate.board.Way
import com.projectgraphite.slate.board.settings
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.Off
import com.projectgraphite.slate.link.Weather
import com.projectgraphite.slate.offers
import com.projectgraphite.slate.tools.play
import com.projectgraphite.slate.widgets.ago
import com.projectgraphite.slate.widgets.icon
import kotlinx.coroutines.launch

private val BESIDE = 680.dp

@Composable
fun linkText(state: LinkState) = when (state) {
    is LinkState.Connected -> "Connected to ${state.pc} ${state.route.how}"
    is LinkState.Away -> "${state.pc} is away. ${state.reason}"
    is LinkState.Connecting -> "Connecting to ${state.pc}"
    LinkState.Unpaired -> "No PC is paired"
}

class SettingsSheet(private val at: Section? = null, private val page: String? = null, private val adding: Boolean = false, private val typing: Boolean = false) : Sheet("Settings", scrolls = false) {
    override val widest get() = 1_120.dp
    private var section by mutableStateOf(at)
    private var alone by mutableStateOf(false)
    private var named by mutableStateOf<String?>(null)
    private var through = true
    private val paging = Paging()
    override val title get() = if (alone) named ?: section?.title ?: "Settings" else "Settings"
    override val topics get() = section?.topics.orEmpty()

    override fun begin() {
        section = at
        through = at?.guarded != false
        paging.open(page, adding)
    }

    @Composable
    override fun ColumnScope.Content() {
        val sheets = LocalSheets.current
        val guarded = rememberGuard()
        val narrow = LocalConfiguration.current.screenWidthDp < 600
        val board by LocalSlate.current.store.board.collectAsStateWithLifecycle()
        val called = if (adding) "Add page" else page?.let { id -> board.pages.firstOrNull { it.id == id }?.name }
        SideEffect {
            alone = narrow
            named = called
        }
        if (!narrow) Row(Modifier.fillMaxWidth().weight(1f), Arrangement.spacedBy(24.dp)) {
            val now = section ?: Section.LOOK
            Column(Modifier.width(188.dp).fillMaxHeight().verticalScroll(rememberScrollState())) {
                Section.entries.groupBy { it.group }.values.forEachIndexed { index, all ->
                    if (index > 0) Box(Modifier.padding(horizontal = 12.dp, vertical = 8.dp).fillMaxWidth().height(1.dp).background(LocalPalette.current.outline))
                    all.forEach { one ->
                        Tab(one, one == now) {
                            val go = {
                                through = through || one.guarded
                                section = one
                            }
                            if (through || !one.guarded) go() else guarded(go)
                        }
                    }
                }
            }
            key(now) { Box(Modifier.weight(1f).fillMaxHeight()) { SectionContent(now, paging, false, typing) } }
        } else section?.let { Box(Modifier.fillMaxWidth().weight(1f)) { SectionContent(it, paging, true, typing) } }
            ?: Scrolls(Modifier.fillMaxWidth().weight(1f), 14.dp) {
                Section.entries.groupBy { it.group }.forEach { (group, all) ->
                    Titled(group) { Column(verticalArrangement = Arrangement.spacedBy(4.dp)) { all.forEach { Door(it, board) { sheets.open(SettingsSheet(it)) } } } }
                }
            }
    }
}

@Composable
private fun Tab(section: Section, on: Boolean, onClick: () -> Unit) {
    val palette = LocalPalette.current
    val ink = if (on) palette.ink else palette.muted
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(ControlShape).background(if (on) palette.raised else palette.surface)
            .selectable(on, role = Role.Tab, onClick = rememberPress(onClick)).padding(horizontal = 12.dp, vertical = 8.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        Glyph(section.icon, tint = ink, size = 20.dp)
        Text(section.title, Modifier.weight(1f), ink, Type.strong)
    }
}

@Composable
private fun Door(section: Section, board: Board, onClick: () -> Unit) {
    val palette = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(ControlShape).background(palette.raised).clickable(role = Role.Button, onClick = rememberPress(onClick)).padding(horizontal = 14.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        Glyph(section.icon, tint = palette.muted, size = 20.dp)
        Text(section.title, Modifier.weight(1f), style = Type.label)
        Line(state(section, board), Modifier.widthIn(max = 160.dp), Type.small, palette.muted)
        Glyph("forward", tint = palette.faint, size = 14.dp)
    }
}

private fun said(key: String, preferences: Preferences) = settings.first { it.key == key }.said(preferences)

@Composable
private fun state(section: Section, board: Board): String {
    val slate = LocalSlate.current
    val topics = slate.link.topics
    val rules by topics.routines.rules.value.collectAsStateWithLifecycle()
    val senses by topics.senses.state.value.collectAsStateWithLifecycle()
    val voice by topics.voice.state.value.collectAsStateWithLifecycle()
    val link by slate.link.state.collectAsStateWithLifecycle()
    val on = { count: Int? -> count?.let { if (it == 0) "Off" else "$it on" }.orEmpty() }
    return when (section) {
        Section.LOOK -> said("black", board.preferences)
        Section.PAGES -> if (board.pages.size == 1) "1 page" else "${board.pages.size} pages"
        Section.DOCK -> said("side", board.preferences)
        Section.SCREEN -> said("dimAfter", board.preferences)
        Section.ALERTS -> said("noticePlace", board.preferences)
        Section.RULES -> on(rules?.rules?.count { it.`when` != null && it.on })
        Section.SENSES -> on(senses?.run { automations.count { it.on } + if (leaving.on) 1 else 0 })
        Section.VOICE -> on(voice?.commands?.count { it.on })
        Section.PC -> when (val now = link) {
            is LinkState.Connected -> now.pc
            is LinkState.Away -> "Away"
            is LinkState.Connecting -> "Connecting"
            LinkState.Unpaired -> ""
        }
        Section.MODS -> ""
        Section.DEVICE -> if (board.preferences.kiosk) "Locked" else ""
    }
}

@Composable
private fun SectionContent(section: Section, paging: Paging, alone: Boolean, typing: Boolean) {
    val board by LocalSlate.current.store.board.collectAsStateWithLifecycle()
    when (section) {
        Section.LOOK -> LookArea(board.preferences)
        Section.PAGES -> PagesArea(paging, alone)
        Section.DOCK -> DockArea(board.preferences)
        Section.SCREEN -> IdleArea(board.preferences)
        Section.ALERTS -> AlertsArea()
        Section.RULES -> RulesArea()
        Section.SENSES -> SensesArea()
        Section.VOICE -> VoiceArea(alone, typing)
        Section.PC -> PcArea()
        Section.MODS -> ModsArea()
        Section.DEVICE -> DeviceArea(board.preferences)
    }
}

@Composable
fun Scrolls(modifier: Modifier = Modifier, gap: Dp = 20.dp, content: @Composable () -> Unit) =
    Column(modifier.verticalScroll(rememberScrollState()).padding(bottom = 24.dp), Arrangement.spacedBy(gap)) { content() }

@Composable
fun Laid(picture: @Composable (Modifier) -> Unit, beside: @Composable () -> Unit, leads: Boolean = false, main: @Composable () -> Unit) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val across = minOf(maxWidth, maxHeight * 0.36f * 1.6f)
    val pictured = @Composable { modifier: Modifier ->
        Column(modifier, Arrangement.spacedBy(20.dp)) {
            picture(Modifier.fillMaxWidth())
            Scrolls(Modifier.weight(1f).fillMaxWidth()) { beside() }
        }
    }
    if (maxWidth >= BESIDE) Row(Modifier.fillMaxSize(), Arrangement.spacedBy(28.dp)) {
        if (leads) pictured(Modifier.weight(1.25f).fillMaxHeight())
        Scrolls(Modifier.weight(if (leads) 1f else 1.4f).fillMaxHeight()) { main() }
        if (!leads) pictured(Modifier.weight(1f).fillMaxHeight())
    } else Column(Modifier.fillMaxSize(), Arrangement.spacedBy(16.dp)) {
        picture(Modifier.align(Alignment.CenterHorizontally).width(across))
        Scrolls(Modifier.weight(1f).fillMaxWidth()) {
            if (leads) beside()
            main()
            if (!leads) beside()
        }
    }
}

@Composable
fun Halves(left: @Composable () -> Unit, right: @Composable () -> Unit) = BoxWithConstraints(Modifier.fillMaxSize()) {
    if (maxWidth >= BESIDE) Row(Modifier.fillMaxSize(), Arrangement.spacedBy(28.dp)) {
        Scrolls(Modifier.weight(1f).fillMaxHeight()) { left() }
        Scrolls(Modifier.weight(1f).fillMaxHeight()) { right() }
    } else Scrolls(Modifier.fillMaxSize()) {
        left()
        right()
    }
}

@Composable
fun rememberChoosing(): (Setting, String) -> Unit {
    val slate = LocalSlate.current
    return { setting, chosen ->
        if (slate.store.change { it.copy(preferences = setting.write(it.preferences, chosen)) } && (setting.way == Way.SOUND || setting.way == Way.LEVEL)) slate.scope.launch {
            play(if (setting.way == Way.SOUND) Tone.valueOf(chosen) else Tone.RISING, slate.store.board.value.preferences.volume)
        }
    }
}

@Composable
fun One(key: String, large: Boolean = false) {
    val board by LocalSlate.current.store.board.collectAsStateWithLifecycle()
    val change = rememberChoosing()
    val setting = settings.first { it.key == key }
    if (setting.matters(board.preferences) && LocalContext.current.offers(setting)) SettingView(setting, board.preferences, large = large) { change(setting, it) }
}

@Composable
fun Chips(vararg keys: String) {
    val board by LocalSlate.current.store.board.collectAsStateWithLifecycle()
    if (settings.any { it.key in keys && it.matters(board.preferences) }) Chips { keys.forEach { One(it) } }
}

@Composable
fun <T> BringBack(hint: String, gone: List<T>, title: (T) -> String, icon: (T) -> String, back: Preferences.(T) -> Preferences) {
    if (gone.isEmpty()) return
    val store = LocalSlate.current.store
    Text(hint, color = LocalPalette.current.muted, style = Type.small)
    Chips { gone.forEach { one -> Choice(title(one), null, icon = icon(one)) { store.change { it.copy(preferences = it.preferences.back(one)) } } } }
}

@Composable
fun ByItself(key: String, picture: @Composable () -> Unit, back: @Composable () -> Unit) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
    Box(Modifier.size(132.dp, 82.dp).clip(ControlShape).background(LocalPalette.current.raised)) { picture() }
    Column(Modifier.weight(1f), Arrangement.spacedBy(8.dp)) {
        One(key)
        back()
    }
}

@Composable
private fun LookArea(preferences: Preferences) {
    val store = LocalSlate.current.store
    val change = rememberChoosing()
    val artwork = settings.first { it.key == "covers" }
    Laid(
        { modifier ->
            Miniature(preferences, modifier.aspectRatio(1.6f), live = true) {
                SamplePage(preferences) { change(artwork, artwork.choices.run { get((indexOfFirst { it.first == artwork.read(preferences) } + 1) % size).first }) }
            }
        },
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
private fun AlertsArea() {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val notices by slate.notices.collectAsStateWithLifecycle()
    Laid(
        { modifier -> Box(modifier) { One("noticePlace") } },
        {
            Titled("History") {
                if (notices.isEmpty()) Text("Actions and their results appear here", color = LocalPalette.current.muted, style = Type.small)
                DoneRows(notices.takeLast(4))
                if (notices.size > 4) TextButton("Show all ${notices.size}", Modifier.fillMaxWidth(), "clock") { sheets.open(DoneSheet()) }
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
private fun DeviceArea(preferences: Preferences) = Halves(
    {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            One("startOnBoot")
            StartOnBoot()
            One("extraAlways")
            One("extraFollows")
        }
        One("measures")
        One("hours")
        Locks(preferences)
    },
) {
    Backup()
    Earlier(preferences)
    Text("Slate ${BuildConfig.VERSION_NAME}. Weather by Open-Meteo.", color = LocalPalette.current.muted, style = Type.small)
}

@Composable
private fun Locks(preferences: Preferences) = Titled("Locks") {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val change = rememberChoosing()
    val editing = settings.first { it.key == "locked" }
    val pinned = remember(sheets.stack.size) { slate.kiosk.guards(SETTINGS_PIN) }
    Column(Modifier.fillMaxWidth().clip(ControlShape).background(LocalPalette.current.raised)) {
        LockRow(editing.title, "edit", Modifier.toggleable(preferences.locked, role = Role.Switch) { change(editing, editing.turned(it)) }) { Knob(preferences.locked, LocalPalette.current.surface) }
        LockRow("Lock to Slate", "tablet", Modifier.clickable(role = Role.Button, onClick = rememberPress { sheets.open(KioskSheet()) })) { Opens(preferences.kiosk) }
        LockRow("PIN for settings and editing", "lock", Modifier.clickable(role = Role.Button, onClick = rememberPress { sheets.open(SettingsPinSheet()) })) { Opens(pinned) }
    }
}

@Composable
private fun LockRow(title: String, icon: String, modifier: Modifier, end: @Composable () -> Unit) = Row(modifier.fillMaxWidth().heightIn(min = 54.dp).padding(horizontal = 14.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
    Glyph(icon, tint = LocalPalette.current.muted, size = 20.dp)
    Text(title, Modifier.weight(1f), style = Type.label)
    end()
}

@Composable
private fun Opens(on: Boolean) {
    Text(if (on) "On" else "Off", color = LocalPalette.current.muted, style = Type.small)
    Glyph("forward", tint = LocalPalette.current.faint, size = 14.dp)
}

@Composable
private fun Earlier(preferences: Preferences) {
    val kept = settings.filter { it.part == KEPT && it.matters(preferences) }
    if (kept.isEmpty()) return
    val change = rememberChoosing()
    var open by remember { mutableStateOf(false) }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Fold(KEPT.title, open) { open = !open }
        if (open) kept.forEach { setting ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(setting.title, style = Type.strong)
                    Text(setting.said(preferences), color = LocalPalette.current.muted, style = Type.small)
                }
                TextButton("Reset") { change(setting, setting.choices.first().first) }
            }
        }
    }
}
class DoneSheet : Sheet("Action history") {
    @Composable
    override fun ColumnScope.Content() {
        val notices by LocalSlate.current.notices.collectAsStateWithLifecycle()
        if (notices.isEmpty()) Text("Actions and their results appear here", color = LocalPalette.current.muted)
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
        Text(if (on) "Device locked to Slate" else "Home, Recents and notifications are disabled until you unlock Slate here or on the PC.")
        if (on && slate.kiosk.hasPin) TextBox(pin, "PIN to unlock", keyboard = KeyboardType.NumberPassword) { typed ->
            pin = typed
            if (slate.kiosk.unlocks(typed)) set(false)
        }
        else if (on) HoldButton("Hold to unlock", Modifier.fillMaxWidth(), "lock") { set(false) }
        else {
            TextBox(pin, "Unlock PIN (optional)", keyboard = KeyboardType.NumberPassword) { typed -> pin = typed.filter(Char::isDigit).take(8) }
            TextButton("Lock to Slate", Modifier.fillMaxWidth(), "lock", strong = true, enabled = pin.isEmpty() || pin.length >= 4) {
                slate.kiosk.setPin(pin)
                set(true)
            }
        }
        Heading("Lock mode")
        if (slate.kiosk.complete) {
            Text("Slate manages this profile. Use the unlock control above to exit.", color = palette.muted)
            if (!on) HoldButton("Hold to stop managing this profile", Modifier.fillMaxWidth(), "close") { slate.kiosk.giveUp() }
        } else Text("Android pins Slate. If you swipe to reveal the system buttons, Slate hides them again. For a full lock, follow “Lock the device” in docs/device.md on Slate’s GitHub page.", color = palette.muted)
    }
}
