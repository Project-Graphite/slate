package com.projectgraphite.slate.widgets

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.Download
import com.projectgraphite.slate.link.Downloads
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalUnits
import com.projectgraphite.slate.ui.Sheet
import com.projectgraphite.slate.ui.Text
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.bytes
import com.projectgraphite.slate.ui.pictureFilter
import com.projectgraphite.slate.ui.rememberIcon
import kotlinx.serialization.json.put

private const val NOTHING = "Nothing is downloading"

val downloadsKeys = listOf(
    Ready("PC", "Pause downloads", "pause", does("downloads.pause"), topics = { listOf(downloads) }) {
        val downloads by link.topics.downloads.value.collectAsStateWithLifecycle()
        val known = downloads
        when {
            known == null -> Face(note = "Waiting for the PC")
            known.pause == "resume" -> Face(on = true, label = "Resume downloads", icon = "play")
            known.moving.isEmpty() -> Face(note = NOTHING)
            else -> known.total().left?.let { Face(note = "${left(it)} left") }
        }
    },
)

fun Downloads.total() = moving.let { moving ->
    Download(
        id = "",
        name = "${moving.size} downloads",
        have = moving.sumOf(Download::have),
        full = if (moving.all { it.full > 0 }) moving.sumOf(Download::full) else 0,
        speed = moving.mapNotNull(Download::speed).takeIf(List<Long>::isNotEmpty)?.sum(),
        left = moving.mapNotNull(Download::left).takeIf { it.size == moving.size }?.maxOrNull(),
    )
}

val Download.title get() = name.ifEmpty { "Unnamed file" }

fun Download.words(brief: Boolean = false): String {
    val where = if (brief || pauses != null) "" else " in $from"
    return when (stage) {
        "installing" -> "Installing"
        "verifying" -> "Verifying"
        "preparing" -> "Preparing"
        "still" -> "Standing still"
        "waiting" -> "Waiting"
        "paused" -> "Paused$where"
        "failed" -> why.ifEmpty { if (file) "Stopped$where" else "Failed$where" }
        "done" -> if (game) "Ready to play" else if (file) "Downloaded" else "Installed"
        else -> "Downloading"
    }
}

fun Download.amount(): String? {
    if (have <= 0 && full <= 0) return null
    val (now, unit) = bytes(have).split(' ')
    if (full <= 0 || stage == "done") return bytes(maxOf(have, full))
    val all = bytes(full)
    return if (all.endsWith(" $unit")) "$now of $all" else "$now $unit of $all"
}

fun left(seconds: Long) = if (seconds < 60) "Under a minute" else span((seconds + 30) * 1_000)

fun Download.icon() = if (game) "game" else if (!file) "windows" else when (name.substringAfterLast('.', "").lowercase()) {
    "exe", "msi", "msix", "appx", "msixbundle", "appxbundle" -> "windows"
    "zip", "7z", "rar", "gz", "xz", "tar", "iso" -> "folder"
    "mp4", "mkv", "mov", "webm", "avi" -> "play"
    "mp3", "flac", "wav", "m4a", "ogg" -> "music"
    "jpg", "jpeg", "png", "webp", "gif", "heic", "psd" -> "image"
    "pdf", "doc", "docx", "txt", "md", "epub", "xlsx", "pptx" -> "note"
    else -> "download"
}

private fun Downloads.short() = if (moving.isEmpty()) items.first() else moving.singleOrNull() ?: total()

@Composable
private fun Picture(one: Download) = Box(Modifier.size(40.dp).clip(ControlShape).background(LocalPalette.current.raised), Alignment.Center) {
    val board by LocalSlate.current.store.board.collectAsStateWithLifecycle()
    val cover = if (one.game) rememberIcon("game", one.id) else null
    if (cover != null) Image(cover, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, colorFilter = pictureFilter(board.preferences.colour))
    else Glyph(one.icon(), tint = LocalPalette.current.muted, size = 20.dp)
}

@Composable
private fun Progress(one: Download, modifier: Modifier = Modifier, tall: Boolean = true) = Column(modifier, Arrangement.spacedBy(5.dp)) {
    val palette = LocalPalette.current
    val told = if (one.stage == "failed") palette.danger else palette.muted
    val pace = one.speed?.let { speed(it, network = LocalUnits.current.network).text }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Line(one.title, Modifier.weight(1f), Type.strong)
        if (one.left != null) Line(left(one.left), style = Type.strong)
        else if (!tall) Line(pace ?: one.words(brief = true), style = Type.small, color = told)
    }
    one.fraction?.takeIf { one.stage != "done" }?.let { fraction ->
        val shown = animateFloatAsState(fraction, tween(600), label = "download")
        Bar(
            { shown.value },
            Modifier.fillMaxWidth().height(4.dp).semantics { progressBarRangeInfo = ProgressBarRangeInfo(fraction, 0f..1f) },
            if (one.moves) palette.accent else palette.faint,
        )
    }
    if (tall) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
        FlowRow(Modifier.weight(1f), maxLines = 1) {
            Line(one.words(), style = Type.small, color = told)
            one.amount()?.let { Line(", $it", style = Type.small, color = told) }
        }
        pace?.let { Line(it, style = Type.small, color = palette.muted) }
    }
}

@Composable
fun DownloadRow(one: Download, modifier: Modifier = Modifier, wide: Boolean = true) {
    val slate = LocalSlate.current
    Row(modifier.fillMaxWidth().heightIn(min = 60.dp).padding(vertical = 6.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        if (wide) Picture(one)
        Progress(one, Modifier.weight(1f))
        one.pauses?.takeIf { wide }?.let { pause ->
            GlyphButton(if (pause) "pause" else "play", "${if (pause) "Pause" else "Resume"} ${one.title}") { slate.act("downloads.pause") { put("id", one.id) } }
        }
        if (one.opens) TextButton(if (one.game) "Play" else "Open") { slate.act("downloads.open") { put("id", one.id) } }
    }
}

@Composable
fun DownloadsWidget() {
    val downloads by LocalSlate.current.link.topics.downloads.value.collectAsStateWithLifecycle()
    Card(title = "Downloads", detail = DownloadsSheet()) {
        val known = downloads ?: return@Card Hint("Waiting for the PC")
        if (known.items.isEmpty()) return@Card Hint(NOTHING)
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val wide = maxWidth > 220.dp
            if (maxHeight < 108.dp) Progress(known.short(), Modifier.align(Alignment.Center), tall = maxHeight >= 54.dp)
            else LazyColumn(Modifier.fillMaxSize()) { items(known.items, Download::id) { DownloadRow(it, Modifier.animateItem(), wide) } }
        }
    }
}

class DownloadsSheet : Sheet("Downloads") {
    override val topics = listOf("downloads")

    @Composable
    override fun ColumnScope.Content() {
        val downloads by LocalSlate.current.link.topics.downloads.value.collectAsStateWithLifecycle()
        val items = downloads?.items
        if (items.isNullOrEmpty()) Text(if (items == null) "Waiting for the PC" else NOTHING, color = LocalPalette.current.muted)
        else Column { items.forEach { DownloadRow(it) } }
    }
}
