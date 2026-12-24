package app.fotograma

import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.Uri
import android.os.BatteryManager
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.PowerManager
import android.util.Log
import android.view.OrientationEventListener
import android.view.Surface
import app.fotograma.camera.CameraEngine
import app.fotograma.camera.Catalog
import app.fotograma.camera.Codec
import app.fotograma.camera.Lens
import app.fotograma.camera.Live
import app.fotograma.camera.Settings
import app.fotograma.camera.VideoMode
import app.fotograma.net.PairRequest
import app.fotograma.net.Protocol
import app.fotograma.net.StreamServer
import app.fotograma.stream.GlRelay
import app.fotograma.stream.Orientation
import app.fotograma.stream.VideoEncoder
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread

enum class Phase { STOPPED, STARTING, WAITING, STREAMING, ERROR }

/** The PC to dial, from its QR code. */
data class PcLink(val host: String, val port: Int, val fingerprint: String?, val token: String?) {
    fun save() = JSONObject().put("h", host).put("p", port).put("fp", fingerprint).toString()

    companion object {
        /** `fotograma://pair?h=192.168.0.10&p=47802&fp=…&t=…` */
        fun parse(text: String): PcLink? = runCatching {
            val u = Uri.parse(text)
            if (u.scheme != "fotograma" || u.host != "pair") return null
            val fp = u.getQueryParameter("fp")!!.lowercase()
            require(fp.length == 64 && fp.all { it in "0123456789abcdef" })
            PcLink(u.getQueryParameter("h")!!, u.getQueryParameter("p")!!.toInt(), fp, u.getQueryParameter("t"))
        }.getOrNull()

        fun load(text: String?): PcLink? = runCatching {
            JSONObject(text!!).let { PcLink(it.getString("h"), it.getInt("p"), it.optString("fp").ifEmpty { null }, null) }
        }.getOrNull()
    }
}

data class UiState(
    val phase: Phase = Phase.STOPPED,
    val error: String? = null,
    val lenses: List<Lens> = emptyList(),
    val settings: Settings = Settings(),
    val live: Live = Live(),
    val pc: String? = null,
    val address: String? = null,
    val sentFps: Float = 0f,
    val mbps: Float = 0f,
    val dropped: Long = 0,
    val pairing: PairRequest? = null,
    val scanning: Boolean = false,
    val link: PcLink? = null,
    /** A link opened from outside the app, waiting for the user's yes. */
    val offered: PcLink? = null,
    val dialError: String? = null,
    /** PowerManager.THERMAL_STATUS_*. */
    val thermal: Int = 0,
    /** The app lowered the quality by itself to cool the phone down. */
    val throttled: Boolean = false,
)

/**
 * Owns the pipeline camera → hardware encoder → network while [StreamService]
 * runs. The screen only observes [state].
 */
object Streamer {
    private const val TAG = "Fotograma.Streamer"
    private const val PREFS = "connection"
    private const val HIGH_SPEED_GRACE_MS = 4000L

    private val _state = MutableStateFlow(UiState())
    val state: StateFlow<UiState> = _state

    private var worker: HandlerThread? = null
    @Volatile private var handler: Handler? = null
    private var appContext: Context? = null
    private var engine: CameraEngine? = null
    private var encoder: VideoEncoder? = null
    private var relay: GlRelay? = null
    @Volatile private var server: StreamServer? = null
    private var orientation: OrientationEventListener? = null
    private var thermalListener: PowerManager.OnThermalStatusChangedListener? = null
    private var preview: Surface? = null
    private var previewSize = 0 to 0

    @Volatile private var deviceDegrees = 0
    @Volatile private var rotation = 0
    /** Rotation measured from the camera's own preview transform, or -1. */
    @Volatile private var baseRotation = -1

    private var recoveries = 0
    private var pipeline = 0
    /** Mbps in use; below the chosen value while the network cannot carry it. */
    private var bitrate = 0f
    private var congestedAt = 0L
    private var lastFrames = 0L
    private var lastBytes = 0L
    private var lastTick = 0L

