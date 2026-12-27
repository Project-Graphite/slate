package com.projectgraphite.slate.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Base64
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Art
import com.projectgraphite.slate.link.Link
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.hex
import com.projectgraphite.slate.link.sha256
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.io.File

private const val IN_MEMORY = 48 * 1024 * 1024
private const val WIDEST = 400
private const val DAY = 86_400_000L
private const val LONGEST_WAIT = 60_000L
private val IconShape = RoundedCornerShape(24)
private val greyscale = ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(0f) })

fun decodeImage(bytes: ByteArray): ImageBitmap? = BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()

fun pictureFilter(colour: Boolean): ColorFilter? = if (colour) null else greyscale

fun ImageBitmap.softened() = listOf(128, 64, 32, 16, 8, 16, 32, 64, 128).fold(asAndroidBitmap()) { picture, side -> Bitmap.createScaledBitmap(picture, side, side, true) }.asImageBitmap()

class CoverArt(art: Art) {
    val key = art.key
    val image = art.image?.let { decodeImage(Base64.decode(it, Base64.DEFAULT)) }
    val soft = image?.softened()
    val colour = image?.let { Color(Bitmap.createScaledBitmap(it.asAndroidBitmap(), 1, 1, true).getPixel(0, 0)) }
}

private fun smallImage(bytes: ByteArray) = BitmapFactory.Options().run {
    inJustDecodeBounds = true
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, this)
    inJustDecodeBounds = false
    inSampleSize = if (outWidth > WIDEST) 2 else 1
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, this)?.asImageBitmap()
}

class AppIcons(cache: File, private val link: Link) {
    private val folder = File(cache, "icons")
    private val loaded = object : LruCache<String, ImageBitmap>(IN_MEMORY) {
        override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4
    }
    private val none = LruCache<String, Long>(1_000)
    private val asking = Semaphore(4)

    fun known(kind: String, id: String): ImageBitmap? = loaded["$kind:$id"]

    suspend fun load(kind: String, id: String, ask: Boolean, show: (ImageBitmap?) -> Unit): Boolean = withContext(Dispatchers.IO) {
        val key = "$kind:$id"
        val file = File(folder, hex(sha256(key.toByteArray())).take(24))
        val kept = loaded[key] ?: file.takeIf(File::exists)?.let { smallImage(it.readBytes()) }?.also { loaded.put(key, it) }
        if (kept != null) show(kept)
        val now = System.currentTimeMillis()
        if (!ask || now - (if (kept == null) none[key] ?: 0 else file.lastModified()) < DAY) return@withContext true
        val sent = try {
            asking.withPermit { link.act(if (kind == "game") "game.cover" else "icon") { put(kind, id) } }
        } catch (_: ActionFailed) {
            return@withContext false
        }
        val bytes = if (sent is JsonNull) null else Base64.decode(sent.jsonPrimitive.content, Base64.DEFAULT)
        val image = bytes?.let(::smallImage)
        if (image == null) {
            none.put(key, now)
            loaded.remove(key)
            file.delete()
        } else {
            loaded.put(key, image)
            folder.mkdirs()
            file.writeBytes(bytes)
        }
        show(image)
        true
    }
}

@Composable
fun rememberIcon(kind: String, id: String): ImageBitmap? {
    val slate = LocalSlate.current
    val state by slate.link.state.collectAsStateWithLifecycle()
    val image by produceState(slate.icons.known(kind, id), kind, id, state is LinkState.Connected) {
        value = slate.icons.known(kind, id)
        var wait = 2_000L
        while (!slate.icons.load(kind, id, state is LinkState.Connected) { value = it }) {
            delay(wait)
            wait = (wait * 2).coerceAtMost(LONGEST_WAIT)
        }
    }
    return image
}

@Composable
fun AppIcon(kind: String, id: String, modifier: Modifier = Modifier, colour: Boolean, name: String = id) {
    rememberIcon(kind, id)?.let { Image(it, null, if (it.width == it.height) modifier else modifier.clip(IconShape), contentScale = ContentScale.Crop, colorFilter = pictureFilter(colour)) } ?: LetterTile(name, modifier)
}

fun initial(name: String) = name.firstOrNull(Char::isLetterOrDigit)?.uppercaseChar()?.toString() ?: "?"

@Composable
fun LetterTile(name: String, modifier: Modifier = Modifier) {
    val palette = LocalPalette.current
    BoxWithConstraints(modifier.clip(IconShape).background(palette.raised).border(1.dp, palette.outline, IconShape).clearAndSetSemantics {}, Alignment.Center) {
        val height = with(LocalDensity.current) { (minOf(maxWidth, maxHeight) * 0.46f).toSp() }
        Text(AnnotatedString(initial(name)), color = palette.muted, style = Type.strong.copy(fontSize = height, lineHeight = height))
    }
}
