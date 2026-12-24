package app.fotograma.camera

import kotlin.math.abs
import kotlin.math.hypot

/** Per-channel sensor gains and the matrix from balanced sensor RGB to linear sRGB (row major). */
class WbResult(val gains: FloatArray, val transform: FloatArray)

/** Factory calibration of one sensor: XYZ → sensor RGB measured under two illuminants (row major). */
class SensorCalibration(val color1: FloatArray, val color2: FloatArray, val kelvin1: Float, val kelvin2: Float)

/**
 * Turns Kelvin and tint into the numbers the camera's own white-balance stage
 * uses, so the correction happens on the raw signal and not on the video.
 */
object WhiteBalance {
    private val XYZ_TO_SRGB = floatArrayOf(3.2404542f, -1.5371385f, -0.4985314f, -0.9692660f, 1.8760108f, 0.0415560f, 0.0556434f, -0.2040259f, 1.0572252f)
    private val BRADFORD = floatArrayOf(0.8951f, 0.2664f, -0.1614f, -0.7502f, 1.7135f, 0.0367f, 0.0389f, -0.0685f, 1.0296f)
    private val D65 = floatArrayOf(0.95047f, 1f, 1.08883f)

    /** EXIF LightSource codes, as in CameraCharacteristics.SENSOR_REFERENCE_ILLUMINANT1. */
    fun illuminant(code: Int): Float = when (code) {
        2, 14 -> 4230f; 3, 17 -> 2856f; 10 -> 6500f; 11 -> 7500f; 12 -> 6430f; 13, 23 -> 5003f; 15 -> 3450f
        18 -> 4874f; 19 -> 6774f; 21 -> 6504f; 22 -> 7504f; 24 -> 3200f; else -> 5503f
    }

    /** White point (XYZ, Y = 1). [tint] -100..100: positive makes the picture more magenta. */
    fun whitePoint(kelvin: Float, tint: Float): FloatArray {
        val (u0, v0) = planckUv(kelvin)
        // Perpendicular to the Planckian locus in CIE 1960 uv; 100 is 0.02 Duv.
        val (u1, v1) = planckUv(kelvin * 1.01f)
        val du = u1 - u0; val dv = v1 - v0; val n = hypot(du, dv)
        val d = tint / 100f * 0.02f
        // Towards higher Kelvin u and v fall, so (dv, -du) points up in v: the green side.
        var pu = dv / n; var pv = -du / n
        if (pv < 0) { pu = -pu; pv = -pv }
        val u = u0 + pu * d; val v = v0 + pv * d
        val k = 2 * u - 8 * v + 4
        val x = 3 * u / k; val y = 2 * v / k
        return floatArrayOf(x / y, 1f, (1 - x - y) / y)
    }

    /** Krystek's fit of the Planckian locus, 1000 K to 15000 K, in CIE 1960 uv. */
    private fun planckUv(t: Float): Pair<Float, Float> {
        val k = t.toDouble()
        val u = (0.860117757 + 1.54118254e-4 * k + 1.28641212e-7 * k * k) / (1 + 8.42420235e-4 * k + 7.08145163e-7 * k * k)
        val v = (0.317398726 + 4.22806245e-5 * k + 4.20481691e-8 * k * k) / (1 - 2.89741816e-5 * k + 1.61456053e-7 * k * k)
        return u.toFloat() to v.toFloat()
    }

    fun solve(c: SensorCalibration, kelvin: Float, tint: Float): WbResult {
        val white = whitePoint(kelvin, tint)
        // Interpolate in 1/T between the two calibrations, as the DNG specification does.
        val t = if (abs(c.kelvin1 - c.kelvin2) < 1f) 0f
            else ((1 / kelvin - 1 / c.kelvin1) / (1 / c.kelvin2 - 1 / c.kelvin1)).coerceIn(0f, 1f)
        val m = FloatArray(9) { c.color1[it] * (1 - t) + c.color2[it] * t }
        val neutral = apply(m, white).map { it.coerceAtLeast(1e-4f) }
        // The smallest gain is 1: a lower one would turn clipped highlights pink.
        val lowest = neutral.max()
        val gains = FloatArray(3) { lowest / neutral[it] }
        val balance = floatArrayOf(neutral[0], 0f, 0f, 0f, neutral[1], 0f, 0f, 0f, neutral[2])
        val a = apply(BRADFORD, white); val b = apply(BRADFORD, D65)
        val adapt = mul(inverse(BRADFORD), mul(floatArrayOf(b[0] / a[0], 0f, 0f, 0f, b[1] / a[1], 0f, 0f, 0f, b[2] / a[2]), BRADFORD))
        val transform = mul(XYZ_TO_SRGB, mul(adapt, mul(inverse(m), balance)))
        for (r in 0..2) { // white stays exactly white
            val sum = transform[r * 3] + transform[r * 3 + 1] + transform[r * 3 + 2]
            for (i in 0..2) transform[r * 3 + i] /= sum
        }
        return WbResult(gains, transform)
    }

    fun apply(m: FloatArray, v: FloatArray) = FloatArray(3) { m[it * 3] * v[0] + m[it * 3 + 1] * v[1] + m[it * 3 + 2] * v[2] }
    fun mul(a: FloatArray, b: FloatArray) = FloatArray(9) { i -> (0..2).map { a[i / 3 * 3 + it] * b[it * 3 + i % 3] }.sum() }
    fun inverse(m: FloatArray): FloatArray {
        fun c(a: Int, b: Int, d: Int, e: Int) = m[a] * m[e] - m[b] * m[d]
        val adj = floatArrayOf(c(4, 5, 7, 8), -c(1, 2, 7, 8), c(1, 2, 4, 5), -c(3, 5, 6, 8), c(0, 2, 6, 8), -c(0, 2, 3, 5), c(3, 4, 6, 7), -c(0, 1, 6, 7), c(0, 1, 3, 4))
        val det = m[0] * adj[0] + m[1] * adj[3] + m[2] * adj[6]
        return FloatArray(9) { adj[it] / det }
    }
}
