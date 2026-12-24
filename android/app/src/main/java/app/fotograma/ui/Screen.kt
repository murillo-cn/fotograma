package app.fotograma.ui

import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import app.fotograma.Phase
import app.fotograma.Streamer
import app.fotograma.UiState
import java.util.Locale

private val Back = Color(0xFF141414)
private val Panel = Color(0xFF262626)
private val Ink = Color(0xFFE4E4E1)
private val Dim = Color(0xFFA3A39F)
private val Live = Color(0xFFE0483E)
private val Warn = Color(0xFFE0A23B)
private val Shape = RoundedCornerShape(6.dp)

/** The phone's screen only shows state and connection; the camera is run from the PC. */
@Composable
fun Screen(
    state: UiState, denied: Boolean, dimmed: Boolean, onDim: (Boolean) -> Unit,
    onPower: () -> Unit, onScan: (Boolean) -> Unit, onForget: () -> Unit, onAnswer: (Boolean) -> Unit,
) = CompositionLocalProvider(LocalTextStyle provides TextStyle(color = Ink, fontSize = 15.sp, lineHeight = 21.sp)) {
    Box(Modifier.fillMaxSize().background(Back)) {
        Column(Modifier.fillMaxSize().safeDrawingPadding().padding(horizontal = 16.dp)) {
            Header(state)
            Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                val s = state.settings
                when {
                    denied -> Message("Permita o uso da câmera nas configurações do Android para transmitir.")
                    state.phase == Phase.STOPPED -> Message("Câmera desligada.")
                    s.hlg -> Message("Capturando em HDR de 10 bits. O sinal vai direto ao codificador, sem prévia aqui; veja a imagem no computador.")
                    else -> Preview(Modifier.aspectRatio(s.height.toFloat() / s.width).clip(Shape))
                }
                if (state.scanning) Text("Aponte para o QR na tela do computador", Modifier.align(Alignment.TopCenter).padding(12.dp).clip(Shape).background(Color(0xCC141414)).padding(12.dp, 8.dp))
            }
            state.error?.let { Text(it, Modifier.padding(top = 10.dp), color = Warn) }
            if (state.throttled) Text("Qualidade reduzida para 1080p30 porque o celular esquentou.", Modifier.padding(top = 10.dp), color = Warn)
            Lenses(state)
            Connection(state, onScan, onForget)
            Row(Modifier.fillMaxWidth().padding(vertical = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(if (state.phase == Phase.STOPPED) "Ligar câmera" else "Desligar", Modifier.weight(1f), onClick = onPower)
                Button("Apagar tela", Modifier.weight(1f), enabled = state.phase != Phase.STOPPED) { onDim(true) }
            }
        }
        state.pairing?.let { r ->
            Dialog("Conectar a ${r.pcName}?", { r.decide(false) }, { r.decide(true) }) {
                Text(r.code.chunked(3).joinToString(" "), fontSize = 34.sp, lineHeight = 40.sp, fontWeight = FontWeight.SemiBold, letterSpacing = 2.sp)
                Text("Aceite só se o computador mostrar o mesmo código.", color = Dim)
            }
        }
        state.offered?.let { l ->
            Dialog("Transmitir para ${l.host}?", { onAnswer(false) }, { onAnswer(true) }) {
                Text("Este link pede acesso à sua câmera. Aceite só se você acabou de ler o QR do Fotograma no seu computador.", color = Dim)
            }
        }
        if (dimmed) Box(Modifier.fillMaxSize().background(Color.Black).tap { onDim(false) }, contentAlignment = Alignment.Center) {
            Text("Toque para acender", color = Color(0x55FFFFFF))
        }
    }
}

@Composable
private fun Header(state: UiState) = Column(Modifier.fillMaxWidth().padding(vertical = 12.dp)) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (state.phase == Phase.STREAMING) Box(Modifier.size(9.dp).clip(CircleShape).background(Live))
        Text(when (state.phase) {
            Phase.STREAMING -> "No ar em ${state.pc}"
            Phase.WAITING -> "Aguardando o computador"
            Phase.STARTING -> "Iniciando a câmera"
            Phase.ERROR -> "Câmera interrompida"
            Phase.STOPPED -> "Fotograma"
        }, fontSize = 18.sp, fontWeight = FontWeight.SemiBold)
    }
    val s = state.settings
    if (state.phase != Phase.STOPPED) Text(buildString {
        append("${s.width}×${s.height}, ${s.fps} fps, ${if (s.codec.key == "hevc") "HEVC" else "H.264"}${if (s.hlg) " 10 bits HLG" else ""}")
        if (state.phase == Phase.STREAMING) append(String.format(Locale.ROOT, "\nEnviando %.0f fps, %.1f Mbps", state.sentFps, state.mbps).replace('.', ','))
    }, color = Dim, fontSize = 13.sp)
}

