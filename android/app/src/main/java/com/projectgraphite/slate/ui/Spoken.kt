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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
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
import com.projectgraphite.slate.link.Languages
import com.projectgraphite.slate.link.Region
import com.projectgraphite.slate.link.Words
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.util.Locale
import java.util.TimeZone

private var spoken by mutableStateOf<Words?>(null)

fun tr(english: String): String = spoken?.of(english) ?: english

@Composable
fun Spoken(setting: String, region: Region?, content: @Composable () -> Unit) {
    val context = LocalContext.current
    val tablet = Resources.getSystem().configuration.locales[0]
    val language = Languages.chosen(setting, tablet)
    val base = if (language == "en") tablet else Locale.forLanguageTag(language)
    remember(base, region) {
        Locale.setDefault(region?.locale(base) ?: base)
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
    LaunchedEffect(language) {
        spoken = if (language == "en") null else withContext(Dispatchers.IO) {
            Words.read(language, context.assets.open("lang/$language.json").use { it.readBytes().decodeToString() })
        }
    }
    CompositionLocalProvider(LocalLayoutDirection provides if (language in Languages.rightToLeft) LayoutDirection.Rtl else LayoutDirection.Ltr) { key(region) { content() } }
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
