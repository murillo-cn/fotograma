package app.fotograma.camera

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Rect
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraConstrainedHighSpeedCaptureSession
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata as M
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.CaptureResult
import android.hardware.camera2.TotalCaptureResult
import android.hardware.camera2.params.ColorSpaceTransform
import android.hardware.camera2.params.DynamicRangeProfiles
import android.hardware.camera2.params.MeteringRectangle
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.RggbChannelVector
import android.hardware.camera2.params.SessionConfiguration
import android.os.Build
import android.os.Handler
import android.util.Log
import android.util.Range
import android.util.Rational
import android.view.Surface

/** What the sensor is really doing, also in the automatic modes. */
data class Live(val iso: Int = 0, val shutterNs: Long = 0, val focus: Float = 0f, val fps: Float = 0f)

/**
 * One camera with one output: the GL relay in SDR, or the encoder itself in
 * 10-bit HLG. Every method runs on [handler]'s thread.
 */
class CameraEngine(
    context: Context,
    private val handler: Handler,
    private val onLive: (Live) -> Unit,
    private val onError: (String) -> Unit,
) {
    private val manager = context.getSystemService(CameraManager::class.java)
    private var device: CameraDevice? = null
    private var session: CameraCaptureSession? = null
    private lateinit var lens: Lens
    private lateinit var mode: VideoMode
    private var settings = Settings()
    private var output: Surface? = null
    private var active: Rect? = null
    private var generation = 0
    /** Set by a tap: the lens stays focused there until continuous focus is chosen again. */
    private var tap: MeteringRectangle? = null
    private var autoTransform: ColorSpaceTransform? = null

    private var windowStart = 0L
    private var frames = 0
    private var fps = 0f
    private var lastReport = 0L

    @SuppressLint("MissingPermission")
    fun open(lens: Lens, mode: VideoMode, settings: Settings, output: Surface) {
        close()
        val gen = ++generation
        this.lens = lens; this.mode = mode; this.settings = settings; this.output = output
        tap = null; autoTransform = null; fps = 0f; frames = 0; windowStart = 0
        active = manager.getCameraCharacteristics(lens.physicalId ?: lens.id).get(CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE)
        try {
            manager.openCamera(lens.id, object : CameraDevice.StateCallback() {
                override fun onOpened(camera: CameraDevice) {
                    if (gen != generation) { camera.close(); return }
                    device = camera
                    createSession(camera, gen)
                }
                override fun onDisconnected(camera: CameraDevice) {
                    camera.close()
                    if (gen == generation) { device = null; onError("Outro aplicativo assumiu a câmera") }
                }
                override fun onError(camera: CameraDevice, error: Int) {
                    camera.close()
                    if (gen == generation) { device = null; onError(describe(error)) }
                }
            }, handler)
        } catch (e: Exception) {
            onError("Não foi possível abrir a câmera: ${e.message}")
        }
    }

    fun close() {
        generation++
        runCatching { session?.close() }; session = null
        runCatching { device?.close() }; device = null
    }

    /** Applies settings that do not need a new session. */
    fun update(next: Settings) {
        val locked = next.afLock && !settings.afLock
        val unlocked = !next.afLock && settings.afLock
        settings = next
        if (next.manualFocus) { tap = null }
        if (unlocked) { trigger(M.CONTROL_AF_TRIGGER_CANCEL) }
        repeat()
        if (locked && !next.manualFocus) { trigger(M.CONTROL_AF_TRIGGER_START) }
    }

    /** Back to following the scene after a tap. */
    fun continuousFocus() {
        if (tap == null) return
        trigger(M.CONTROL_AF_TRIGGER_CANCEL)
        tap = null
        repeat()
    }

    /** Focuses on a point of the captured image, 0..1 in sensor orientation. */
    fun focusAt(x: Float, y: Float) {
        val area = active ?: return
        if (!lens.tapFocus || settings.manualFocus) return
        // The video is the largest centred crop of the sensor with its aspect ratio.
        val ratio = mode.width.toFloat() / mode.height
        val w = minOf(area.width().toFloat(), area.height() * ratio); val h = w / ratio
        // Before Android 11 zoom is a crop, and regions are measured on the whole sensor.
        val z = if (Build.VERSION.SDK_INT >= 30) 1f else settings.zoom
        val cx = area.width() / 2f + (x - 0.5f) * w / z; val cy = area.height() / 2f + (y - 0.5f) * h / z
        val side = (w / z * 0.1f).toInt()
        val left = (cx - side / 2).toInt().coerceIn(0, area.width() - side); val top = (cy - side / 2).toInt().coerceIn(0, area.height() - side)
        tap = MeteringRectangle(left, top, side, side, MeteringRectangle.METERING_WEIGHT_MAX - 1)
        trigger(M.CONTROL_AF_TRIGGER_CANCEL)
        repeat()
        trigger(M.CONTROL_AF_TRIGGER_START)
    }

    private fun createSession(camera: CameraDevice, gen: Int) {
        val target = output ?: return
        val callback = object : CameraCaptureSession.StateCallback() {
            override fun onConfigured(s: CameraCaptureSession) {
                if (gen != generation || device !== camera) { s.close(); return }
                session = s
                repeat()
            }
            override fun onConfigureFailed(s: CameraCaptureSession) {
                if (gen == generation) onError("Esta lente recusou ${mode.width}×${mode.height} a ${mode.fps} fps")
            }
        }
        try {
            if (mode.highSpeed) {
                @Suppress("DEPRECATION")
                camera.createConstrainedHighSpeedCaptureSession(listOf(target), callback, handler)
                return
            }
            val out = OutputConfiguration(target)
            lens.physicalId?.let(out::setPhysicalCameraId)
            if (settings.hlg && Build.VERSION.SDK_INT >= 33) out.dynamicRangeProfile = DynamicRangeProfiles.HLG10
            camera.createCaptureSession(SessionConfiguration(SessionConfiguration.SESSION_REGULAR, listOf(out), { handler.post(it) }, callback).apply {
                sessionParameters = request(camera)
            })
        } catch (e: Exception) {
            onError("Não foi possível iniciar a câmera: ${e.message}")
        }
    }

    private fun repeat() {
        val s = session ?: return
        try {
            val r = request(s.device)
            if (s is CameraConstrainedHighSpeedCaptureSession) s.setRepeatingBurst(s.createHighSpeedRequestList(r), results, handler)
            else s.setRepeatingRequest(r, results, handler)
        } catch (e: Exception) {
            Log.w(TAG, "Repeating request failed", e)
            onError("A câmera recusou os ajustes: ${e.message}")
        }
    }

    private fun trigger(action: Int) {
        val s = session ?: return
        if (s is CameraConstrainedHighSpeedCaptureSession || lens.closest <= 0f) return
        runCatching { s.capture(request(s.device, action), null, handler) }.onFailure { Log.w(TAG, "AF trigger failed", it) }
    }

    private fun request(camera: CameraDevice, afTrigger: Int = M.CONTROL_AF_TRIGGER_IDLE): CaptureRequest =
        camera.createCaptureRequest(CameraDevice.TEMPLATE_RECORD).apply {
            output?.let(::addTarget)
            val rate = if (mode.highSpeed) 120 else mode.fps
            set(CaptureRequest.CONTROL_MODE, M.CONTROL_MODE_AUTO)
            set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, Range(rate, rate))
            exposure(); whiteBalance(); focus(afTrigger); zoom()
            if (!mode.highSpeed) {
                if (lens.ois) set(CaptureRequest.LENS_OPTICAL_STABILIZATION_MODE, if (settings.ois) M.LENS_OPTICAL_STABILIZATION_MODE_ON else M.LENS_OPTICAL_STABILIZATION_MODE_OFF)
                set(CaptureRequest.CONTROL_VIDEO_STABILIZATION_MODE, if (settings.eis) M.CONTROL_VIDEO_STABILIZATION_MODE_ON else M.CONTROL_VIDEO_STABILIZATION_MODE_OFF)
                if (lens.torch) set(CaptureRequest.FLASH_MODE, if (settings.torch) M.FLASH_MODE_TORCH else M.FLASH_MODE_OFF)
            }
        }.build()

    private fun CaptureRequest.Builder.exposure() {
        if (settings.manualExposure && !mode.highSpeed) {
            set(CaptureRequest.CONTROL_AE_MODE, M.CONTROL_AE_MODE_OFF)
            set(CaptureRequest.SENSOR_SENSITIVITY, settings.iso)
            set(CaptureRequest.SENSOR_EXPOSURE_TIME, settings.shutterNs)
            set(CaptureRequest.SENSOR_FRAME_DURATION, 1_000_000_000L / mode.fps)
        } else {
            set(CaptureRequest.CONTROL_AE_MODE, M.CONTROL_AE_MODE_ON)
            set(CaptureRequest.CONTROL_AE_EXPOSURE_COMPENSATION, Math.round(settings.ev / lens.evStep).coerceIn(lens.ev.lower, lens.ev.upper))
            set(CaptureRequest.CONTROL_AE_LOCK, settings.aeLock)
            set(CaptureRequest.CONTROL_AE_ANTIBANDING_MODE, M.CONTROL_AE_ANTIBANDING_MODE_AUTO)
        }
    }

    private fun CaptureRequest.Builder.whiteBalance() {
        val wb = lens.wb
        if (!settings.manualWb || wb == Wb.None || mode.highSpeed) {
            set(CaptureRequest.CONTROL_AWB_MODE, M.CONTROL_AWB_MODE_AUTO)
            set(CaptureRequest.CONTROL_AWB_LOCK, settings.awbLock)
            return
        }
        set(CaptureRequest.CONTROL_AWB_MODE, M.CONTROL_AWB_MODE_OFF)
        when (wb) {
            is Wb.Calibrated -> {
                val r = WhiteBalance.solve(wb.calibration, settings.kelvin.toFloat(), settings.tint.toFloat())
                set(CaptureRequest.COLOR_CORRECTION_MODE, M.COLOR_CORRECTION_MODE_TRANSFORM_MATRIX)
                set(CaptureRequest.COLOR_CORRECTION_GAINS, RggbChannelVector(r.gains[0], r.gains[1], r.gains[1], r.gains[2]))
                // The matrix is defined for sRGB; in HLG the camera's own BT.2020 one is kept.
                val matrix = if (settings.hlg) autoTransform else ColorSpaceTransform(Array(9) { Rational(Math.round(r.transform[it] * 10000), 10000) })
                matrix?.let { set(CaptureRequest.COLOR_CORRECTION_TRANSFORM, it) }
            }
            else -> if (Build.VERSION.SDK_INT >= 36) {
                set(CaptureRequest.COLOR_CORRECTION_MODE, M.COLOR_CORRECTION_MODE_CCT)
                set(CaptureRequest.COLOR_CORRECTION_COLOR_TEMPERATURE, settings.kelvin)
                set(CaptureRequest.COLOR_CORRECTION_COLOR_TINT, settings.tint / 2) // Android uses -50..50
            }
        }
    }

    private fun CaptureRequest.Builder.focus(trigger: Int) {
        if (lens.closest <= 0f) return
        if (settings.manualFocus) {
            set(CaptureRequest.CONTROL_AF_MODE, M.CONTROL_AF_MODE_OFF)
            set(CaptureRequest.LENS_FOCUS_DISTANCE, lens.closest * (1 - settings.focus))
            return
        }
        val point = tap
        set(CaptureRequest.CONTROL_AF_MODE, if (point != null) M.CONTROL_AF_MODE_AUTO else M.CONTROL_AF_MODE_CONTINUOUS_VIDEO)
        point?.let {
            set(CaptureRequest.CONTROL_AF_REGIONS, arrayOf(it))
        }
        set(CaptureRequest.CONTROL_AF_TRIGGER, trigger)
    }

    private fun CaptureRequest.Builder.zoom() {
        if (Build.VERSION.SDK_INT >= 30) { set(CaptureRequest.CONTROL_ZOOM_RATIO, settings.zoom); return }
        val a = active ?: return
        val w = (a.width() / settings.zoom).toInt(); val h = (a.height() / settings.zoom).toInt()
        val left = (a.width() - w) / 2; val top = (a.height() - h) / 2
        set(CaptureRequest.SCALER_CROP_REGION, Rect(left, top, left + w, top + h))
    }

    private val results = object : CameraCaptureSession.CaptureCallback() {
        override fun onCaptureCompleted(s: CameraCaptureSession, request: CaptureRequest, result: TotalCaptureResult) {
            if (s !== session) return
            val now = System.nanoTime()
            frames++
            if (windowStart == 0L) windowStart = now
            if (now - windowStart >= 1_000_000_000L) { fps = frames * 1e9f / (now - windowStart); frames = 0; windowStart = now }
            if (now - lastReport < 250_000_000L) return
            lastReport = now
            if (!settings.manualWb) result.get(CaptureResult.COLOR_CORRECTION_TRANSFORM)?.let { autoTransform = it }
            val distance = result.get(CaptureResult.LENS_FOCUS_DISTANCE) ?: 0f
            onLive(Live(result.get(CaptureResult.SENSOR_SENSITIVITY) ?: 0, result.get(CaptureResult.SENSOR_EXPOSURE_TIME) ?: 0,
                if (lens.closest > 0f) (1 - distance / lens.closest).coerceIn(0f, 1f) else 1f, fps))
        }
    }

    private fun describe(error: Int) = when (error) {
        CameraDevice.StateCallback.ERROR_CAMERA_IN_USE, CameraDevice.StateCallback.ERROR_MAX_CAMERAS_IN_USE -> "A câmera está em uso por outro aplicativo"
        CameraDevice.StateCallback.ERROR_CAMERA_DISABLED -> "A câmera foi bloqueada pela administração do aparelho"
        else -> "A câmera falhou (código $error)"
    }

    companion object { private const val TAG = "Fotograma.Camera" }
}
