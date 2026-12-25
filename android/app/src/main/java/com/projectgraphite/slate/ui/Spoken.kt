package com.projectgraphite.slate.ui

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.res.Resources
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
import androidx.compose.ui.unit.LayoutDirection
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