    fun start(context: Context) {
        if (worker != null) return
        val ctx = context.applicationContext
        appContext = ctx
        val t = HandlerThread("fotograma-camera").apply { start() }
        worker = t
        val h = Handler(t.looper)
        handler = h
        val prefs = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        _state.update { it.copy(phase = Phase.STARTING, error = null, address = localIpv4(), link = it.link ?: PcLink.load(prefs.getString("pc", null))) }
        h.post {
            try {
                val lenses = usable(ctx, Catalog.load(ctx))
                check(lenses.isNotEmpty()) { "Nenhuma câmera utilizável neste aparelho" }
                _state.update { it.copy(lenses = lenses, settings = Settings.load(ctx).sanitized(lenses)) }
                val s = StreamServer(
                    context = ctx,
                    hello = ::hello,
                    onPairRequest = { r -> _state.update { it.copy(pairing = r) } },
                    onControl = ::control,
                    onClient = { pc -> _state.update { it.copy(pc = pc, dialError = null, phase = phaseFor(it.phase, pc)) } },
                    requestKeyFrame = { encoder?.requestKeyFrame() },
                    onCongested = { handler?.post(::slowDown) },
                )
                s.start()
                server = s
                dialLoop(s)
                engine = CameraEngine(ctx, h, { live -> _state.update { it.copy(live = live) } }, ::cameraFailed)
                watchOrientation(ctx)
                watchThermal(ctx)
                _state.update { it.copy(phase = phaseFor(Phase.WAITING, it.pc)) }
                openPipeline()
                h.postDelayed(::tick, 1000)
            } catch (e: Exception) {
                Log.e(TAG, "Start failed", e)
                fail(if (e is java.net.BindException) "A porta ${Protocol.PORT} está em uso por outro aplicativo" else e.message ?: e.toString())
            }
        }
    }

    fun stop() {
        val h = handler ?: return
        handler = null
        val done = CountDownLatch(1)
        h.post {
            orientation?.disable(); orientation = null
            thermalListener?.let { appContext?.getSystemService(PowerManager::class.java)?.removeThermalStatusListener(it) }
            thermalListener = null
            engine?.close(); engine = null
            relay?.release(); relay = null
            encoder?.release(); encoder = null
            server?.stop(); server = null
            done.countDown()
        }
        done.await(2, TimeUnit.SECONDS)
        worker?.quitSafely()
        worker = null
        _state.update { UiState(lenses = it.lenses, settings = it.settings, link = it.link, offered = it.offered) }
    }

