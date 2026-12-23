package com.projectgraphite.slate.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.verticalScroll
import com.projectgraphite.slate.board.Edges
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Dock
import kotlinx.coroutines.flow.collectLatest

@Composable
fun DockBar(board: Board, current: Int, goTo: (String) -> Unit, upright: Boolean, tools: @Composable () -> Unit) {
    val sheets = LocalSheets.current
    val guarded = rememberGuard()
    val window = LocalConfiguration.current
    val scroll = rememberScrollState()
    val here = remember { BringIntoViewRequester() }
    LaunchedEffect(current) { snapshotFlow { scroll.viewportSize to scroll.maxValue }.collectLatest { here.bringIntoView() } }
    val pages = @Composable {
        board.pages.forEachIndexed { index, page ->
            val dock = board.preferences.dock
            Bubble(
                page.name,
                board.glyph(page).takeIf { upright || dock != Dock.NAMES },
                if (index == current) Modifier.bringIntoViewRequester(here) else Modifier,
                named = !upright && (dock == Dock.NAMES || dock == Dock.BUBBLES && index == current && window.screenWidthDp >= 400),
                active = index == current,
                onHold = { if (!board.preferences.locked) guarded { sheets.open(PageSheet(page.id)) } },
            ) { goTo(page.id) }
        }
    }
    if (upright) Column(Modifier.fillMaxHeight().width(74.dp).padding(vertical = 8.dp), Arrangement.spacedBy(10.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
        Capsule(Modifier.weight(1f, fill = false), true) {
            Column(Modifier.verticalScroll(scroll), Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally) { pages() }
        }
        Capsule(Modifier.heightIn(max = window.screenHeightDp.dp - 120.dp), true) {
            Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally) { tools() }
        }
    }
    else Row(Modifier.fillMaxWidth().height(74.dp).padding(horizontal = 8.dp), Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
        Capsule(Modifier.weight(1f, fill = false)) {
            Row(Modifier.horizontalScroll(scroll), Arrangement.spacedBy(4.dp)) { pages() }
        }
        Capsule(Modifier.widthIn(max = window.screenWidthDp.dp - 120.dp)) {
            Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(4.dp)) { tools() }
        }
    }
}

@Composable
fun Capsule(modifier: Modifier = Modifier, upright: Boolean = false, content: @Composable () -> Unit) {
    val palette = LocalPalette.current
    val look = modifier.then(if (LocalStyle.current.edges == Edges.BORDER) Modifier.clip(CircleShape) else Modifier.shadow(12.dp, CircleShape, ambientColor = Color.Black, spotColor = Color.Black))
        .background(palette.raised).border(1.dp, palette.outline, CircleShape).padding(5.dp)
    if (upright) Column(look, Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally) { content() }
    else Row(look, Arrangement.spacedBy(4.dp), Alignment.CenterVertically) { content() }
}

@Composable
fun Bubble(
    name: String,
    icon: String?,
    modifier: Modifier = Modifier,
    named: Boolean = false,
    active: Boolean = false,
    tint: Color = LocalPalette.current.ink,
    onHold: (() -> Unit)? = null,
    onClick: () -> Unit,
) {
    val palette = LocalPalette.current
    val touch = remember { MutableInteractionSource() }
    val pressed by touch.collectIsPressedAsState()
    val size by animateFloatAsState(if (pressed) 0.9f else 1f, spring(Spring.DampingRatioMediumBouncy, Spring.StiffnessMedium))
    val back by animateColorAsState(if (active) palette.accent else palette.accent.copy(alpha = 0f), tween(200))
    val ink by animateColorAsState(if (active) palette.onInk else tint, tween(200))
    Row(
        modifier.graphicsLayer { scaleX = size; scaleY = size }.height(48.dp).defaultMinSize(minWidth = 48.dp).clip(CircleShape).background(back)
            .combinedClickable(touch, null, role = Role.Tab, onLongClick = onHold, onClick = rememberPress(onClick))
            .semantics { contentDescription = name; selected = active }.padding(horizontal = 13.dp),
        Arrangement.Center,
        Alignment.CenterVertically,
    ) {
        if (icon != null) Glyph(icon, tint = ink)
        AnimatedVisibility(
            named,
            enter = expandHorizontally(spring(stiffness = Spring.StiffnessMediumLow)) + fadeIn(tween(200)),
            exit = shrinkHorizontally(spring(stiffness = Spring.StiffnessMediumLow)) + fadeOut(tween(100)),
        ) { Line(name, Modifier.padding(start = if (icon == null) 4.dp else 9.dp, end = 4.dp), Type.strong, ink) }
    }
}
