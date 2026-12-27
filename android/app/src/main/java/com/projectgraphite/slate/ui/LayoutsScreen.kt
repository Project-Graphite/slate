package com.projectgraphite.slate.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.geometry.lerp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.NamedLayout
import com.projectgraphite.slate.link.Profiles
import com.projectgraphite.slate.link.ScreenProfile
import com.projectgraphite.slate.link.WindowSpot
import com.projectgraphite.slate.link.within
import kotlinx.coroutines.launch
import kotlinx.serialization.json.put

private const val MOVES = 700
private val ScreenShape = RoundedCornerShape(8.dp)
private val WindowShape = RoundedCornerShape(5.dp)

class ProfilesSheet : Sheet("Layouts", wide = true) {
    override val topics = listOf("profiles")
    override val widest get() = 900.dp
    private var chosen by mutableStateOf<String?>(null)
    private var screens by mutableStateOf<String?>(null)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val profiles by slate.link.topics.routines.profiles.value.collectAsStateWithLifecycle()
        val known = profiles ?: return Text("Waiting for the PC", color = LocalPalette.current.muted)
        if (known.trial != null) Row(Modifier.fillMaxWidth().clip(CardShape).background(LocalPalette.current.raised).padding(14.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            Text("The screens go back by themselves unless you keep them.", Modifier.weight(1f))
            TextButton("Go back", icon = "undo") { slate.act("display.back") }
            TextButton("Keep", icon = "check", strong = true) { slate.act("display.keep") }
        }
        Windows(known)
        BoxWithConstraints(Modifier.fillMaxWidth().padding(top = 16.dp)) {
            if (maxWidth >= 640.dp) Row(horizontalArrangement = Arrangement.spacedBy(28.dp)) {
                Column(Modifier.weight(1f)) { Screens(known) }
                Column(Modifier.weight(1f), Arrangement.spacedBy(20.dp)) {
                    Speed(known)
                    Spaces(known)
                }
            } else Column(verticalArrangement = Arrangement.spacedBy(20.dp)) {
                Screens(known)
                Speed(known)
                Spaces(known)
            }
        }
    }

    @Composable
    private fun Windows(known: Profiles) {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val layout = known.layouts.firstOrNull { it.name == chosen }
        val keep = rememberKeeping("layout.keep", known.layouts.map(NamedLayout::name)) { chosen = it }
        val missing = layout?.places.orEmpty().filter { it.from == null }.map(WindowSpot::app).distinct()
        Titled(
            layout?.name ?: "Your windows now",
            when {
                layout == null -> ""
                missing.isEmpty() -> "What a tap on “Put them there” does"
                else -> "Not open: ${missing.joinToString(", ")}"
            },
        ) {
            WindowsPicture(known.areas, known.now, layout?.places, 220.dp)
            if (layout == null) TextButton("Keep how your windows are now", Modifier.fillMaxWidth(), "windows", strong = true, enabled = known.now.isNotEmpty(), onClick = keep)
            else {
                TextButton("Put them there", Modifier.fillMaxWidth(), "check", strong = true, enabled = layout.places.any { it.from != null }) { slate.act("layout.apply") { put("name", layout.name) } }
                Named("layout", layout.name, { chosen = it }) { chosen = null }
            }
        }
        if (known.layouts.isEmpty()) Text("One tap later puts every window back in its place, on the screen it was on.", color = palette.muted, style = Type.small)
        else Tiles(listOf(null) + known.layouts, 168.dp, Modifier.padding(top = 6.dp)) { one, modifier ->
            Pictured(one?.name ?: "Now", one?.name == layout?.name, 84.dp, modifier, palette.surface, { chosen = one?.name }) {
                Box(Modifier.padding(8.dp)) { WindowsPicture(known.areas, one?.places ?: known.now, null, 68.dp) }
            }
        }
    }

