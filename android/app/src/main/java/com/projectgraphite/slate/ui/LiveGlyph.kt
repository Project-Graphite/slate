package com.projectgraphite.slate.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.Dp

private const val BEAT = 1_000L

@Composable
fun LiveGlyph(name: String, tint: Color, size: Dp, modifier: Modifier = Modifier) {
    val parts = Icons.moving(name)
    if (parts.isEmpty()) return Glyph(name, modifier, tint, size)
    val now = rememberTick(BEAT)
    val began = remember { now }
    val beats = ((now - began) / BEAT).toInt()
    Box(modifier.size(size)) {
        Icon(Icons.still(name), null, Modifier.size(size), tint)
        parts.forEachIndexed { index, part ->
            val turn by animateFloatAsState(if (part.turns) beats * 6f else 0f, tween(200))
            val shrink by animateFloatAsState(if (!part.turns && (beats + index) % 2 != 0) 1f else 0f, tween(420))
            Icon(
                part.picture,
                null,
                Modifier.size(size).graphicsLayer {
                    transformOrigin = part.pivot
                    rotationZ = turn
                    scaleX = if (part.tall) 1f else 1f - shrink * 0.22f
                    scaleY = 1f - shrink * if (part.tall) 0.4f else 0.22f
                },
                tint,
            )
        }
    }
}
