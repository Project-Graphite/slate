package com.projectgraphite.slate.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Typeface
import android.net.Uri
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Face
import com.projectgraphite.slate.board.MARK_PICTURE
import com.projectgraphite.slate.board.OWN_FONT_FILE
import com.projectgraphite.slate.link.hex
import com.projectgraphite.slate.link.sha256
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.concurrent.ConcurrentHashMap

private const val LARGEST = 2048

private fun shrunk(largest: Int, decode: (BitmapFactory.Options) -> Bitmap?): Bitmap? {
    val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    decode(options)
    if (options.outWidth <= 0) return null
    options.inSampleSize = generateSequence(1) { it * 2 }.first { maxOf(options.outWidth, options.outHeight) / it <= largest }
    options.inJustDecodeBounds = false
    return decode(options)
}

fun Board.files(): Set<String> = pictures() + if (preferences.font == Face.OWN || pages.any { it.look["font"] == Face.OWN.name }) setOf(OWN_FONT_FILE) else emptySet()

fun Board.pictures(): Set<String> {
    val all = pages + saved.flatMap { it.pages }
    val marks = all.flatMap { page -> listOf(page.icon) + page.tiles.flatMap { tile -> tile.keys.map { it.icon } } }
        .filter { it.startsWith(MARK_PICTURE) }.map { it.removePrefix(MARK_PICTURE) }
    val walls = listOf(preferences.wallpaper, preferences.aodOwn) + all.mapNotNull { it.look["wallpaper"] }
    return (marks + walls).filter(String::isNotEmpty).toSet()
}

class Pictures(private val folder: File) {
    private val loaded = ConcurrentHashMap<String, ImageBitmap>()
    var changes by mutableIntStateOf(0)
        private set

    private fun file(id: String) = File(folder, File(id).name)

    fun bytes(id: String): ByteArray? = file(id).takeIf(File::isFile)?.readBytes()

    fun put(id: String, bytes: ByteArray) {
        folder.mkdirs()
        file(id).writeBytes(bytes)
        loaded.keys.removeAll { it == id || it.startsWith("$id:") }
        changes++
    }

    fun add(bytes: ByteArray): String? {
        val picture = shrunk(LARGEST) { BitmapFactory.decodeByteArray(bytes, 0, bytes.size, it) } ?: return null
        val written = ByteArrayOutputStream()
        picture.compress(if (picture.hasAlpha()) Bitmap.CompressFormat.PNG else Bitmap.CompressFormat.JPEG, 88, written)
        return hex(sha256(written.toByteArray())).take(20).also { put(it, written.toByteArray()) }
    }

    fun add(context: Context, from: Uri): String? = context.contentResolver.openInputStream(from)?.use { add(it.readBytes()) }

    fun known(id: String, blur: Int, side: Int): ImageBitmap? = loaded["$id:$blur:$side"]

    fun load(id: String, blur: Int, side: Int): ImageBitmap? = known(id, blur, side) ?: file(id).takeIf(File::isFile)?.let { source ->
        val full = shrunk(side) { BitmapFactory.decodeFile(source.path, it) } ?: return null
        val shown = if (blur == 0) full else Bitmap.createScaledBitmap(full, maxOf(full.width / (blur * 2), 8), maxOf(full.height / (blur * 2), 8), true)
        shown.prepareToDraw()
        shown.asImageBitmap().also { loaded["$id:$blur:$side"] = it }
    }

    fun typeface(bytes: ByteArray): Boolean {
        folder.mkdirs()
        val trial = File(folder, "$OWN_FONT_FILE.new").apply { writeBytes(bytes) }
        val works = Typeface.Builder(trial).build().let { it != null && it != Typeface.DEFAULT }
        if (works) put(OWN_FONT_FILE, bytes)
        trial.delete()
        return works
    }

    fun family(face: Face): FontFamily = when (face) {
        Face.PLAIN -> FontFamily.Default
        Face.CONDENSED -> FontFamily(Typeface.create("sans-serif-condensed", Typeface.NORMAL))
        Face.LIGHT -> FontFamily(Typeface.create("sans-serif-light", Typeface.NORMAL))
        Face.SERIF -> FontFamily.Serif
        Face.MONO -> FontFamily.Monospace
        Face.CASUAL -> FontFamily(Typeface.create("casual", Typeface.NORMAL))
        Face.OWN -> own()
    }

    private fun own(): FontFamily {
        val source = file(OWN_FONT_FILE).takeIf { changes >= 0 && it.isFile } ?: return FontFamily.Default
        if (!variable(source.readBytes())) return FontFamily(Font(source))
        return FontFamily(
            listOf(FontWeight.Light, FontWeight.Normal, FontWeight.Medium, FontWeight.SemiBold, FontWeight.Bold)
                .map { Font(source, it, variationSettings = FontVariation.Settings(FontVariation.weight(it.weight))) },
        )
    }

    private fun variable(bytes: ByteArray): Boolean {
        if (bytes.size < 12) return false
        val tables = (bytes[4].toInt() and 255 shl 8) or (bytes[5].toInt() and 255)
        return (0 until tables).any { index -> (12 + index * 16).let { it + 4 <= bytes.size && String(bytes, it, 4, Charsets.ISO_8859_1) == "fvar" } }
    }
}

@Composable
fun rememberPicture(id: String, blur: Int = 0, side: Int = LARGEST): ImageBitmap? {
    val pictures = LocalSlate.current.pictures
    val picture by produceState(pictures.known(id, blur, side), id, blur, pictures.changes) {
        value = withContext(Dispatchers.IO) { pictures.load(id, blur, side) }
    }
    return picture
}