@Composable
private fun Lenses(state: UiState) {
    if (state.lenses.size < 2) return
    Row(Modifier.padding(top = 12.dp).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        state.lenses.forEach { l ->
            Button(l.label, Modifier.widthIn(min = 56.dp), primary = l.key == state.settings.lens) { Streamer.apply { it.copy(lens = l.key, zoom = 1f) } }
        }
    }
}

@Composable
private fun Connection(state: UiState, onScan: (Boolean) -> Unit, onForget: () -> Unit) {
    if (state.phase == Phase.STREAMING || state.phase == Phase.STOPPED) return
    Column(Modifier.fillMaxWidth().padding(top = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(when {
            state.link != null && state.dialError != null -> "Sem resposta de ${state.link.host}. Abra o Fotograma no computador e confira se os dois estão na mesma rede."
            state.link != null -> "Procurando ${state.link.host}"
            else -> "Abra o Fotograma no computador, no mesmo Wi-Fi. Deixe o celular carregando: a câmera gasta muita bateria, principalmente em 4K. Endereço deste celular: ${state.address ?: "sem Wi-Fi"}"
        }, color = Dim, fontSize = 13.sp)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(if (state.scanning) "Cancelar leitura" else "Conectar por QR", Modifier.weight(1f), primary = !state.scanning) { onScan(!state.scanning) }
            if (state.link != null) Button("Esquecer PC", Modifier.weight(1f), onClick = onForget)
        }
    }
}

@Composable
private fun Preview(modifier: Modifier) = AndroidView(modifier = modifier, factory = { ctx ->
    SurfaceView(ctx).apply {
        holder.addCallback(object : SurfaceHolder.Callback {
            override fun surfaceCreated(h: SurfaceHolder) = Unit
            override fun surfaceChanged(h: SurfaceHolder, format: Int, w: Int, hh: Int) = set(h.surface, w, hh)
            override fun surfaceDestroyed(h: SurfaceHolder) = set(null, 0, 0)
            private fun set(s: Surface?, w: Int, h: Int) = Streamer.setPreview(s, w, h)
        })
    }
})

@Composable
private fun Message(text: String) = Text(text, Modifier.padding(24.dp), color = Dim, textAlign = TextAlign.Center)

@Composable
private fun Button(label: String, modifier: Modifier = Modifier, primary: Boolean = false, enabled: Boolean = true, onClick: () -> Unit) =
    Box(modifier.heightIn(min = 48.dp).clip(Shape).background(if (primary) Ink else Panel).clickable(enabled = enabled, onClick = onClick).padding(horizontal = 14.dp), contentAlignment = Alignment.Center) {
        Text(label, color = when { !enabled -> Color(0xFF6E6E6B); primary -> Back; else -> Ink }, fontWeight = FontWeight.Medium, textAlign = TextAlign.Center)
    }

@Composable
private fun BoxScope.Dialog(title: String, onNo: () -> Unit, onYes: () -> Unit, content: @Composable () -> Unit) =
    Box(Modifier.matchParentSize().background(Color(0xB3000000)).tap {}, contentAlignment = Alignment.Center) {
        Column(Modifier.padding(24.dp).widthIn(max = 420.dp).clip(Shape).background(Color(0xFF1D1D1D)).border(1.dp, Color(0xFF383838), Shape).padding(20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Text(title, fontSize = 18.sp, fontWeight = FontWeight.SemiBold)
            content()
            Row(Modifier.fillMaxWidth().padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button("Recusar", Modifier.weight(1f), onClick = onNo)
                Button("Conectar", Modifier.weight(1f), primary = true, onClick = onYes)
            }
        }
    }

/** A tap without the ripple, for full-screen areas. */
@Composable
private fun Modifier.tap(onClick: () -> Unit) = clickable(remember { MutableInteractionSource() }, indication = null, onClick = onClick)
