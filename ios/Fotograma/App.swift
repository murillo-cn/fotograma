import AVFoundation
import SwiftUI

@main
struct FotogramaApp: App {
    @StateObject private var camera = Camera()

    var body: some Scene {
        WindowGroup {
            Screen(camera: camera).preferredColorScheme(.dark)
                .onAppear { camera.start(); UIApplication.shared.isIdleTimerDisabled = true }
                .onOpenURL(perform: camera.open)
        }
    }
}

/// O celular só mostra estado e conexão; a câmera é operada no computador.
struct Screen: View {
    @ObservedObject var camera: Camera
    @State private var dimmed = false
    @State private var brightness = UIScreen.main.brightness

    private let back = Color(white: 0.078), ink = Color(red: 0.894, green: 0.894, blue: 0.882), dim = Color(white: 0.64)

    var body: some View {
        ZStack {
            back.ignoresSafeArea()
            VStack(alignment: .leading, spacing: 12) {
                header
                Preview(session: camera.session).aspectRatio(CGFloat(camera.settings.height) / CGFloat(camera.settings.width), contentMode: .fit)
                    .clipShape(RoundedRectangle(cornerRadius: 6)).frame(maxWidth: .infinity, maxHeight: .infinity)
                    .overlay(alignment: .top) { if camera.scanning { Text("Aponte para o QR na tela do computador").padding(10).background(back.opacity(0.85)).padding(12) } }
                if let e = camera.error { Text(e).foregroundColor(.orange) }
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) { ForEach(camera.lenses) { l in button(l.label, on: l.id == camera.settings.lens) { camera.use(l) } } }
                }
                if camera.pc == nil { connection }
                button("Apagar tela", wide: true) { brightness = UIScreen.main.brightness; UIScreen.main.brightness = 0; dimmed = true }
            }.padding(16)
            if dimmed {
                Color.black.ignoresSafeArea().overlay(Text("Toque para acender").foregroundColor(.white.opacity(0.35)))
                    .onTapGesture { dimmed = false; UIScreen.main.brightness = brightness }
            }
        }
        .foregroundColor(ink).font(.system(size: 15)).statusBarHidden()
        .alert("Conectar a \(camera.request?.name ?? "")?", isPresented: .constant(camera.request != nil)) {
            Button("Recusar", role: .cancel) { camera.request?.answer(false) }
            Button("Conectar") { camera.request?.answer(true) }
        } message: { Text("\(camera.request?.code ?? "")\nAceite só se o computador mostrar o mesmo código.") }
        .alert("Transmitir para \(camera.offered?.host ?? "")?", isPresented: Binding(get: { camera.offered != nil }, set: { if !$0 { camera.offered = nil } }), presenting: camera.offered) { l in
            Button("Recusar", role: .cancel) {}
            Button("Conectar") { camera.connect(l) }
        } message: { _ in Text("Este link pede acesso à sua câmera. Aceite só se você acabou de ler o QR do Fotograma no seu computador.") }
    }

    private var header: some View {
        let s = camera.settings
        return VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 8) {
                if camera.pc != nil { Circle().fill(.red).frame(width: 9, height: 9) }
                Text(camera.pc.map { "No ar em \($0)" } ?? "Aguardando o computador").font(.system(size: 18, weight: .semibold))
            }
            Text("\(String(s.width))×\(String(s.height)), \(s.fps) fps, \(s.codec == "hevc" ? "HEVC" : "H.264")\(s.profile == "hlg" ? " 10 bits HLG" : s.profile == "log" ? " 10 bits Apple Log" : "")")
                .font(.system(size: 13)).foregroundColor(dim)
        }
    }

    private var connection: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(camera.link.map { "Procurando \($0.host). Abra o Fotograma no computador, na mesma rede." }
                ?? "Abra o Fotograma no computador e leia o QR, no mesmo Wi-Fi. Deixe o iPhone carregando: a câmera gasta muita bateria, principalmente em 4K. Endereço deste iPhone: \(Network4.address() ?? "sem Wi-Fi")")
                .font(.system(size: 13)).foregroundColor(dim)
            HStack(spacing: 8) {
                button(camera.scanning ? "Cancelar leitura" : "Conectar por QR", on: !camera.scanning, wide: true) { camera.scan(!camera.scanning) }
                if camera.link != nil { button("Esquecer PC", wide: true) { camera.forget() } }
            }
        }
    }

    private func button(_ label: String, on: Bool = false, wide: Bool = false, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(label).fontWeight(.medium).padding(.horizontal, 14).frame(minWidth: 56, maxWidth: wide ? .infinity : nil, minHeight: 48)
                .foregroundColor(on ? back : ink).background(on ? ink : Color(white: 0.15)).clipShape(RoundedRectangle(cornerRadius: 6))
        }
    }
}

struct Preview: UIViewRepresentable {
    let session: AVCaptureSession

    final class Layer: UIView {
        override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }
    }

    func makeUIView(context: Context) -> Layer {
        let v = Layer()
        (v.layer as? AVCaptureVideoPreviewLayer)?.session = session
        (v.layer as? AVCaptureVideoPreviewLayer)?.videoGravity = .resizeAspectFill
        return v
    }

    func updateUIView(_ view: Layer, context: Context) {}
}