    /** Uses a PC's QR code: dials it now and again whenever the connection is lost. */
    fun connect(context: Context, link: PcLink) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString("pc", link.save()).apply()
        _state.update { it.copy(link = link, scanning = false, dialError = null) }
        server?.dropClient()
    }

    /**
     * A link can also come from a web page or a message, so unlike a code read
     * by this app's own scanner it needs a confirmation before video goes anywhere.
     */
    fun offer(link: PcLink) = _state.update { it.copy(offered = link) }

    fun answer(context: Context, yes: Boolean) {
        val link = _state.value.offered ?: return
        _state.update { it.copy(offered = null) }
        if (yes) connect(context, link)
    }

    /** Stops dialling; the PC can still find this phone on the same network. */
    fun forgetPc(context: Context) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().remove("pc").apply()
        _state.update { it.copy(link = null, dialError = null) }
    }

    /** Looks for the QR code in the running camera, so no second camera session is needed. */
    fun scan(context: Context, on: Boolean) {
        val ctx = context.applicationContext
        val h = handler ?: return
        h.post {
            _state.update { it.copy(scanning = on) }
            val s = _state.value
            val back = s.lenses.firstOrNull { !it.front }
            // The code is read by a back camera in SDR, where frames pass through the GPU relay.
            if (on && (s.settings.hlg || s.lenses.firstOrNull { it.key == s.settings.lens }?.front == true) && back != null) {
                apply { it.copy(hlg = false, lens = back.key) }
            }
            attachScanner(ctx)
        }
    }

    private fun attachScanner(ctx: Context) {
        val r = relay ?: return
        if (!_state.value.scanning) { r.onScan = null; return }
        val busy = AtomicBoolean(false)
        val hints = mapOf(DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE), DecodeHintType.TRY_HARDER to true)
        r.onScan = { grey ->
            if (busy.compareAndSet(false, true)) thread(name = "fotograma-qr", isDaemon = true) {
                val source = PlanarYUVLuminanceSource(grey, GlRelay.SCAN_W, GlRelay.SCAN_H, 0, 0, GlRelay.SCAN_W, GlRelay.SCAN_H, false)
                runCatching { QRCodeReader().decode(BinaryBitmap(HybridBinarizer(source)), hints).text }.getOrNull()
                    ?.let(PcLink::parse)?.let { link ->
                        r.onScan = null
                        connect(ctx, link)
                    }
                busy.set(false)
            }
        }
    }

    private fun dialLoop(s: StreamServer) = thread(name = "fotograma-dial", isDaemon = true) {
        while (server === s) {
            val link = _state.value.link
            if (link != null && !s.connected) {
                val error = s.dial(link.host, link.port, link.fingerprint)
                _state.update { if (it.link == link) it.copy(dialError = error) else it }
            }
            Thread.sleep(2000)
        }
    }

    private fun control(j: JSONObject) {
        j.optJSONObject("focusPoint")?.let { p ->
            handler?.post { engine?.focusAt(p.optDouble("x", 0.5).toFloat(), p.optDouble("y", 0.5).toFloat()) }
        }
        if (j.optBoolean("keyframe")) encoder?.requestKeyFrame()
        val set = j.optJSONObject("set") ?: return
        if (set.optString("af") == "continuous") handler?.post { engine?.continuousFocus() }
        val live = _state.value.live
        apply { now ->
            val next = now.merge(set)
            // Going manual starts from what the automatic mode was doing, without a jump.
            next.copy(
                iso = if (next.manualExposure && !now.manualExposure && !set.has("iso") && live.iso > 0) live.iso else next.iso,
                shutterNs = if (next.manualExposure && !now.manualExposure && !set.has("shutterNs") && live.shutterNs > 0) live.shutterNs else next.shutterNs,
                focus = if (next.manualFocus && !now.manualFocus && !set.has("focus")) live.focus else next.focus,
            )
        }
    }

    /** Changes settings, from the PC or this screen. */
    fun apply(change: (Settings) -> Settings) {
        handler?.post {
            val now = _state.value.settings
            val next = change(now).sanitized(_state.value.lenses)
                // Many cameras ignore compensation while exposure is locked.
                .let { if (it.ev != now.ev && it.aeLock && now.aeLock) it.copy(aeLock = false) else it }
            if (next == now) { server?.sendState(stateJson()); return@post }
            _state.update { it.copy(settings = next, throttled = it.throttled && !next.needsRestart(now)) }
            appContext?.let { Settings.save(it, next) }
            if (next.needsRestart(now)) openPipeline() else engine?.update(next)
            if (next.bitrate != now.bitrate) setBitrate(next.bitrate.toFloat())
            // Each lens has its own capabilities.
            server?.sendState(if (next.lens != now.lens) hello() else stateJson())
        }
    }

    /** Called with the preview surface; returns only when a dying one is no longer in use. */
    fun setPreview(surface: Surface?, width: Int = 0, height: Int = 0) {
        preview = surface
        previewSize = width to height
        runCatching { relay?.setPreview(surface, width, height) }
    }

    private fun openPipeline() {
        val h = handler ?: return
        val st = _state.value
        val s = st.settings
        val lens = st.lenses.first { it.key == s.lens }
        val mode = lens.modes.first { it.width == s.width && it.height == s.height && it.fps == s.fps }
        _state.update { it.copy(live = Live(), error = null, phase = phaseFor(Phase.WAITING, it.pc)) }
        engine?.close()
        relay?.release(); relay = null
        encoder?.release(); encoder = null
        baseRotation = -1
        val id = ++pipeline
        try {
            val codec = if (VideoEncoder.supports(s.codec, mode.width, mode.height)) s.codec else Codec.entries.first { it != s.codec }
            if (codec != s.codec) _state.update { it.copy(settings = it.settings.copy(codec = codec)) }
            if (bitrate <= 0f || bitrate > s.bitrate) bitrate = s.bitrate.toFloat()
            val config = { csd: ByteArray -> server?.setConfig(Protocol.config(codec.wire, mode.width, mode.height, mode.fps, s.hlg, csd)) }
            val enc = VideoEncoder(codec, mode.width, mode.height, mode.fps, mode.fps, s.hlg, (bitrate * 1_000_000).toInt(), h,
                onConfig = { config(it) }, onFrame = { f -> server?.submit(f, rotation) }, onError = ::cameraFailed)
            encoder = enc
            // Some encoders never emit a separate codec-config buffer; announce the stream now.
            config(ByteArray(0))
            val target = if (s.hlg) enc.inputSurface // 10 bits go straight to the encoder: the 8-bit GPU relay would throw them away
            else GlRelay(mode.width, mode.height, mode.fps) { base -> handler?.post { baseRotation = base; updateRotation() } }.let { r ->
                relay = r
                r.setEncoder(enc.inputSurface)
                preview?.let { r.setPreview(it, previewSize.first, previewSize.second) }
                appContext?.let(::attachScanner)
                r.cameraSurface
            }
            updateRotation()
            engine?.open(lens, mode, s, target)
            Log.i(TAG, "Pipeline ${mode.width}x${mode.height}@${mode.fps} ${codec.key} hlg=${s.hlg} on ${lens.key}")
            if (mode.highSpeed) h.postDelayed({ if (id == pipeline) checkHighSpeed(lens, mode) }, HIGH_SPEED_GRACE_MS)
        } catch (e: Exception) {
            Log.e(TAG, "Pipeline failed", e)
            cameraFailed("Não foi possível iniciar ${mode.width}×${mode.height} a ${mode.fps} fps: ${e.message}")
        }
    }

    private fun tick() {
        val h = handler ?: return
        val s = server ?: return
        val now = System.nanoTime()
        val frames = s.sentFrames.get(); val bytes = s.sentBytes.get()
        if (lastTick != 0L) {
            val dt = (now - lastTick) / 1e9f
            _state.update { it.copy(sentFps = (frames - lastFrames) / dt, mbps = (bytes - lastBytes) * 8 / 1e6f / dt, dropped = s.droppedFrames.get(), address = localIpv4()) }
        }
        lastFrames = frames; lastBytes = bytes; lastTick = now
        if (_state.value.live.fps > 0) recoveries = 0
        val chosen = _state.value.settings.bitrate.toFloat()
        if (bitrate < chosen && now - congestedAt > 5_000_000_000L) setBitrate(minOf(chosen, bitrate * 1.1f))
        s.sendState(stateJson())
        h.postDelayed(::tick, 1000)
    }

    /** The network could not keep up: less detail beats a frozen picture. [tick] raises it again. */
    private fun slowDown() {
        congestedAt = System.nanoTime()
        setBitrate(maxOf(3f, bitrate * 0.7f))
    }

    private fun setBitrate(mbps: Float) {
        bitrate = mbps
        encoder?.setBitrate((mbps * 1_000_000).toInt())
    }

    /**
     * Some cameras list a high-speed mode and never deliver a frame from it.
     * Such a lens loses those modes for good and the stream falls back to 30 fps.
     */
    private fun checkHighSpeed(lens: Lens, mode: VideoMode) {
        val ctx = appContext ?: return
        if (_state.value.phase == Phase.ERROR || _state.value.live.fps > 0f) return
        val prefs = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        prefs.edit().putStringSet("broken", prefs.getStringSet("broken", emptySet()).orEmpty() + lens.key).apply()
        _state.update { it.copy(lenses = usable(ctx, it.lenses)) }
        apply { it.copy(fps = 30) }
        handler?.post { server?.sendState(hello()) }
    }

    private fun usable(ctx: Context, lenses: List<Lens>): List<Lens> {
        val broken = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getStringSet("broken", emptySet()).orEmpty()
        return lenses.map { l -> if (l.key in broken) l.with(modes = l.modes.filterNot { it.highSpeed }) else l }.filter { it.modes.isNotEmpty() }
    }

    private fun fail(message: String) {
        Log.e(TAG, message)
        _state.update { it.copy(phase = Phase.ERROR, error = message) }
    }

    /** The camera can be taken away at any time; reopen it after growing pauses instead of freezing. */
    private fun cameraFailed(message: String) {
        val h = handler ?: return fail(message)
        val hot = _state.value.thermal >= PowerManager.THERMAL_STATUS_SEVERE
        fail(if (hot) "Celular quente demais; a transmissão volta quando esfriar" else message)
        val id = pipeline
        // Several errors of one failure must not queue several restarts.
        h.removeCallbacksAndMessages(RETRY)
        if (hot) coolDown(reopen = false) else if (recoveries++ >= 8) return
        h.postDelayed({ if (id == pipeline && _state.value.phase == Phase.ERROR) openPipeline() }, RETRY, if (hot) 15_000L else minOf(10_000L, 2_000L * recoveries))
        server?.sendState(stateJson())
    }

    /** Steps down to 1080p30, keeping every manual control. */
    private fun coolDown(reopen: Boolean = true) {
        val s = _state.value.settings
        val lens = _state.value.lenses.firstOrNull { it.key == s.lens } ?: return
        if (s.height <= 1080 && s.fps <= 30) return
        val safe = lens.modes.firstOrNull { it.height == 1080 && it.fps == 30 } ?: lens.modes.last()
        _state.update { it.copy(settings = s.copy(width = safe.width, height = safe.height, fps = safe.fps), throttled = true) }
        if (reopen) openPipeline()
        server?.sendState(stateJson())
    }

    private fun watchThermal(ctx: Context) {
        val power = ctx.getSystemService(PowerManager::class.java) ?: return
        val l = PowerManager.OnThermalStatusChangedListener { status ->
            handler?.post {
                _state.update { it.copy(thermal = status) }
                if (status >= PowerManager.THERMAL_STATUS_SEVERE) coolDown()
            }
        }
        power.addThermalStatusListener(ctx.mainExecutor, l)
        thermalListener = l
    }

    private fun phaseFor(now: Phase, pc: String?) = when {
        now == Phase.ERROR || now == Phase.STOPPED || now == Phase.STARTING -> now
        pc != null -> Phase.STREAMING
        else -> Phase.WAITING
    }

    private fun watchOrientation(ctx: Context) {
        orientation = object : OrientationEventListener(ctx) {
            override fun onOrientationChanged(degrees: Int) {
                if (degrees == ORIENTATION_UNKNOWN) return
                val snapped = ((degrees + 45) / 90 % 4) * 90
                if (snapped != deviceDegrees) { deviceDegrees = snapped; updateRotation() }
            }
        }.also { it.enable() }
    }

    private fun updateRotation() {
        val lens = _state.value.lenses.firstOrNull { it.key == _state.value.settings.lens } ?: return
        rotation = Orientation.streamRotation(Orientation.resolveBase(baseRotation, lens.sensorOrientation, lens.front), deviceDegrees, lens.front)
    }

    private fun hello(): JSONObject {
        val st = _state.value
        val lens = st.lenses.first { it.key == st.settings.lens }
        val codecs = Codec.entries.reversed().filter { VideoEncoder.supports(it, st.settings.width, st.settings.height) }.map { it.key }
        return JSONObject()
            .put("device", "${Build.MANUFACTURER.replaceFirstChar(Char::uppercase)} ${Build.MODEL}").put("platform", "android").put("system", "Android ${Build.VERSION.RELEASE}")
            .put("address", localIpv4()?.let { "$it:${Protocol.PORT}" } ?: JSONObject.NULL)
            .put("token", st.link?.token ?: JSONObject.NULL)
            .put("lenses", JSONArray(st.lenses.map { JSONObject().put("id", it.key).put("label", it.label).put("facing", if (it.front) "front" else "back") }))
            .put("sizes", lens.sizes()).put("codecs", JSONArray(codecs)).put("caps", lens.caps()).put("unavailable", lens.unavailable())
    }

    private fun stateJson(): JSONObject {
        val st = _state.value
        val s = st.settings
        val j = s.toJson().put("dropped", st.dropped).put("cameraFps", st.live.fps.toDouble()).put("sentFps", st.sentFps.toDouble()).put("throttled", st.throttled).put("error", st.error ?: JSONObject.NULL)
        if (!s.manualExposure && st.live.iso > 0) j.put("iso", st.live.iso).put("shutterNs", st.live.shutterNs)
        if (!s.manualFocus) j.put("focus", st.live.focus.toDouble())
        val battery = appContext?.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        if (battery != null) {
            j.put("battery", battery.getIntExtra(BatteryManager.EXTRA_LEVEL, 0) * 100 / battery.getIntExtra(BatteryManager.EXTRA_SCALE, 100).coerceAtLeast(1))
            j.put("charging", battery.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) != 0)
        }
        val name = listOf("Normal", "Leve", "Moderada", "Alta", "Crítica", "Emergência", "Desligando").getOrElse(st.thermal) { "Normal" }
        val degrees = battery?.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, 0) ?: 0
        return j.put("thermal", if (degrees > 0) "$name, bateria a ${degrees / 10}°" else name)
    }

    private val RETRY = Any()
}
