package com.projectgraphite.slate.ui

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.res.Resources
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.modifiers.TextAutoSizeLayoutScope
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.em
import androidx.core.content.ContextCompat
import com.projectgraphite.slate.link.Region
import java.util.Locale
import java.util.TimeZone

fun tr(english: String): String = english

@Composable
fun Spoken(region: Region?, content: @Composable () -> Unit) {
    val context = LocalContext.current
    val tablet = Resources.getSystem().configuration.locales[0]
    remember(tablet, region) {
        Locale.setDefault(region?.locale(tablet) ?: tablet)
        region?.zone?.let { TimeZone.setDefault(TimeZone.getTimeZone(it)) }
    }
    DisposableEffect(region?.zone) {
        val moved = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                region?.zone?.let { TimeZone.setDefault(TimeZone.getTimeZone(it)) }
            }
        }
        ContextCompat.registerReceiver(context, moved, IntentFilter(Intent.ACTION_TIMEZONE_CHANGED), ContextCompat.RECEIVER_NOT_EXPORTED)
        onDispose { context.unregisterReceiver(moved) }
    }
    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) { key(region) { content() } }
}

@Composable
fun Text(
    text: String,
    modifier: Modifier = Modifier,
    color: Color = Color.Unspecified,
    style: TextStyle = LocalTextStyle.current,
    textAlign: TextAlign? = null,
    maxLines: Int = Int.MAX_VALUE,
    softWrap: Boolean = true,
    overflow: TextOverflow = TextOverflow.Clip,
    onTextLayout: ((TextLayoutResult) -> Unit)? = null,
) = androidx.compose.material3.Text(tr(text), modifier, color = color, style = style, textAlign = textAlign, maxLines = maxLines, softWrap = softWrap, overflow = overflow, onTextLayout = onTextLayout)

@Composable
fun Text(text: AnnotatedString, modifier: Modifier = Modifier, color: Color = Color.Unspecified, style: TextStyle = LocalTextStyle.current, maxLines: Int = Int.MAX_VALUE, overflow: TextOverflow = TextOverflow.Clip) =
    androidx.compose.material3.Text(text, modifier, color = color, style = style, maxLines = maxLines, overflow = overflow)

@Composable
fun Fitted(text: String, modifier: Modifier = Modifier, color: Color = Color.Unspecified, style: TextStyle = LocalTextStyle.current, textAlign: TextAlign? = null, maxLines: Int = 2) =
    Fitted(AnnotatedString(tr(text)), modifier, color, style, textAlign, maxLines)

@Composable
fun Fitted(text: AnnotatedString, modifier: Modifier = Modifier, color: Color = Color.Unspecified, style: TextStyle = LocalTextStyle.current, textAlign: TextAlign? = null, maxLines: Int = 2) =
    androidx.compose.material3.Text(
        text,
        modifier,
        color = color,
        autoSize = Fitting(style.fontSize),
        style = style.copy(lineHeight = (style.lineHeight.value / style.fontSize.value).em),
        textAlign = textAlign,
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
    )

private data class Fitting(val usual: TextUnit) : TextAutoSize {
    override fun TextAutoSizeLayoutScope.getFontSize(constraints: Constraints, text: AnnotatedString): TextUnit {
        val sizes = listOf(1f, 0.94f, 0.88f, 0.82f, 0.76f, 0.7f).map { usual * it }
        return sizes.firstOrNull { performLayout(constraints, text, it).showsAll() } ?: sizes.last()
    }
}

private fun TextLayoutResult.showsAll() = !hasVisualOverflow && !isLineEllipsized(lineCount - 1) && (0 until lineCount - 1).none { line ->
    val text = layoutInput.text
    val end = getLineEnd(line)
    end in 1 until text.length && text[end - 1].isLetterOrDigit() && text[end].isLetterOrDigit()
}