    @Composable
    private fun Screens(known: Profiles) {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val keep = rememberKeeping("display.save", known.displays.map(ScreenProfile::name)) { screens = it }
        Titled("Screens") {
            if (known.displays.isEmpty()) Text("Keep which screens are on, their size and their speed, and change back with one tap. For example only the TV, or all of them.", color = palette.muted, style = Type.small)
            else Tiles(known.displays, 150.dp) { one, modifier ->
                Pictured(if (one.now) "${one.name}, now" else one.name, screens == one.name, 92.dp, modifier, palette.surface, { screens = if (screens == one.name) null else one.name }) { ScreensPicture(one) }
            }
            known.displays.firstOrNull { it.name == screens }?.let { one ->
                Text(one.screens.joinToString("\n") { "${it.name.ifEmpty { "Screen" }}: ${it.width} × ${it.height}, ${it.hertz} Hz" }, color = palette.muted, style = Type.small)
                if (!one.now) TextButton("Change to these screens", Modifier.fillMaxWidth(), "monitor", strong = true) { slate.act("display.apply") { put("name", one.name) } }
                Named("display", one.name, { screens = it }) { screens = null }
            }
            if (known.displays.none { it.now }) TextButton("Keep the screens as they are now", Modifier.fillMaxWidth(), "monitor") { keep() }
        }
    }

    @Composable
    private fun Speed(known: Profiles) {
        if (known.plans.size < 2) return
        val slate = LocalSlate.current
        Titled("How hard the PC works") {
            Options(known.plans.sortedBy { it.strength ?: Int.MAX_VALUE }, known.plans.firstOrNull { it.active }, { it?.title.orEmpty() }) { plan -> plan?.let { slate.act("powerplan.set") { put("name", it.name) } } }
        }
    }

    @Composable
    private fun Spaces(known: Profiles) {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val go = { to: String -> slate.act("desktop.go") { put("to", to) } }
        val desktop = known.desktop
        Titled("Desktops") {
            if (desktop == null) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                TextButton("Previous", Modifier.weight(1f), "back") { go("previous") }
                TextButton("Next", Modifier.weight(1f), "forward") { go("next") }
                TextButton("New", Modifier.weight(1f), "plus") { go("new") }
            }
            else {
                Tiles((1..desktop.count + 1).toList(), 64.dp) { number, modifier ->
                    Pictured(if (number > desktop.count) "New" else "$number", number == desktop.at, 46.dp, modifier, onClick = { if (number > desktop.count) go("new") else slate.act("desktop.go") { put("number", number) } }) {
                        Glyph(if (number > desktop.count) "plus" else "windows", tint = if (number == desktop.at) palette.ink else palette.faint, size = 18.dp)
                    }
                }
                if (desktop.count > 1) HoldButton("Hold to close desktop ${desktop.at}", Modifier.fillMaxWidth(), "close") { go("close") }
            }
        }
    }
}

@Composable
private fun rememberKeeping(act: String, names: List<String>, found: (String) -> Unit): () -> Unit {
    val slate = LocalSlate.current
    var before by remember { mutableStateOf<List<String>?>(null) }
    LaunchedEffect(names, before) {
        val new = before?.let { known -> names.firstOrNull { it !in known } } ?: return@LaunchedEffect
        before = null
        found(new)
    }
    return {
        before = names
        slate.scope.launch { if (!slate.perform(act)) before = null }
    }
}

@Composable
private fun Named(family: String, name: String, called: (String) -> Unit, gone: () -> Unit) = key(name) {
    val slate = LocalSlate.current
    var typed by remember { mutableStateOf(name) }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        TextBox(typed, "Name", Modifier.weight(1f), draft = false) { typed = it }
        if (typed.isNotBlank() && typed.trim() != name) TextButton("Name it", icon = "check") {
            slate.scope.launch {
                if (slate.perform("$family.rename") {
                    put("name", name)
                    put("to", typed.trim())
                }) called(typed.trim())
            }
        }
        else HoldButton("Hold to delete", icon = "trash") {
            slate.act("$family.remove") { put("name", name) }
            gone()
        }
    }
}

private class Ground(areas: List<List<Int>>, room: DpSize) {
    private val left = areas.minOf { it[0] }
    private val top = areas.minOf { it[1] }
    private val share = minOf(room.width.value / (areas.maxOf { it[0] + it[2] } - left), room.height.value / (areas.maxOf { it[1] + it[3] } - top))
    val size = DpSize(((areas.maxOf { it[0] + it[2] } - left) * share).dp, ((areas.maxOf { it[1] + it[3] } - top) * share).dp)
    val screens = areas.map { (x, y, wide, high) -> Rect((x - left) * share, (y - top) * share, (x - left + wide) * share, (y - top + high) * share) }

