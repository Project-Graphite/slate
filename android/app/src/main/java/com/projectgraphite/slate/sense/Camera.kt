package com.projectgraphite.slate.sense

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageFormat
import android.graphics.Matrix
import android.graphics.Rect
import android.graphics.YuvImage
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.media.FaceDetector
import android.media.Image
import android.media.ImageReader
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.util.Size
import android.view.Surface
import android.view.SurfaceHolder
import com.projectgraphite.slate.link.ActionFailed
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.channels.ReceiveChannel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.util.concurrent.atomic.AtomicReference
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlin.math.abs

private const val LOOK_WIDTH = 320
private const val PREVIEW_WIDTH = 1_280
private const val SCAN_WIDTH = 2_000
private const val EARLY = 30L

private fun Array<Size>.atLeast(wide: Int) =
    filter { it.width >= wide && abs(it.width * 3 - it.height * 4) < it.height }.minByOrNull { it.width * it.height } ?: maxBy { it.width * it.height }

fun Context.cameraId(front: Boolean): String? {
    val cameras = getSystemService(CameraManager::class.java)
    val facing = if (front) CameraMetadata.LENS_FACING_FRONT else CameraMetadata.LENS_FACING_BACK
    return cameras.cameraIdList.firstOrNull { cameras.getCameraCharacteristics(it)[CameraCharacteristics.LENS_FACING] == facing }
}

fun Context.backCamera(): Pair<Size, Int>? = cameraId(front = false)?.let { id ->
    val about = getSystemService(CameraManager::class.java).getCameraCharacteristics(id)
    about[CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP]!!.getOutputSizes(SurfaceHolder::class.java).atLeast(PREVIEW_WIDTH) to about[CameraCharacteristics.SENSOR_ORIENTATION]!!
}

class Lens(val device: CameraDevice, val about: CameraCharacteristics, val handler: Handler, private val lost: CompletableDeferred<Unit>) {
    val sensor = about[CameraCharacteristics.SENSOR_ORIENTATION]!!
    private val readers = mutableListOf<ImageReader>()

    fun reader(format: Int, wide: Int, take: (Image) -> Unit): ImageReader {
        val size = about[CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP]!!.getOutputSizes(format).atLeast(wide)
        return ImageReader.newInstance(size.width, size.height, format, 3).also { made ->
            readers += made
            made.setOnImageAvailableListener({ it.acquireLatestImage()?.use(take) }, handler)
        }
    }

    fun close() {
        device.close()
        handler.post { readers.forEach(ImageReader::close) }
    }

    @Suppress("DEPRECATION")
    suspend fun session(surfaces: List<Surface>): CameraCaptureSession = suspendCancellableCoroutine { waiting ->
        device.createCaptureSession(
            surfaces,
            object : CameraCaptureSession.StateCallback() {
                override fun onConfigured(session: CameraCaptureSession) = waiting.resume(session)

                override fun onConfigureFailed(session: CameraCaptureSession) = waiting.resumeWithException(ActionFailed("The camera could not be started"))
            },
            handler,
        )
    }

    suspend fun stay() = lost.await()
}

@SuppressLint("MissingPermission")
suspend fun <T> Context.camera(front: Boolean, use: suspend (Lens) -> T): T {
    val cameras = getSystemService(CameraManager::class.java)
    val id = cameraId(front) ?: throw ActionFailed("This device has no such camera")
    val thread = HandlerThread("senses camera").apply { start() }
    val handler = Handler(thread.looper)
    val lost = CompletableDeferred<Unit>()
    var lens: Lens? = null
    try {
        val device = withContext(NonCancellable) {
            suspendCancellableCoroutine { waiting ->
                cameras.openCamera(
                    id,
                    object : CameraDevice.StateCallback() {
                        override fun onOpened(camera: CameraDevice) = waiting.resume(camera)

                        override fun onDisconnected(camera: CameraDevice) = gone(camera, "Another app is using the camera")

                        override fun onError(camera: CameraDevice, error: Int) = gone(camera, "The camera stopped, error $error")

                        private fun gone(camera: CameraDevice, why: String) {
                            val failed = ActionFailed(why)
                            if (waiting.isActive) {
                                camera.close()
                                waiting.resumeWithException(failed)
                            }
                            lost.completeExceptionally(failed)
                        }
                    },
                    handler,
                )
            }
        }
        return use(Lens(device, cameras.getCameraCharacteristics(id), handler, lost).also { lens = it })
    } catch (error: CameraAccessException) {
        throw ActionFailed("The camera could not be opened: ${error.message}")
    } finally {
        lens?.close()
        thread.quitSafely()
    }
}

fun upright(sensor: Int, display: Int, front: Boolean) = (if (front) sensor + display * 90 else sensor - display * 90).mod(360)

class Glimpse {
    private val flat = Picture(GRID_WIDTH, GRID_HEIGHT, FloatArray(GRID_WIDTH * GRID_HEIGHT))
    private val lying = Picture(GRID_WIDTH, GRID_HEIGHT, FloatArray(GRID_WIDTH * GRID_HEIGHT))
    private val upright = Picture(GRID_HEIGHT, GRID_WIDTH, FloatArray(GRID_WIDTH * GRID_HEIGHT))

