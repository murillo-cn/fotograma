package app.fotograma.stream

import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaCodecInfo.CodecProfileLevel
import android.media.MediaCodecList
import android.media.MediaFormat
import android.os.Bundle
import android.os.Handler
import android.os.SystemClock
import android.util.Log
import android.view.Surface
import app.fotograma.camera.Codec

/** One encoded access unit, Annex-B. */
class EncodedFrame(val data: ByteArray, val ptsUs: Long, val key: Boolean)

/**
 * Hardware H.264 / HEVC encoder fed directly by the camera through an input
 * surface, so frames never touch the CPU on the phone.
 *
 * [captureFps] may be higher than [fps] (high-speed sessions run at 120); the
 * encoder then drops frames evenly to [fps] itself.
 */
class VideoEncoder(
    val codec: Codec,
    val width: Int,
    val height: Int,
    val fps: Int,
    captureFps: Int,
    hlg: Boolean,
    bitrate: Int,
    handler: Handler,
    private val onConfig: (ByteArray) -> Unit,
    private val onFrame: (EncodedFrame) -> Unit,
    private val onError: (String) -> Unit,
) {
    private val encoder: MediaCodec
    val inputSurface: Surface
    val name: String
    @Volatile private var released = false

    init {
        val info = pick(codec.mime, width, height)
        name = info.name
        encoder = MediaCodec.createByCodecName(info.name)
        val caps = info.getCapabilitiesForType(codec.mime)
        val format = MediaFormat.createVideoFormat(codec.mime, width, height).apply {
            setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface)
            setInteger(MediaFormat.KEY_BIT_RATE, bitrate)
            setInteger(MediaFormat.KEY_FRAME_RATE, fps)
            setInteger(MediaFormat.KEY_OPERATING_RATE, captureFps)
            setInteger(MediaFormat.KEY_PRIORITY, 0)
            setFloat(MediaFormat.KEY_I_FRAME_INTERVAL, 1f)
            // KEY_PREPEND_HEADER_TO_SYNC_FRAMES is left out: codecs without it refuse to start, and the PC adds the headers itself.
            setInteger(MediaFormat.KEY_MAX_B_FRAMES, 0)
            setInteger(MediaFormat.KEY_LATENCY, 1)
            if (captureFps > fps) setFloat(MediaFormat.KEY_MAX_FPS_TO_ENCODER, fps.toFloat())
            val modes = caps.encoderCapabilities
            val mode = if (modes?.isBitrateModeSupported(MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_CBR) == true)
                MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_CBR else MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_VBR
            setInteger(MediaFormat.KEY_BITRATE_MODE, mode)
            setInteger(MediaFormat.KEY_COLOR_STANDARD, if (hlg) MediaFormat.COLOR_STANDARD_BT2020 else MediaFormat.COLOR_STANDARD_BT709)
            setInteger(MediaFormat.KEY_COLOR_TRANSFER, if (hlg) MediaFormat.COLOR_TRANSFER_HLG else MediaFormat.COLOR_TRANSFER_SDR_VIDEO)
            setInteger(MediaFormat.KEY_COLOR_RANGE, MediaFormat.COLOR_RANGE_LIMITED)
            val profile = when {
                hlg -> CodecProfileLevel.HEVCProfileMain10
                codec == Codec.H264 -> CodecProfileLevel.AVCProfileHigh
                else -> CodecProfileLevel.HEVCProfileMain
            }
            if (caps.profileLevels.any { it.profile == profile }) setInteger(MediaFormat.KEY_PROFILE, profile)
        }
        encoder.setCallback(object : MediaCodec.Callback() {
            override fun onInputBufferAvailable(codec: MediaCodec, index: Int) = Unit
            override fun onOutputBufferAvailable(codec: MediaCodec, index: Int, info: MediaCodec.BufferInfo) {
                if (released) return
                try {
                    val buffer = codec.getOutputBuffer(index)
                    if (buffer != null && info.size > 0) {
                        buffer.position(info.offset).limit(info.offset + info.size)
                        val bytes = ByteArray(info.size).also { buffer.get(it) }
                        if (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) onConfig(bytes)
                        else onFrame(EncodedFrame(bytes, toClock(info.presentationTimeUs), info.flags and MediaCodec.BUFFER_FLAG_KEY_FRAME != 0))
                    }
                    codec.releaseOutputBuffer(index, false)
                } catch (e: IllegalStateException) {
                    if (!released) onError("Encoder: ${e.message}")
                }
            }
            override fun onError(codec: MediaCodec, e: MediaCodec.CodecException) {
                if (!released) onError("Encoder error: ${e.diagnosticInfo}")
            }
            override fun onOutputFormatChanged(codec: MediaCodec, format: MediaFormat) {
                Log.i(TAG, "Output format: $format")
            }
        }, handler)
        encoder.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        inputSurface = encoder.createInputSurface()
        encoder.start()
        Log.i(TAG, "Started $name ${width}x$height@$fps (capture $captureFps) ${bitrate / 1000} kbps")
    }

    fun requestKeyFrame() {
        if (released) return
        runCatching { encoder.setParameters(Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0) }) }
    }

    fun setBitrate(bitrate: Int) {
        if (released) return
        runCatching { encoder.setParameters(Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_VIDEO_BITRATE, bitrate) }) }
    }

    fun release() {
        if (released) return
        released = true
        runCatching { encoder.stop() }
        runCatching { encoder.release() }
        inputSurface.release()
    }

    companion object {
        /** Cameras stamp frames with either of Android's two clocks; the protocol uses System.nanoTime. */
        fun toClock(ptsUs: Long, monoUs: Long = System.nanoTime() / 1000, bootUs: Long = SystemClock.elapsedRealtimeNanos() / 1000): Long = when {
            kotlin.math.abs(monoUs - ptsUs) < 2_000_000 -> ptsUs
            kotlin.math.abs(bootUs - ptsUs) < 2_000_000 -> ptsUs - (bootUs - monoUs)
            else -> monoUs
        }

        /** Hardware HEVC Main10, needed to carry a real 10-bit signal. */
        fun supportsMain10(width: Int, height: Int) = runCatching {
            pick(Codec.HEVC.mime, width, height).let { i -> i.isHardwareAccelerated && i.getCapabilitiesForType(Codec.HEVC.mime).profileLevels.any { it.profile == CodecProfileLevel.HEVCProfileMain10 } }
        }.getOrDefault(false)

        private const val TAG = "Fotograma.Encoder"

        /** Prefers a hardware encoder that accepts the size. */
        fun pick(mime: String, width: Int, height: Int): MediaCodecInfo {
            val candidates = MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.filter { info ->
                info.isEncoder && mime in info.supportedTypes.map { it.lowercase() } &&
                    runCatching { info.getCapabilitiesForType(mime).videoCapabilities?.isSizeSupported(width, height) == true }.getOrDefault(false)
            }
            return candidates.firstOrNull { it.isHardwareAccelerated && !it.isSoftwareOnly }
                ?: candidates.firstOrNull() ?: error("No $mime encoder for ${width}x$height")
        }

        /** Without a hardware encoder, H.264 up to 720p still runs on the CPU. */
        fun supports(codec: Codec, width: Int, height: Int) = runCatching {
            pick(codec.mime, width, height).isHardwareAccelerated || codec == Codec.H264 && width * height <= 1280 * 720
        }.getOrDefault(false)
    }
}
