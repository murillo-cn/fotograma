package app.fotograma.camera

import android.content.Context
import org.json.JSONObject
import kotlin.math.abs

enum class Codec(val mime: String, val wire: Int, val key: String) {
    H264("video/avc", 1, "h264"), HEVC("video/hevc", 2, "hevc")
}

/** Everything the PC or this phone can change. The JSON keys are the protocol's. */
data class Settings(
    val lens: String = "",
    val width: Int = 1920,
    val height: Int = 1080,
    val fps: Int = 30,
    val codec: Codec = Codec.HEVC,
    /** Mbps. */
    val bitrate: Int = 25,
    val hlg: Boolean = false,
    val manualExposure: Boolean = false,
    val iso: Int = 400,
    val shutterNs: Long = 1_000_000_000L / 60,
    val ev: Float = 0f,
    val manualWb: Boolean = false,
    val kelvin: Int = 5200,
    val tint: Int = 0,
    val manualFocus: Boolean = false,
    /** 0 = closest, 1 = infinity. */
    val focus: Float = 1f,
    val zoom: Float = 1f,
    val torch: Boolean = false,
    val ois: Boolean = true,
    val eis: Boolean = false,
    val aeLock: Boolean = false,
    val awbLock: Boolean = false,
    val afLock: Boolean = false,
) {
    /** True when the change needs a new camera session or encoder. */
    fun needsRestart(o: Settings) = lens != o.lens || width != o.width || height != o.height || fps != o.fps ||
        codec != o.codec || hlg != o.hlg || eis != o.eis

    fun toJson(): JSONObject = JSONObject()
        .put("lens", lens).put("width", width).put("height", height).put("fps", fps)
        .put("codec", codec.key).put("bitrate", bitrate).put("profile", if (hlg) "hlg" else "sdr")
        .put("ae", if (manualExposure) "manual" else "auto").put("iso", iso).put("shutterNs", shutterNs).put("ev", ev.toDouble())
        .put("wb", if (manualWb) "manual" else "auto").put("kelvin", kelvin).put("tint", tint)
        .put("af", if (manualFocus) "manual" else "continuous").put("focus", focus.toDouble()).put("zoom", zoom.toDouble())
        .put("torch", torch).put("ois", ois).put("eis", eis)
        .put("aeLock", aeLock).put("awbLock", awbLock).put("afLock", afLock)

    /** Applies a partial update; unknown or malformed keys are ignored. */
    fun merge(j: JSONObject): Settings {
        val profile = j.optString("profile")
        val h = if (profile.isEmpty()) hlg else profile == "hlg"
        return copy(
            lens = j.optString("lens", lens), width = j.optInt("width", width), height = j.optInt("height", height), fps = j.optInt("fps", fps),
            codec = Codec.entries.firstOrNull { it.key == j.optString("codec") } ?: codec,
            bitrate = j.optInt("bitrate", bitrate).coerceIn(2, 150), hlg = h,
            manualExposure = if (j.has("ae")) j.optString("ae") == "manual" else manualExposure,
            iso = j.optInt("iso", iso), shutterNs = j.optLong("shutterNs", shutterNs), ev = j.optDouble("ev", ev.toDouble()).toFloat(),
            manualWb = if (j.has("wb")) j.optString("wb") == "manual" else manualWb,
            kelvin = j.optInt("kelvin", kelvin), tint = j.optInt("tint", tint).coerceIn(-100, 100),
            manualFocus = if (j.has("af")) j.optString("af") == "manual" else manualFocus,
            focus = j.optDouble("focus", focus.toDouble()).toFloat().coerceIn(0f, 1f), zoom = j.optDouble("zoom", zoom.toDouble()).toFloat(),
            torch = j.optBoolean("torch", torch), ois = j.optBoolean("ois", ois), eis = j.optBoolean("eis", eis),
            aeLock = j.optBoolean("aeLock", aeLock), awbLock = j.optBoolean("awbLock", awbLock), afLock = j.optBoolean("afLock", afLock),
        )
    }

    /** Clamps every value into what the chosen lens really supports. */
    fun sanitized(lenses: List<Lens>): Settings {
        val l = lenses.firstOrNull { it.key == lens } ?: lenses.first()
        val m = l.modes.minBy { abs(it.width - width) * 10_000L + abs(it.height - height) * 100L + abs(it.fps - fps) }
        val ten = hlg && l.hlg(m)
        return copy(
            lens = l.key, width = m.width, height = m.height, fps = m.fps, hlg = ten, codec = if (ten) Codec.HEVC else codec,
            manualExposure = manualExposure && l.iso != null && l.shutterNs != null && !m.highSpeed,
            iso = l.iso?.let { iso.coerceIn(it.lower, it.upper) } ?: iso,
            shutterNs = l.shutterNs?.let { shutterNs.coerceIn(it.lower, minOf(it.upper, 1_000_000_000L / m.fps)) } ?: shutterNs,
            ev = ev.coerceIn(l.ev.lower * l.evStep, l.ev.upper * l.evStep),
            manualWb = manualWb && l.kelvin != null, kelvin = l.kelvin?.let { kelvin.coerceIn(it.lower, it.upper) } ?: kelvin,
            manualFocus = manualFocus && l.closest > 0f, zoom = zoom.coerceIn(l.zoom.lower, l.zoom.upper),
            torch = torch && l.torch, ois = ois && l.ois, eis = eis && l.eis && !m.highSpeed,
        )
    }

    companion object {
        private const val PREFS = "camera"
        fun load(context: Context): Settings = runCatching {
            Settings().merge(JSONObject(context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("settings", null)!!))
        }.getOrDefault(Settings())
        fun save(context: Context, settings: Settings) =
            context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString("settings", settings.toJson().toString()).apply()
    }
}
