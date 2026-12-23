package com.projectgraphite.slate.sense

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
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
import android.hardware.camera2.CaptureResult
import android.hardware.camera2.TotalCaptureResult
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
import kotlin.math.max

private const val LOOK_WIDTH = 160
private const val LOOK_EVERY = 500L
private const val PREVIEW_WIDTH = 1_280
private const val SCAN_WIDTH = 2_000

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

                        override fun onDisconnected(camera: CameraDevice) = gone(camera, "Another app took the camera")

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

fun Image.brightness(): Picture {
    val plane = planes[0]
    val light = FloatArray(GRID_WIDTH * GRID_HEIGHT)
    val (cellWidth, cellHeight) = width / GRID_WIDTH to height / GRID_HEIGHT
    for (row in 0 until GRID_HEIGHT) for (column in 0 until GRID_WIDTH) {
        var sum = 0
        for (down in 0 until 6) for (across in 0 until 6) {
            sum += plane.buffer.get((row * cellHeight + down * cellHeight / 6) * plane.rowStride + (column * cellWidth + across * cellWidth / 6) * plane.pixelStride).toInt() and 0xff
        }
        light[row * GRID_WIDTH + column] = sum / 36f
    }
    return Picture(GRID_WIDTH, GRID_HEIGHT, light)
}

private fun Image.small(degrees: Int): Bitmap {
    val plane = planes[0]
    val step = width / LOOK_WIDTH
    val (across, down) = LOOK_WIDTH to height / step
    val pixels = IntArray(across * down) { at ->
        val light = plane.buffer.get(at / across * step * plane.rowStride + at % across * step * plane.pixelStride).toInt() and 0xff
        Color.rgb(light, light, light)
    }
    val flat = Bitmap.createBitmap(pixels, across, down, Bitmap.Config.RGB_565)
    return Bitmap.createBitmap(flat, 0, 0, across and 1.inv(), down and 1.inv(), Matrix().apply { postRotate(degrees.toFloat()) }, false).copy(Bitmap.Config.RGB_565, false)
}

private fun Image.look(degrees: Int): List<Float> {
    val picture = small(degrees)
    val found = arrayOfNulls<FaceDetector.Face>(3)
    val count = FaceDetector(picture.width, picture.height, found.size).findFaces(picture, found)
    return found.take(count).filterNotNull().filter { it.confidence() > 0.45f }.map { it.eyesDistance() / picture.width }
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

suspend fun Context.watch(wide: Int, rotation: () -> Int, see: (Image, List<Float>, Int) -> Unit) = camera(front = true) { lens ->
    val able = lens.about[CameraCharacteristics.STATISTICS_INFO_AVAILABLE_FACE_DETECT_MODES]?.contains(CameraMetadata.STATISTICS_FACE_DETECT_MODE_SIMPLE) == true
    val field = lens.about[CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE]
    var faces = emptyList<Float>()
    var looked = 0L
    val reader = lens.reader(ImageFormat.YUV_420_888, wide) { image ->
        val degrees = upright(lens.sensor, rotation(), front = true)
        val now = SystemClock.elapsedRealtime()
        if (!able && now - looked > LOOK_EVERY) {
            looked = now
            faces = image.look(degrees)
        }
        see(image, faces, degrees)
    }
    val slow = lens.about[CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES]?.filter { it.upper in 10..15 }?.minByOrNull { it.lower }
    val request = lens.device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply {
        addTarget(reader.surface)
        slow?.let { set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, it) }
        if (able) set(CaptureRequest.STATISTICS_FACE_DETECT_MODE, CameraMetadata.STATISTICS_FACE_DETECT_MODE_SIMPLE)
    }
    val results = object : CameraCaptureSession.CaptureCallback() {
        override fun onCaptureCompleted(session: CameraCaptureSession, request: CaptureRequest, result: TotalCaptureResult) {
            if (able && field != null) faces = result[CaptureResult.STATISTICS_FACES].orEmpty().filter { it.score >= 50 }.map { max(it.bounds.width(), it.bounds.height()) / field.width().toFloat() }
        }
    }
    lens.session(listOf(reader.surface)).setRepeatingRequest(request.build(), results, lens.handler)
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
