package app.fotograma.camera

import android.content.Context
import android.hardware.camera2.CameraCharacteristics as C
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata as M
import android.hardware.camera2.params.ColorSpaceTransform
import android.hardware.camera2.params.DynamicRangeProfiles
import android.media.MediaCodec
import android.os.Build
import android.util.Range
import app.fotograma.stream.VideoEncoder
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.abs
import kotlin.math.hypot

data class VideoMode(val width: Int, val height: Int, val fps: Int, val highSpeed: Boolean)

/** How this phone can be told a white balance in Kelvin. */
sealed class Wb {
    /** Android 16 cameras take Kelvin and tint directly. */
    data object Native : Wb()
    /** Older ones take sensor gains, computed from the factory calibration. */
    class Calibrated(val calibration: SensorCalibration) : Wb()
    data object None : Wb()
}

class Lens(
    val id: String,
    /** Set when the lens is only reachable through the logical camera [id]. */
    val physicalId: String?,
    val front: Boolean,
    val label: String,
    /** Focal length for a 35 mm frame, to compare lenses. */
    val equivalent: Float,
    val sensorOrientation: Int,
    val iso: Range<Int>?,
    val shutterNs: Range<Long>?,
    val ev: Range<Int>,
    val evStep: Float,
    /** Closest focus in dioptres; 0 = fixed focus. */
    val closest: Float,
    val tapFocus: Boolean,
    val wb: Wb,
    val kelvin: Range<Int>?,
    val ois: Boolean,
    val eis: Boolean,
    val torch: Boolean,
    val zoom: Range<Float>,
    private val tenBit: Boolean,
    val modes: List<VideoMode>,
) {
    val key get() = if (physicalId == null) id else "$id/$physicalId"

    /** Real 10-bit HLG: the camera pipeline and the HEVC Main10 encoder must both offer it. */
    fun hlg(m: VideoMode) = tenBit && !m.highSpeed && VideoEncoder.supportsMain10(m.width, m.height)

    fun with(label: String = this.label, modes: List<VideoMode> = this.modes) = Lens(id, physicalId, front, label, equivalent, sensorOrientation,
        iso, shutterNs, ev, evStep, closest, tapFocus, wb, kelvin, ois, eis, torch, zoom, tenBit, modes)

    fun sizes() = JSONArray(modes.groupBy { it.width to it.height }.map { (s, list) ->
        JSONObject().put("w", s.first).put("h", s.second).put("fps", JSONArray(list.map { it.fps }.sorted()))
    })

    /** What the PC may offer for this lens; anything missing goes to [unavailable] with the reason. */
    fun caps(): JSONObject = JSONObject().apply {
        iso?.let { put("iso", JSONArray().put(it.lower).put(it.upper)) }
        shutterNs?.let { put("shutterNs", JSONArray().put(it.lower).put(it.upper)) }
        if (ev.upper > ev.lower) put("ev", JSONArray().put((ev.lower * evStep).toDouble()).put((ev.upper * evStep).toDouble()).put(evStep.toDouble()))
        kelvin?.let { put("kelvin", JSONArray().put(it.lower).put(it.upper)) }
        put("tint", wb != Wb.None).put("focus", closest > 0f).put("torch", torch).put("ois", ois).put("eis", eis)
        if (zoom.upper > zoom.lower) put("zoom", JSONArray().put(zoom.lower.toDouble()).put(zoom.upper.toDouble()))
        put("hlg", modes.any(::hlg)).put("log", false).put("locks", true)
    }

    fun unavailable(): JSONObject = JSONObject().apply {
        val sensor = "Esta lente não libera controle manual do sensor para aplicativos."
        if (iso == null) put("iso", sensor)
        if (shutterNs == null) put("shutterNs", sensor)
        if (ev.upper <= ev.lower) put("ev", "Esta lente não oferece compensação de exposição.")
        if (wb == Wb.None) "O fabricante não publica a calibração de cor desta lente, necessária para Kelvin e tint.".let { put("kelvin", it); put("tint", it) }
        if (closest <= 0f) put("focus", "Esta lente tem foco fixo.")
        if (!torch) put("torch", "Esta lente não tem lanterna.")
        if (!ois) put("ois", "Esta lente não tem estabilização óptica controlável.")
        if (!eis) put("eis", "Esta lente não oferece estabilização digital.")
        if (!modes.any(::hlg)) put("hlg", if (Build.VERSION.SDK_INT < 33) "HDR de 10 bits exige Android 13 ou mais novo." else "Esta lente não entrega vídeo de 10 bits a aplicativos.")
        put("log", "O Android não oferece captura Log a aplicativos de terceiros neste aparelho.")
    }
}

