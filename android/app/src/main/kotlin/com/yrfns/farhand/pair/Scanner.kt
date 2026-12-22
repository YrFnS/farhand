package com.yrfns.farhand.pair

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.ImageFormat
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.SessionConfiguration
import android.media.Image
import android.media.ImageReader
import android.os.Handler
import android.os.HandlerThread
import android.view.Surface
import com.yrfns.farhand.core.Node

/**
 * The back camera, read for QR codes. `found` and `failed` come on the camera's thread, `found`
 * for each picture with a code in it.
 */
class Scanner(
    context: Context,
    private val preview: Surface,
    private val found: (String) -> Unit,
    private val failed: () -> Unit,
) : AutoCloseable {
    private val manager = context.getSystemService(CameraManager::class.java)
    private val thread = HandlerThread("scanner").apply { start() }
    private val handler = Handler(thread.looper)
    private val reader = ImageReader.newInstance(WIDTH, HEIGHT, ImageFormat.YUV_420_888, 2)
    private var camera: CameraDevice? = null
    private var luma = ByteArray(0)
    private var closed = false

    /** Android still owes an answer to `openCamera`, which may come after [close]. */
    private var opening = false

    /** The camera's permission must have been given. */
    @SuppressLint("MissingPermission")
    fun open() {
        reader.setOnImageAvailableListener({ it.acquireLatestImage()?.use(::read) }, handler)
        try {
            opening = true
            manager.openCamera(back() ?: return refused(), handler::post, Opened())
        } catch (_: CameraAccessException) {
            refused()
        } catch (_: SecurityException) {
            refused()
        } catch (_: IllegalArgumentException) {
            refused()
        }
    }

    private fun refused() {
        opening = false
        failed()
    }

    private fun back(): String? {
        val ids = manager.cameraIdList
        return ids.firstOrNull {
            val facing = manager.getCameraCharacteristics(it).get(CameraCharacteristics.LENS_FACING)
            facing == CameraCharacteristics.LENS_FACING_BACK
        } ?: ids.firstOrNull()
    }

    private inner class Opened : CameraDevice.StateCallback() {
        override fun onOpened(device: CameraDevice) {
            opening = false
            camera = device
            // Left running, it would stay on for as long as the app lives.
            if (closed) return end()
            val outputs = listOf(OutputConfiguration(preview), OutputConfiguration(reader.surface))
            guarded {
                device.createCaptureSession(
                    SessionConfiguration(SessionConfiguration.SESSION_REGULAR, outputs, handler::post, Ready(device)),
                )
            }
        }

        override fun onDisconnected(device: CameraDevice) = lost(device)
        override fun onError(device: CameraDevice, error: Int) = lost(device)

        private fun lost(device: CameraDevice) {
            opening = false
            device.close()
            if (closed) end() else failed()
        }
    }

    private inner class Ready(private val device: CameraDevice) : CameraCaptureSession.StateCallback() {
        override fun onConfigured(session: CameraCaptureSession) = guarded {
            val request = device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply {
                addTarget(preview)
                addTarget(reader.surface)
                set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE)
            }
            session.setRepeatingRequest(request.build(), null, handler)
        }

        override fun onConfigureFailed(session: CameraCaptureSession) = failed()
    }

    private fun guarded(act: () -> Unit) {
        try {
            act()
        } catch (_: CameraAccessException) {
            failed()
        } catch (_: IllegalStateException) {
            // The camera was closed in between, which its own callback reports.
        } catch (_: IllegalArgumentException) {
            // The preview's surface went away. The screen is going too.
        }
    }

    /** The brightness plane alone holds the code. */
    private fun read(image: Image) {
        if (closed) return
        val plane = image.planes[0]
        val data = plane.buffer
        if (luma.size != data.remaining()) luma = ByteArray(data.remaining())
        data.get(luma)
        Node.readQr(luma, image.width, image.height, plane.rowStride)?.let(found)
    }

    override fun close() {
        handler.post {
            closed = true
            if (!opening) end()
        }
    }

    private fun end() {
        camera?.close()
        reader.close()
        thread.quitSafely()
    }

    companion object {
        /** Every camera has this size, and it is enough for a code on a screen. */
        const val WIDTH = 1280
        const val HEIGHT = 720
    }
}