    fun of(spot: WindowSpot): Rect = spot.within(screens.getOrElse(spot.screen) { screens.first() })
}

@Composable
private fun WindowsPicture(areas: List<List<Int>>, now: List<WindowSpot>, places: List<WindowSpot>?, most: Dp) {
    val palette = LocalPalette.current
    if (areas.isEmpty()) return
    val move = remember { Animatable(0f) }
    LaunchedEffect(places?.map { it.copy(from = null) }) {
        move.snapTo(0f)
        if (places != null) move.animateTo(1f, tween(MOVES, 250, FastOutSlowInEasing))
    }
    BoxWithConstraints(Modifier.fillMaxWidth().clearAndSetSemantics {}, Alignment.Center) {
        val ground = remember(areas, maxWidth, most) { Ground(areas, DpSize(maxWidth, most)) }
        Box(Modifier.size(ground.size)) {
            ground.screens.forEach { Box(Modifier.at(it).padding(1.5.dp).clip(ScreenShape).background(palette.background).border(1.dp, palette.outline, ScreenShape)) }
            val stay = places?.let { all -> all.mapNotNull(WindowSpot::from).toSet() }.orEmpty()
            now.withIndex().reversed().filter { (index, _) -> places == null || index !in stay }.forEach { (_, spot) ->
                val area = ground.of(spot)
                val covered = places.orEmpty().any { ground.of(it).deflate(1f).overlaps(area) }
                Window(spot, area, if (places == null) 1f else if (covered) 0.35f * (1 - move.value) else 0.35f, true, places == null)
            }
            places?.asReversed()?.forEach { spot ->
                val goal = ground.of(spot)
                Window(spot, spot.from?.let(now::getOrNull)?.let { lerp(ground.of(it), goal, move.value) } ?: goal, if (spot.from == null) move.value else 1f, spot.from != null)
            }
        }
    }
}

private fun Modifier.at(area: Rect) = offset(area.left.dp, area.top.dp).size(area.width.dp, area.height.dp)

@Composable
private fun Window(spot: WindowSpot, area: Rect, seen: Float, open: Boolean, told: Boolean = true) {
    if (area.width < 4 || area.height < 4) return
    val palette = LocalPalette.current
    val side = (minOf(area.width, area.height) * 0.46f).coerceAtMost(34f).dp
    Column(
        Modifier.at(area).padding(2.dp).alpha(seen).then(
            if (open) Modifier.clip(WindowShape).background(palette.raised).border(1.dp, palette.faint, WindowShape)
            else Modifier.background(palette.background, WindowShape).drawBehind { drawRoundRect(palette.faint, cornerRadius = CornerRadius(5.dp.toPx()), style = Stroke(1.5.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(5.dp.toPx(), 4.dp.toPx())))) },
        ),
        Arrangement.spacedBy(6.dp, Alignment.CenterVertically), Alignment.CenterHorizontally,
    ) {
        if (told) AppIcon("program", spot.app, Modifier.size(side).alpha(if (open) 1f else 0.45f), LocalSlate.current.store.board.collectAsStateWithLifecycle().value.preferences.colour)
        if (told && area.width > 110 && area.height > 92) Line(spot.app, Modifier.padding(horizontal = 8.dp), Type.label, if (open) palette.ink else palette.muted)
    }
}

@Composable
private fun ScreensPicture(saved: ScreenProfile) = BoxWithConstraints(Modifier.fillMaxSize().padding(10.dp), Alignment.Center) {
    val palette = LocalPalette.current
    val areas = saved.screens.filter { it.width > 0 && it.height > 0 }.map { listOf(it.x, it.y, it.width, it.height) }
    if (areas.isEmpty()) return@BoxWithConstraints Glyph("monitor")
    val ground = Ground(areas, DpSize(maxWidth, maxHeight))
    Box(Modifier.size(ground.size)) {
        ground.screens.zip(areas).forEach { (area, screen) ->
            Box(Modifier.at(area).padding(1.5.dp).clip(WindowShape).background(palette.raised).border(1.dp, palette.faint, WindowShape), Alignment.Center) {
                if (area.width > 44) Line("${minOf(screen[2], screen[3])}p", style = Type.small, color = palette.muted)
            }
        }
    }
}