object Catalog {
    fun load(context: Context): List<Lens> {
        val manager = context.getSystemService(CameraManager::class.java)
        val open = manager.cameraIdList.mapNotNull { id -> runCatching { id to manager.getCameraCharacteristics(id) }.getOrNull() }
        val listed = open.map { it.first }.toSet()
        val found = mutableListOf<Lens>()
        for ((id, c) in open) {
            describe(id, null, c, c)?.let { found += it }
            // Lenses hidden behind a logical camera (most phones since Android 9).
            for (p in c.physicalCameraIds - listed) {
                runCatching { describe(id, p, c, manager.getCameraCharacteristics(p)) }.getOrNull()?.let { found += it }
            }
        }
        // A logical camera shows the same picture as its main lens: keep one entry per field of view.
        val distinct = mutableListOf<Lens>()
        for (l in found) if (distinct.none { it.front == l.front && abs(it.equivalent / l.equivalent - 1) < 0.08f }) distinct += l
        val main = distinct.firstOrNull { !it.front }
        return distinct.sortedWith(compareBy({ it.front }, { it != main }, { it.equivalent })).let { list ->
            list.mapIndexed { i, l ->
                val number = list.take(i).count { it.front } + 1
                l.with(label = if (l.front) (if (number > 1) "Frontal $number" else "Frontal")
                    else String.format(java.util.Locale.ROOT, "%.1fx", l.equivalent / (main?.equivalent ?: l.equivalent)).replace(".0x", "x").replace('.', ','))
            }
        }
    }