    fun of(image: Image, degrees: Int): Picture {
        val plane = image.planes[0]
        val pixels = plane.buffer
        val cellWidth = image.width / GRID_WIDTH
        val cellHeight = image.height / GRID_HEIGHT
        for (row in 0 until GRID_HEIGHT) for (column in 0 until GRID_WIDTH) {
            var sum = 0
            for (down in 0 until 6) for (across in 0 until 6) {
                sum += pixels.get((row * cellHeight + down * cellHeight / 6) * plane.rowStride + (column * cellWidth + across * cellWidth / 6) * plane.pixelStride).toInt() and 0xff
            }
            flat.light[row * GRID_WIDTH + column] = sum / 36f
        }
        return flat.turned(degrees, if (degrees % 180 == 0) lying else upright)
    }
}

class Faces {
    private val found = arrayOfNulls<FaceDetector.Face>(1)
    private var line = ByteArray(0)
    private var pixels = IntArray(0)
    private var picture: Bitmap? = null
    private var detector: FaceDetector? = null

    fun any(image: Image, degrees: Int): Boolean {
        val plane = image.planes[0]
        val step = maxOf(1, image.width / LOOK_WIDTH)
        val across = image.width / step and 1.inv()
        val down = image.height / step and 1.inv()
        val wide = if (degrees % 180 == 0) across else down
        val high = if (degrees % 180 == 0) down else across
        var into = picture
        var finds = detector
        if (into == null || finds == null || into.width != wide || into.height != high) {
            line = ByteArray(image.width)
            pixels = IntArray(wide * high)
            into = Bitmap.createBitmap(wide, high, Bitmap.Config.RGB_565).also { picture = it }
            finds = FaceDetector(wide, high, found.size).also { detector = it }
        }
        for (row in 0 until down) {
            plane.buffer.position(row * step * plane.rowStride)
            plane.buffer.get(line)
            for (column in 0 until across) {
                val at = when (degrees) {
                    90 -> column * wide + down - 1 - row
                    180 -> (down - 1 - row) * wide + across - 1 - column
                    270 -> (across - 1 - column) * wide + row
                    else -> row * wide + column
                }
                pixels[at] = -0x1000000 or (line[column * step].toInt() and 0xff) * 0x10101
            }
        }
        into.setPixels(pixels, 0, wide, 0, 0, wide, high)
        return finds.findFaces(into, found) > 0 && found[0]!!.confidence() > 0.45f
    }
}

fun Image.jpeg(degrees: Int): ByteArray {
    val (light, blue, red) = planes
    val all = ByteArray(width * height * 3 / 2)
    for (row in 0 until height) for (column in 0 until width) all[row * width + column] = light.buffer.get(row * light.rowStride + column * light.pixelStride)
    for (row in 0 until height / 2) for (column in 0 until width / 2) {
        val to = width * height + row * width + column * 2
        all[to] = red.buffer.get(row * red.rowStride + column * red.pixelStride)
        all[to + 1] = blue.buffer.get(row * blue.rowStride + column * blue.pixelStride)
    }
    val out = ByteArrayOutputStream()
    YuvImage(all, ImageFormat.NV21, width, height, null).compressToJpeg(Rect(0, 0, width, height), 92, out)
    return out.toByteArray().turned(degrees)
}

fun ByteArray.turned(degrees: Int): ByteArray {
    if (degrees == 0) return this
    val picture = BitmapFactory.decodeByteArray(this, 0, size)
    val out = ByteArrayOutputStream()
    Bitmap.createBitmap(picture, 0, 0, picture.width, picture.height, Matrix().apply { postRotate(degrees.toFloat()) }, true).compress(Bitmap.CompressFormat.JPEG, 92, out)
    return out.toByteArray()
}

suspend fun Context.watch(wide: Int, rotation: () -> Int, every: () -> Long = { 0 }, see: (Image, Int) -> Unit) = camera(front = true) { lens ->
    var due = 0L
    val reader = lens.reader(ImageFormat.YUV_420_888, wide) {
        val now = SystemClock.elapsedRealtime()
        if (now >= due) {
            see(it, upright(lens.sensor, rotation(), front = true))
            due = now + every() - EARLY
        }
    }
    val slow = lens.about[CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES]?.filter { it.upper in 5..15 }?.minWithOrNull(compareBy({ it.upper }, { it.lower }))
    val request = lens.device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply {
        addTarget(reader.surface)
        slow?.let { set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, it) }
    }
    lens.session(listOf(reader.surface)).setRepeatingRequest(request.build(), null, lens.handler)
    lens.stay()
}

suspend fun Context.preview(surface: Surface, rotation: () -> Int, shots: ReceiveChannel<CompletableDeferred<ByteArray>>) = camera(front = false) { lens ->
    val waiting = AtomicReference<CompletableDeferred<ByteArray>?>()
    val reader = lens.reader(ImageFormat.JPEG, SCAN_WIDTH) { image ->
        val bytes = image.planes[0].buffer.let { ByteArray(it.remaining()).also(it::get) }
        waiting.getAndSet(null)?.complete(bytes.turned(upright(lens.sensor, rotation(), front = false)))
    }
    if (!surface.isValid) throw ActionFailed("The camera view was closed")
    val session = lens.session(listOf(surface, reader.surface))
    val focus = lens.about[CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES]?.contains(CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE) == true
    val request = { template: Int, target: Surface ->
        lens.device.createCaptureRequest(template).apply {
            addTarget(target)
            if (focus) set(CaptureRequest.CONTROL_AF_MODE, CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE)
        }.build()
    }
    session.setRepeatingRequest(request(CameraDevice.TEMPLATE_PREVIEW, surface), null, lens.handler)
    coroutineScope {
        launch { lens.stay() }
        for (shot in shots) {
            waiting.set(shot)
            session.capture(request(CameraDevice.TEMPLATE_STILL_CAPTURE, reader.surface), null, lens.handler)
        }
    }
}
