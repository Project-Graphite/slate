package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import kotlinx.serialization.json.put

sealed interface Piece {
    data class Words(val text: String, val level: Int = 0) : Piece
    data class Point(val mark: String, val text: String, val depth: Int = 0) : Piece
    data class Code(val text: String) : Piece
    data class Quote(val pieces: List<Piece>) : Piece
    data class Grid(val rows: List<List<String>>) : Piece
    data object Divide : Piece
}

data class Run(val text: String, val bold: Boolean = false, val leaning: Boolean = false, val struck: Boolean = false, val code: Boolean = false, val link: String? = null)

private val FENCE = Regex("""( *)(`{3,}|~{3,})[^`]*""")
private val TITLE = Regex(""" {0,3}(#{1,6}) +(.*?)(?: +#+)? *""")
private val DIVIDE = Regex(""" {0,3}([-*_])(?: *\1){2,} *""")
private val POINT = Regex("""( *)([-*+•]|\d{1,9}[.)]) +(.*)""")
private val TASK = Regex("""\[([ xX])] +(.*)""")
private val RULE = Regex(""" *\|? *:?-+:? *(?:\| *:?-+:? *)*\|? *""")
private val CELL = Regex("""(?<!\\)\|""")
private val MARKS = Regex(
    listOf(
        """\\([\\`*_\{\}\[\]()#+.!|~<>-])""",
        """(`+)(.+?)(?<!`)\2(?!`)""",
        """!?\[((?:[^\[\]]|\[[^\[\]]*\])*)\]\((<[^<>]*>|[^()\s]*(?:\([^()\s]*\)[^()\s]*)*)(?:\s+"[^"]*")?\)""",
        """\*\*(?=\S)(.+?)(?<=\S)\*\*(?!\*)""",
        """(?<!\w)__(?=\S)(.+?)(?<=\S)__(?!\w)""",
        """~~(?=\S)(.+?)(?<=\S)~~""",
        """\*(?=[^\s*])(.+?)(?<=[^\s*])\*(?!\*)""",
        """(?<!\w)_(?=[^\s_])(.+?)(?<=[^\s_])_(?!\w)""",
        """<(https?://[^\s<>]+)>""",
        """(https?://[^\s<>]*[^\s<>.,;:!?)\]'"*_`])""",
    ).joinToString("|"),
    RegexOption.DOT_MATCHES_ALL,
)

private fun cells(line: String) = line.trim().removePrefix("|").removeSuffix("|").split(CELL).map { it.trim().replace("\\|", "|") }

fun pieces(text: String): List<Piece> {
    val lines = text.replace("\t", "    ").lines()
    val found = mutableListOf<Piece>()
    val depths = ArrayDeque<Int>()
    var open = false
    var at = 0
    while (at < lines.size) {
        val line = lines[at++]
        val fence = FENCE.matchEntire(line)
        val title = TITLE.matchEntire(line)
        val point = POINT.matchEntire(line)
        val last = found.lastOrNull()
        when {
            line.isBlank() -> open = false
            fence != null -> {
                val (indent, mark) = fence.destructured
                val body = lines.drop(at).takeWhile { !it.trim().startsWith(mark) }
                at += body.size + 1
                found += Piece.Code(body.joinToString("\n") { it.removePrefix(indent) })
                open = false
            }
            title != null -> {
                found += Piece.Words(title.groupValues[2], title.groupValues[1].length)
                depths.clear()
                open = false
            }
            DIVIDE.matches(line) -> {
                found += Piece.Divide
                depths.clear()
                open = false
            }
            line.trimStart().startsWith(">") -> {
                val more = lines.drop(at).takeWhile { it.trimStart().startsWith(">") }
                at += more.size
                found += Piece.Quote(pieces((listOf(line) + more).joinToString("\n") { it.trimStart().removePrefix(">").removePrefix(" ") }))
                open = false
            }
            '|' in line && at < lines.size && '|' in lines[at] && RULE.matches(lines[at]) -> {
                val rows = lines.drop(at + 1).takeWhile { '|' in it }
                at += rows.size + 1
                val head = cells(line)
                found += Piece.Grid(listOf(head) + rows.map { row -> cells(row).let { cells -> head.indices.map { cells.getOrElse(it) { "" } } } })
                open = false
            }
            point != null -> {
                val (indent, mark, said) = point.destructured
                while (depths.isNotEmpty() && depths.last() > indent.length) depths.removeLast()
                if (depths.isEmpty() || depths.last() < indent.length) depths += indent.length
                val task = TASK.matchEntire(said)
                found += when {
                    task != null -> Piece.Point(if (task.groupValues[1] == " ") "○" else "✓", task.groupValues[2], depths.lastIndex)
                    else -> Piece.Point(if (mark.length > 1) mark else "•", said, depths.lastIndex)
                }
                open = true
            }
            open && last is Piece.Words -> found[found.lastIndex] = last.copy(text = "${last.text}\n${line.trim()}")
            open && last is Piece.Point -> found[found.lastIndex] = last.copy(text = "${last.text}\n${line.trim()}")
            line.startsWith("  ") && depths.isNotEmpty() -> {
                found += Piece.Point("", line.trim(), depths.lastIndex)
                open = true
            }
            else -> {
                depths.clear()
                found += Piece.Words(line.trim())
                open = true
            }
        }
    }
    return found
}