    /** [c] is the camera that is opened, [p] the lens itself (the same unless it is a hidden one). */
    private fun describe(id: String, physical: String?, c: C, p: C): Lens? {
        val facing = p.get(C.LENS_FACING) ?: return null
        val caps = p.get(C.REQUEST_AVAILABLE_CAPABILITIES) ?: return null
        if (facing == C.LENS_FACING_EXTERNAL || M.REQUEST_AVAILABLE_CAPABILITIES_BACKWARD_COMPATIBLE !in caps) return null
        val map = p.get(C.SCALER_STREAM_CONFIGURATION_MAP) ?: return null
        val focal = p.get(C.LENS_INFO_AVAILABLE_FOCAL_LENGTHS)?.firstOrNull() ?: return null
        val size = p.get(C.SENSOR_INFO_PHYSICAL_SIZE) ?: return null

        val ranges = c.get(C.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES) ?: emptyArray()
        val fixed = ranges.filter { it.lower == it.upper }.map { it.upper }.toSet().ifEmpty { setOf(30) }
        val modes = mutableListOf<VideoMode>()
        for (s in map.getOutputSizes(MediaCodec::class.java).orEmpty().distinct()) {
            val ratio = s.width.toFloat() / s.height
            val known = abs(ratio - 16 / 9f) < 0.02f || abs(ratio - 4 / 3f) < 0.02f
            if (!known || s.height < 720 || s.width > 4096 || !VideoEncoder.supports(Codec.H264, s.width, s.height) && !VideoEncoder.supports(Codec.HEVC, s.width, s.height)) continue
            val shortest = map.getOutputMinFrameDuration(MediaCodec::class.java, s)
            val fastest = if (shortest > 0) (1_000_000_000.0 / shortest + 0.5).toInt() else 30
            for (f in listOf(24, 25, 30, 50, 60)) if (f in fixed && f <= fastest) modes += VideoMode(s.width, s.height, f, false)
        }
        // Constrained high-speed sessions run the sensor at 120 fps and the relay keeps every second
        // frame: a true 60 fps on phones whose regular sessions stop at 30.
        if (physical == null && M.REQUEST_AVAILABLE_CAPABILITIES_CONSTRAINED_HIGH_SPEED_VIDEO in caps) for (s in map.highSpeedVideoSizes) {
            if (s.height < 720 || modes.any { it.width == s.width && it.height == s.height && it.fps == 60 } || modes.none { it.width == s.width && it.height == s.height }) continue
            if (map.getHighSpeedVideoFpsRangesFor(s).any { it.lower == 120 && it.upper == 120 }) modes += VideoMode(s.width, s.height, 60, true)
        }
        if (modes.isEmpty()) return null
        modes.sortWith(compareByDescending<VideoMode> { it.width.toLong() * it.height }.thenByDescending { it.fps })

        val sensor = M.REQUEST_AVAILABLE_CAPABILITIES_MANUAL_SENSOR in caps
        val wb = whiteBalance(p, caps)
        val zoom = (if (Build.VERSION.SDK_INT >= 30) p.get(C.CONTROL_ZOOM_RATIO_RANGE) else null) ?: Range(1f, p.get(C.SCALER_AVAILABLE_MAX_DIGITAL_ZOOM) ?: 1f)
        return Lens(
            id = id, physicalId = physical, front = facing == C.LENS_FACING_FRONT, label = "",
            equivalent = focal * 43.27f / hypot(size.width, size.height), sensorOrientation = p.get(C.SENSOR_ORIENTATION) ?: 90,
            iso = p.get(C.SENSOR_INFO_SENSITIVITY_RANGE).takeIf { sensor }, shutterNs = p.get(C.SENSOR_INFO_EXPOSURE_TIME_RANGE).takeIf { sensor },
            ev = c.get(C.CONTROL_AE_COMPENSATION_RANGE) ?: Range(0, 0), evStep = c.get(C.CONTROL_AE_COMPENSATION_STEP)?.toFloat() ?: 1f,
            closest = p.get(C.LENS_INFO_MINIMUM_FOCUS_DISTANCE) ?: 0f, tapFocus = (p.get(C.CONTROL_MAX_REGIONS_AF) ?: 0) > 0,
            wb = wb.first, kelvin = wb.second,
            ois = M.LENS_OPTICAL_STABILIZATION_MODE_ON in (p.get(C.LENS_INFO_AVAILABLE_OPTICAL_STABILIZATION) ?: intArrayOf()),
            eis = M.CONTROL_VIDEO_STABILIZATION_MODE_ON in (p.get(C.CONTROL_AVAILABLE_VIDEO_STABILIZATION_MODES) ?: intArrayOf()),
            torch = c.get(C.FLASH_INFO_AVAILABLE) == true, zoom = zoom,
            tenBit = Build.VERSION.SDK_INT >= 33 && M.REQUEST_AVAILABLE_CAPABILITIES_DYNAMIC_RANGE_TEN_BIT in caps &&
                p.get(C.REQUEST_AVAILABLE_DYNAMIC_RANGE_PROFILES)?.supportedProfiles?.contains(DynamicRangeProfiles.HLG10) == true,
            modes = modes,
        )
    }

    private fun whiteBalance(c: C, caps: IntArray): Pair<Wb, Range<Int>?> {
        if (Build.VERSION.SDK_INT >= 36) {
            val range = c.get(C.COLOR_CORRECTION_COLOR_TEMPERATURE_RANGE)
            if (range != null && c.get(C.COLOR_CORRECTION_AVAILABLE_MODES)?.contains(M.COLOR_CORRECTION_MODE_CCT) == true) return Wb.Native to range
        }
        val a = c.get(C.SENSOR_COLOR_TRANSFORM1)
        if (a == null || M.REQUEST_AVAILABLE_CAPABILITIES_MANUAL_POST_PROCESSING !in caps) return Wb.None to null
        val b = c.get(C.SENSOR_COLOR_TRANSFORM2)
        fun unit(m: ColorSpaceTransform?, color: ColorSpaceTransform): FloatArray =
            if (m == null) floats(color) else WhiteBalance.mul(floats(m), floats(color)) // this very unit's deviation from the model
        val one = unit(c.get(C.SENSOR_CALIBRATION_TRANSFORM1), a)
        val t1 = WhiteBalance.illuminant(c.get(C.SENSOR_REFERENCE_ILLUMINANT1) ?: 21)
        return Wb.Calibrated(SensorCalibration(one, b?.let { unit(c.get(C.SENSOR_CALIBRATION_TRANSFORM2), it) } ?: one,
            t1, if (b == null) t1 else WhiteBalance.illuminant(c.get(C.SENSOR_REFERENCE_ILLUMINANT2)?.toInt() ?: 17))) to Range(2300, 10000)
    }

    /** getElement takes (column, row). */
    private fun floats(t: ColorSpaceTransform) = FloatArray(9) { t.getElement(it % 3, it / 3).toFloat() }
}
