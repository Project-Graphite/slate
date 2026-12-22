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
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Dock

@Composable
fun DockBar(board: Board, current: Int, goTo: (String) -> Unit, tools: @Composable RowScope.() -> Unit) =
    Row(Modifier.fillMaxWidth().height(74.dp), Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
        val sheets = LocalSheets.current
        Capsule(Modifier.weight(1f, fill = false)) {
            Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(4.dp)) {
                board.pages.forEachIndexed { index, page ->
                    val dock = board.preferences.dock
                    Bubble(
                        page.name,
                        page.glyph(index == 0).takeIf { dock != Dock.NAMES },
                        named = dock == Dock.NAMES || dock == Dock.BUBBLES && index == current,
                        active = index == current,
                        onHold = { sheets.open(PageSheet(page.id)) },
                    ) { goTo(page.id) }
                }
            }
        }
        Capsule(content = tools)
    }

@Composable
fun Capsule(modifier: Modifier = Modifier, content: @Composable RowScope.() -> Unit) {
    val palette = LocalPalette.current
    Row(
        modifier.shadow(12.dp, CircleShape, ambientColor = Color.Black, spotColor = Color.Black).clip(CircleShape)
            .background(palette.raised).border(1.dp, palette.outline, CircleShape).padding(5.dp),
        Arrangement.spacedBy(4.dp),
        Alignment.CenterVertically,
        content,
    )
}

@Composable
fun Bubble(
    name: String,
    icon: String?,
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
        Modifier.graphicsLayer { scaleX = size; scaleY = size }.height(48.dp).defaultMinSize(minWidth = 48.dp).clip(CircleShape).background(back)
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