fun runs(text: String, like: Run = Run("")): List<Run> = buildList {
    var at = 0
    MARKS.findAll(text).forEach { match ->
        if (match.range.first > at) add(like.copy(text = text.substring(at, match.range.first)))
        at = match.range.last + 1
        val (escaped, _, code, label, address, bold, strong, struck, leaning, slanted) = match.destructured
        val (pointed, bare) = match.groupValues.takeLast(2)
        when {
            escaped.isNotEmpty() -> add(like.copy(text = escaped))
            code.isNotEmpty() -> add(like.copy(text = if (code.startsWith(" ") && code.endsWith(" ") && code.isNotBlank()) code.substring(1, code.length - 1) else code, code = true))
            bold.isNotEmpty() || strong.isNotEmpty() -> addAll(runs(bold + strong, like.copy(bold = true)))
            struck.isNotEmpty() -> addAll(runs(struck, like.copy(struck = true)))
            leaning.isNotEmpty() || slanted.isNotEmpty() -> addAll(runs(leaning + slanted, like.copy(leaning = true)))
            pointed.isNotEmpty() || bare.isNotEmpty() -> add(like.copy(text = pointed + bare, link = like.link ?: (pointed + bare)))
            else -> addAll(runs(label, like.copy(link = address.removeSurrounding("<", ">"))))
        }
    }
    if (at < text.length) add(like.copy(text = text.substring(at)))
}

private fun Piece.lines(): List<String> = when (this) {
    is Piece.Words -> listOf(text)
    is Piece.Point -> listOf(text)
    is Piece.Code -> listOf(text)
    is Piece.Quote -> pieces.flatMap { it.lines() }
    is Piece.Grid -> rows.map { it.joinToString("  ") }
    Piece.Divide -> emptyList()
}

fun plain(text: String) = pieces(text).flatMap { it.lines() }.joinToString("\n") { line -> runs(line).joinToString("") { it.text } }

@Composable
private fun said(text: String): AnnotatedString {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    return remember(text, palette) {
        buildAnnotatedString {
            runs(text).forEach { run ->
                val web = run.link?.takeIf { it.startsWith("https://") || it.startsWith("http://") }
                val style = SpanStyle(
                    fontWeight = if (run.bold) FontWeight.SemiBold else null,
                    fontStyle = if (run.leaning) FontStyle.Italic else null,
                    fontFamily = if (run.code) FontFamily.Monospace else null,
                    background = if (run.code) palette.raised else Color.Unspecified,
                    textDecoration = if (run.struck) TextDecoration.LineThrough else if (web != null) TextDecoration.Underline else null,
                )
                if (web == null) withStyle(style) { append(run.text) }
                else withLink(LinkAnnotation.Clickable(web, TextLinkStyles(style)) { slate.act("link") { put("url", web) } }) { append(run.text) }
            }
        }
    }
}

@Composable
fun Markdown(text: String, style: TextStyle = Type.body) = remember(text) { pieces(text) }.forEach { Formatted(it, style) }

@Composable
fun Formatted(piece: Piece, style: TextStyle = Type.body) {
    val palette = LocalPalette.current
    when (piece) {
        is Piece.Words -> Text(
            said(piece.text),
            if (piece.level > 0) Modifier.padding(top = 8.dp) else Modifier,
            style = if (piece.level == 0) style else if (piece.level < 3) Type.headline else Type.strong,
        )
        is Piece.Point -> Row(Modifier.fillMaxWidth().padding(start = 20.dp * piece.depth), Arrangement.spacedBy(8.dp)) {
            Text(AnnotatedString(piece.mark), Modifier.widthIn(min = 14.dp), palette.muted, Type.body)
            Text(said(piece.text), Modifier.weight(1f), style = Type.body)
        }
        is Piece.Code -> Box(Modifier.fillMaxWidth().clip(ControlShape).background(palette.raised).horizontalScroll(rememberScrollState()).padding(14.dp)) {
            Text(AnnotatedString(piece.text), style = Type.small.copy(fontFamily = FontFamily.Monospace))
        }
        is Piece.Quote -> CompositionLocalProvider(LocalContentColor provides palette.muted) {
            Column(Modifier.fillMaxWidth().drawBehind { drawRect(palette.outline, size = Size(3.dp.toPx(), size.height)) }.padding(start = 16.dp), Arrangement.spacedBy(8.dp)) {
                piece.pieces.forEach { Formatted(it) }
            }
        }
        is Piece.Grid -> Table(piece.rows)
        Piece.Divide -> Box(Modifier.padding(vertical = 8.dp).fillMaxWidth().height(1.dp).background(palette.outline))
    }
}

@Composable
private fun Table(rows: List<List<String>>) {
    val palette = LocalPalette.current
    val shares = remember(rows) { rows.first().indices.map { column -> rows.maxOf { plain(it[column]).length }.coerceIn(10, 40).toFloat() } }
    Column(Modifier.fillMaxWidth().clip(ControlShape).background(palette.raised).padding(horizontal = 14.dp, vertical = 4.dp)) {
        rows.forEachIndexed { index, row ->
            if (index > 0) Box(Modifier.fillMaxWidth().height(1.dp).background(palette.outline))
            Row(Modifier.fillMaxWidth().padding(vertical = 8.dp), Arrangement.spacedBy(14.dp)) {
                row.forEachIndexed { column, cell -> Text(said(cell), Modifier.weight(shares[column]), style = if (index == 0) Type.label else Type.small) }
            }
        }
    }
}
