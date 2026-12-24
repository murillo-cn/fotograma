package app.fotograma

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.fotograma.ui.Screen

class MainActivity : ComponentActivity() {
    private var dimmed by mutableStateOf(false)
    private var denied by mutableStateOf(false)

    private val permissions = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { granted ->
        denied = granted[Manifest.permission.CAMERA] == false
        if (!denied) StreamService.start(this)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        setContent {
            val state by Streamer.state.collectAsStateWithLifecycle()
            Screen(state, denied, dimmed, ::dim,
                onPower = { if (state.phase == Phase.STOPPED) goLive() else StreamService.stop(this) },
                onScan = { Streamer.scan(this, it) }, onForget = { Streamer.forgetPc(this) }, onAnswer = { Streamer.answer(this, it) })
        }
        if (savedInstanceState == null) open(intent)
        goLive()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        open(intent)
    }

    /** A QR code read by the phone's own camera app opens this activity. */
    private fun open(intent: Intent) {
        intent.dataString?.let(PcLink::parse)?.let { Streamer.offer(it) }
    }

    /** Opening the app is enough: the PC connects by itself. */
    private fun goLive() {
        val needed = buildList {
            add(Manifest.permission.CAMERA)
            if (Build.VERSION.SDK_INT >= 33) add(Manifest.permission.POST_NOTIFICATIONS)
        }.filter { ContextCompat.checkSelfPermission(this, it) != PackageManager.PERMISSION_GRANTED }
        if (Manifest.permission.CAMERA !in needed) StreamService.start(this)
        if (needed.isNotEmpty()) permissions.launch(needed.toTypedArray())
    }

    /** Black screen at minimum brightness: the camera keeps streaming and the phone stays cooler. */
    private fun dim(on: Boolean) {
        dimmed = on
        window.attributes = window.attributes.apply { screenBrightness = if (on) 0.01f else WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE }
    }
}
