package app.fotograma

import app.fotograma.camera.SensorCalibration
import app.fotograma.camera.WhiteBalance
import app.fotograma.stream.VideoEncoder
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class WhiteBalanceTest {
    private val xyzToSrgb = floatArrayOf(3.2404542f, -1.5371385f, -0.4985314f, -0.9692660f, 1.8760108f, 0.0415560f, 0.0556434f, -0.2040259f, 1.0572252f)
    /** A sensor whose raw colours already are linear sRGB. */
    private val ideal = SensorCalibration(xyzToSrgb, xyzToSrgb, 6504f, 6504f)

    @Test fun whitePointsMatchTheCie() {
        // Planckian 6500 K: x 0.3135, y 0.3237. Illuminant A, 2856 K: x 0.4476, y 0.4074.
        for ((k, x, y) in listOf(Triple(6500f, 0.3135f, 0.3237f), Triple(2856f, 0.4476f, 0.4074f))) {
            val w = WhiteBalance.whitePoint(k, 0f); val sum = w.sum()
            assertEquals(x, w[0] / sum, 0.001f); assertEquals(y, w[1] / sum, 0.001f)
        }
    }

    @Test fun lowKelvinRaisesBlueAndHighKelvinRaisesRed() {
        val warm = WhiteBalance.solve(ideal, 3000f, 0f).gains; val cool = WhiteBalance.solve(ideal, 9000f, 0f).gains
        assertTrue(warm[2] > 2 * warm[0]); assertTrue(cool[0] > cool[2])
        assertEquals(1f, warm.min(), 1e-4f); assertEquals(1f, cool.min(), 1e-4f)
    }

    @Test fun positiveTintIsMagenta() {
        fun green(tint: Float) = WhiteBalance.solve(ideal, 5500f, tint).gains.let { it[1] / ((it[0] + it[2]) / 2) }
        assertTrue(green(50f) < green(0f)); assertTrue(green(-50f) > green(0f))
    }

    /** A grey card under the chosen light must come out neutral, whatever the sensor's native colours. */
    @Test fun greyStaysGreyThroughTheWholeCorrection() {
        val sensor = SensorCalibration(
            floatArrayOf(0.8f, -0.2f, -0.05f, -0.4f, 1.2f, 0.2f, -0.05f, 0.2f, 0.6f),
            floatArrayOf(1.0f, -0.4f, 0.05f, -0.35f, 1.15f, 0.25f, -0.02f, 0.15f, 0.7f), 2856f, 6504f)
        for (k in listOf(2856f, 6504f)) {
            val m = if (k < 5000) sensor.color1 else sensor.color2
            val raw = WhiteBalance.apply(m, WhiteBalance.whitePoint(k, 20f))
            val r = WhiteBalance.solve(sensor, k, 20f)
            val out = WhiteBalance.apply(r.transform, FloatArray(3) { raw[it] * r.gains[it] })
            assertEquals(out[1], out[0], out[1] * 0.002f); assertEquals(out[1], out[2], out[1] * 0.002f)
        }
    }

    @Test fun inverseIsExact() {
        assertArrayEquals(floatArrayOf(1f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 1f), WhiteBalance.mul(WhiteBalance.inverse(xyzToSrgb), xyzToSrgb), 1e-4f)
    }

    @Test fun bothCameraClocksEndInTheSameOne() {
        val mono = 50_000_000L; val boot = 900_000_000L // the phone slept for 850 s
        assertEquals(mono - 20_000, VideoEncoder.toClock(mono - 20_000, mono, boot))
        assertEquals(mono - 20_000, VideoEncoder.toClock(boot - 20_000, mono, boot))
        assertEquals(mono, VideoEncoder.toClock(5, mono, boot))
    }
}
