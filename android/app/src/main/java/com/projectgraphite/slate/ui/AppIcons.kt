package com.projectgraphite.slate.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Base64
import androidx.compose.foundation.Image
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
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
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.io.File
import java.util.concurrent.ConcurrentHashMap

private val greyscale = ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(0f) })

fun decodeImage(bytes: ByteArray): ImageBitmap? = BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()

fun pictureFilter(colour: Boolean): ColorFilter? = if (colour) null else greyscale

class CoverArt(art: Art) {
    val key = art.key
    val image = art.image?.let { decodeImage(Base64.decode(it, Base64.DEFAULT)) }
    val colour = image?.let { Color(Bitmap.createScaledBitmap(it.asAndroidBitmap(), 1, 1, true).getPixel(0, 0)) }
}

class AppIcons(cache: File, private val link: Link) {
    private val folder = File(cache, "icons")
    private val loaded = ConcurrentHashMap<String, ImageBitmap>()

    fun known(kind: String, id: String): ImageBitmap? = loaded["$kind:$id"]

    suspend fun load(kind: String, id: String): ImageBitmap? = known(kind, id) ?: withContext(Dispatchers.IO) {
        val file = File(folder, hex(sha256("$kind:$id".toByteArray())).take(24))
        val bytes = if (file.exists()) file.readBytes() else try {
            Base64.decode(link.act("icon") { put(kind, id) }.jsonPrimitive.content, Base64.DEFAULT).also {
                folder.mkdirs()
                file.writeBytes(it)
            }
        } catch (_: ActionFailed) {
            return@withContext null
        }
        decodeImage(bytes)?.also { loaded["$kind:$id"] = it }
    }
}

@Composable
fun AppIcon(kind: String, id: String, modifier: Modifier = Modifier, colour: Boolean, fallback: @Composable () -> Unit) {
    val slate = LocalSlate.current
    val state by slate.link.state.collectAsStateWithLifecycle()
    val image by produceState(slate.icons.known(kind, id), id, state is LinkState.Connected) {
        for (wait in listOf(0L, 2_000L, 10_000L)) {
            delay(wait)
            value = slate.icons.load(kind, id)
            if (value != null) break
        }
    }
    image?.let { Image(it, null, modifier, colorFilter = pictureFilter(colour)) } ?: fallback()
}
