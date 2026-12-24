import AVFoundation
import UIKit

/// Une câmera, codificador e rede. Tudo que toca a câmera roda em `queue`.
final class Camera: NSObject, ObservableObject, AVCaptureVideoDataOutputSampleBufferDelegate, AVCaptureMetadataOutputObjectsDelegate {
    struct Lens: Identifiable { let device: AVCaptureDevice; let label: String; var id: String { device.uniqueID } }

    @Published private(set) var pc: String?
    @Published private(set) var error: String?
    @Published private(set) var request: Server.Request?
    @Published private(set) var settings = Settings.load()
    @Published private(set) var lenses: [Lens] = []
    @Published private(set) var scanning = false
    @Published private(set) var link: PcLink?
    /// Link aberto de fora do app; só vale depois da confirmação.
    @Published var offered: PcLink?

    let session = AVCaptureSession()
    private let queue = DispatchQueue(label: "fotograma.camera", qos: .userInteractive)
    private let videoQueue = DispatchQueue(label: "fotograma.video", qos: .userInteractive)
    private let video = AVCaptureVideoDataOutput()
    private let codes = AVCaptureMetadataOutput()
    private let server = Server()
    private var current = Settings.load() // cópia de `settings` em `queue`
    private var device: AVCaptureDevice?
    private var started = false, reading = false
    private var timer: DispatchSourceTimer?
    private var mbps = 0.0, congestedAt = Date.distantPast

    private let lock = NSLock()
    private var encoder: Encoder?
    private var rotation = 90, live = false, droppedByCamera = 0

    // MARK: Início

    func start() {
        guard !started else { return }
        started = true
        UIDevice.current.isBatteryMonitoringEnabled = true
        UIDevice.current.beginGeneratingDeviceOrientationNotifications()
        link = UserDefaults.standard.data(forKey: "pc").flatMap { try? JSONDecoder().decode(PcLink.self, from: $0) }
        let center = NotificationCenter.default
        center.addObserver(forName: UIDevice.orientationDidChangeNotification, object: nil, queue: .main) { [weak self] _ in self?.orient() }
        center.addObserver(forName: .AVCaptureSessionWasInterrupted, object: session, queue: nil) { [weak self] _ in self?.show("Câmera pausada pelo iOS. Mantenha o Fotograma aberto na tela.") }
        center.addObserver(forName: .AVCaptureSessionInterruptionEnded, object: session, queue: nil) { [weak self] _ in self?.show(nil); self?.lockedEncoder()?.requestKeyFrame() }
        center.addObserver(forName: .AVCaptureSessionRuntimeError, object: session, queue: nil) { [weak self] n in
            guard let self else { return }
            self.show((n.userInfo?[AVCaptureSessionErrorKey] as? Error)?.localizedDescription ?? "A câmera parou")
            self.queue.asyncAfter(deadline: .now() + 1) { self.session.startRunning(); if self.session.isRunning { self.show(nil) } }
        }
        AVCaptureDevice.requestAccess(for: .video) { [weak self] ok in
            guard let self else { return }
            guard ok else { self.show("Permita o uso da câmera em Ajustes > Fotograma."); return }
            self.queue.async { self.configure() }
        }
    }

    private func configure() {
        let types: [AVCaptureDevice.DeviceType] = [.builtInWideAngleCamera, .builtInUltraWideCamera, .builtInTelephotoCamera]
        let found = AVCaptureDevice.DiscoverySession(deviceTypes: types, mediaType: .video, position: .unspecified).devices
        // Comparação pelo ângulo de visão: 0,5x, 1x, 3x… como no app Câmera.
        func reach(_ d: AVCaptureDevice) -> Double { 1 / tan(Double(d.activeFormat.videoFieldOfView) * .pi / 360) }
        let main = found.first { $0.position == .back && $0.deviceType == .builtInWideAngleCamera }
        let list = found.sorted { ($0.position == .back ? 0 : 1, reach($0)) < ($1.position == .back ? 0 : 1, reach($1)) }.map { d -> Lens in
            guard d.position == .back, let main else { return Lens(device: d, label: d.position == .front ? (d.deviceType == .builtInUltraWideCamera ? "Frontal ampla" : "Frontal") : "1x") }
            let x = reach(d) / reach(main), r = x < 1 ? (x * 10).rounded() / 10 : x.rounded()
            return Lens(device: d, label: (r == r.rounded() ? String(Int(r)) : String(r).replacingOccurrences(of: ".", with: ",")) + "x")
        }
        guard let first = list.first(where: { $0.device == main }) ?? list.first else { show("Nenhuma câmera disponível"); return }
        if !list.contains(where: { $0.id == current.lens }) { current.lens = first.id }

        video.alwaysDiscardsLateVideoFrames = true
        video.setSampleBufferDelegate(self, queue: videoQueue)
        if session.canAddOutput(video) { session.addOutput(video) }
        if session.canAddOutput(codes) { session.addOutput(codes); codes.setMetadataObjectsDelegate(self, queue: queue) }
        session.automaticallyConfiguresCaptureDeviceForWideColor = false

        server.hello = { [unowned self] in queue.sync { hello() } }
        server.onControl = { [unowned self] c in queue.async { self.control(c) } }
        server.onClient = { [unowned self] name in
            lock.lock(); live = name != nil; lock.unlock()
            DispatchQueue.main.async { self.pc = name }
        }
        server.onRequest = { [unowned self] r in DispatchQueue.main.async { self.request = r } }
        server.onKeyFrame = { [unowned self] in lockedEncoder()?.requestKeyFrame() }
        server.onError = { [unowned self] e in show(e) }
        server.onCongested = { [unowned self] in queue.async { self.congestedAt = Date(); self.setBitrate(max(3, self.mbps * 0.7)) } }
        server.start()

        lensList = list
        DispatchQueue.main.async { self.lenses = list; self.orient() }
        reopen()
        session.startRunning()

        let t = DispatchSource.makeTimerSource(queue: queue)
        t.schedule(deadline: .now() + 1, repeating: 1)
        t.setEventHandler { [weak self] in self?.tick() }
        t.resume()
        timer = t
    }

    // MARK: Formatos

    /// Só entram formatos que realmente entregam o perfil pedido.
    private func formats(_ d: AVCaptureDevice, _ profile: String) -> [AVCaptureDevice.Format] {
        d.formats.filter { f in
            let s = CMVideoFormatDescriptionGetDimensions(f.formatDescription), type = CMFormatDescriptionGetMediaSubType(f.formatDescription)
            guard s.height >= 720, s.width <= 3840 else { return false }
            switch profile {
            case "hlg": return type == kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange && f.supportedColorSpaces.contains(.HLG_BT2020)
            case "log":
                guard #available(iOS 17, *) else { return false }
                return f.supportedColorSpaces.contains(.appleLog)
            default: return type == kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange || type == kCVPixelFormatType_420YpCbCr8BiPlanarFullRange
            }
        }
    }

    private func rate(_ f: AVCaptureDevice.Format) -> Double { f.videoSupportedFrameRateRanges.map(\.maxFrameRate).max() ?? 0 }
    private func size(_ f: AVCaptureDevice.Format) -> (w: Int, h: Int) { let d = CMVideoFormatDescriptionGetDimensions(f.formatDescription); return (Int(d.width), Int(d.height)) }

    /// Abre a lente, o formato e o codificador das configurações atuais.
    private func reopen() {
        guard let d = AVCaptureDevice(uniqueID: current.lens) else { return }
        if formats(d, current.profile).isEmpty { current.profile = "sdr" }
        if current.transfer != .sdr { current.codec = "hevc" }
        if !Encoder.supports(hevc: true) { current.codec = "h264" }
        let options = formats(d, current.profile)
        // Tamanho mais próximo, depois a cadência, depois o sensor sem binning.
        let best = options.min { a, b in
            func cost(_ f: AVCaptureDevice.Format) -> Double {
                let s = size(f)
                return Double(abs(s.w - current.width) * 10 + abs(s.h - current.height)) * 100 + max(0, Double(current.fps) - rate(f)) * 10 + (f.isVideoBinned ? 1 : 0)
            }
            return cost(a) < cost(b)
        }
        guard let format = best else { show("Esta lente não tem formato de vídeo utilizável"); return }
        let s = size(format)
        (current.width, current.height, current.fps) = (s.w, s.h, min(current.fps, Int(rate(format))))

        lock.lock(); let old = encoder; encoder = nil; lock.unlock()
        old?.stop()
        session.beginConfiguration()
        if device != d {
            session.inputs.forEach(session.removeInput)
            guard let input = try? AVCaptureDeviceInput(device: d), session.canAddInput(input) else {
                session.commitConfiguration()
                show("A câmera está em uso por outro aplicativo")
                return
            }
            session.addInput(input)
            device = d
        }
        do {
            try d.lockForConfiguration()
            d.activeFormat = format
            if #available(iOS 17, *), current.profile == "log" { d.activeColorSpace = .appleLog }
            else { d.activeColorSpace = current.profile == "hlg" ? .HLG_BT2020 : .sRGB }
            let step = CMTime(value: 1, timescale: CMTimeScale(current.fps))
            d.activeVideoMinFrameDuration = step
            d.activeVideoMaxFrameDuration = step
            d.unlockForConfiguration()
        } catch { show(error.localizedDescription) }
        video.videoSettings = [kCVPixelBufferPixelFormatTypeKey as String: current.transfer == .sdr ? kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange : kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange]
        if let c = video.connection(with: .video) {
            if c.isVideoOrientationSupported { c.videoOrientation = .landscapeRight }
            if c.isVideoStabilizationSupported { c.preferredVideoStabilizationMode = current.eis ? .standard : .off }
        }
        lookForCodes()
        session.commitConfiguration()

        if mbps <= 0 || mbps > current.bitrate { mbps = current.bitrate }
        do {
            let e = try Encoder(hevc: current.codec == "hevc", width: s.w, height: s.h, fps: current.fps, transfer: current.transfer, mbps: mbps) { [weak self] key, pts, unit in
                guard let self else { return }
                self.lock.lock(); let r = self.rotation; self.lock.unlock()
                self.server.submit(key: key, ptsMicros: pts, rotation: r, unit)
            }
            server.setConfig(Wire.config(hevc: current.codec == "hevc", width: s.w, height: s.h, fps: current.fps, transfer: current.transfer))
            lock.lock(); encoder = e; lock.unlock()
            show(nil)
        } catch { show(error.localizedDescription) }
        applyControls(from: nil)
        publish()
    }

    // MARK: Controles nativos

    private func applyControls(from old: Settings?) {
        guard let d = device else { return }
        let s = current, f = d.activeFormat
        func changed<T: Equatable>(_ k: KeyPath<Settings, T>) -> Bool { old == nil || old![keyPath: k] != s[keyPath: k] }
        do { try d.lockForConfiguration() } catch { show(error.localizedDescription); return }
        defer { d.unlockForConfiguration() }

        if changed(\.ae) || changed(\.iso) || changed(\.shutterNs) || changed(\.aeLock) {
            if s.ae == "manual", d.isExposureModeSupported(.custom) {
                let longest = min(CMTimeGetSeconds(f.maxExposureDuration), 1 / Double(s.fps))
                let t = min(longest, max(CMTimeGetSeconds(f.minExposureDuration), s.shutterNs / 1e9))
                d.setExposureModeCustom(duration: CMTime(seconds: t, preferredTimescale: 1_000_000_000), iso: min(f.maxISO, max(f.minISO, Float(s.iso))))
            } else {
                let m: AVCaptureDevice.ExposureMode = s.aeLock ? .locked : .continuousAutoExposure
                if d.isExposureModeSupported(m) { d.exposureMode = m }
            }
        }
        if changed(\.ev) { d.setExposureTargetBias(min(d.maxExposureTargetBias, max(d.minExposureTargetBias, Float(s.ev)))) }
        if changed(\.wb) || changed(\.kelvin) || changed(\.tint) || changed(\.awbLock) {
            if s.wb == "manual", d.isLockingWhiteBalanceWithCustomDeviceGainsSupported {
                var g = d.deviceWhiteBalanceGains(for: .init(temperature: Float(s.kelvin), tint: Float(s.tint * 1.5))) // o iOS usa -150…150
                let top = d.maxWhiteBalanceGain
                g.redGain = min(top, max(1, g.redGain)); g.greenGain = min(top, max(1, g.greenGain)); g.blueGain = min(top, max(1, g.blueGain))
                d.setWhiteBalanceModeLocked(with: g)
            } else {
                let m: AVCaptureDevice.WhiteBalanceMode = s.awbLock ? .locked : .continuousAutoWhiteBalance
                if d.isWhiteBalanceModeSupported(m) { d.whiteBalanceMode = m }
            }
        }
        if changed(\.af) || changed(\.focus) || changed(\.afLock) {
            if s.af == "manual", d.isLockingFocusWithCustomLensPositionSupported { d.setFocusModeLocked(lensPosition: Float(min(1, max(0, s.focus)))) }
            else {
                let m: AVCaptureDevice.FocusMode = s.afLock ? .locked : .continuousAutoFocus
                if d.isFocusModeSupported(m) { d.focusMode = m }
            }
        }
        if changed(\.zoom) { d.videoZoomFactor = min(topZoom(d), max(1, CGFloat(s.zoom))) }
        if changed(\.torch), d.hasTorch, d.isTorchAvailable { d.torchMode = s.torch ? .on : .off }
    }

    /// Temperatura medida pelo automático. Fora de 1…máximo o iOS encerra o app na conversão.
    private func kelvin(_ d: AVCaptureDevice) -> AVCaptureDevice.WhiteBalanceTemperatureAndTintValues? {
        let g = d.deviceWhiteBalanceGains, top = d.maxWhiteBalanceGain
        return [g.redGain, g.greenGain, g.blueGain].allSatisfy { $0 >= 1 && $0 <= top } ? d.temperatureAndTintValues(for: g) : nil
    }

    private func topZoom(_ d: AVCaptureDevice) -> CGFloat { min(16, d.activeFormat.videoMaxZoomFactor) }

    private func control(_ c: [String: Any]) {
        if c["keyframe"] as? Bool == true { lockedEncoder()?.requestKeyFrame() }
        if let p = c["focusPoint"] as? [String: Double], let x = p["x"], let y = p["y"] { focus(CGPoint(x: x, y: y)) }
        guard let set = c["set"] as? [String: Any] else { return }
        change { now in
            var next = now.merging(set)
            // Entrar no manual parte do valor que o automático usava, sem salto.
            if let d = self.device {
                if next.ae == "manual", now.ae != "manual" {
                    if set["iso"] == nil { next.iso = Double(d.iso) }
                    if set["shutterNs"] == nil { next.shutterNs = CMTimeGetSeconds(d.exposureDuration) * 1e9 }
                }
                if next.af == "manual", now.af != "manual", set["focus"] == nil { next.focus = Double(d.lensPosition) }
                if next.wb == "manual", now.wb != "manual", set["kelvin"] == nil, set["tint"] == nil, let t = self.kelvin(d) {
                    (next.kelvin, next.tint) = (Double(t.temperature), Double(t.tint) / 1.5)
                }
            }
            return next
        }
        if set["af"] as? String == "continuous", !current.afLock, let d = device, d.isFocusModeSupported(.continuousAutoFocus), (try? d.lockForConfiguration()) != nil {
            if d.isFocusPointOfInterestSupported { d.focusPointOfInterest = CGPoint(x: 0.5, y: 0.5) }
            d.focusMode = .continuousAutoFocus
            d.unlockForConfiguration()
        }
    }

    /// Precisa rodar em `queue`.
    private func change(_ f: (Settings) -> Settings) {
        let old = current
        var next = f(old)
        next.bitrate = min(150, max(2, next.bitrate)); next.fps = max(1, next.fps)
        if !lensExists(next.lens) { next.lens = old.lens }
        guard next != old else { server.announce(.state, state()); return }
        current = next
        if next.needsRestart(old) { reopen() } else { applyControls(from: old); publish() }
        if next.bitrate != old.bitrate { setBitrate(next.bitrate) }
        if next.lens != old.lens || next.profile != old.profile { server.announce(.state, hello()) } else { server.announce(.state, state()) }
    }

    private func lensExists(_ id: String) -> Bool { AVCaptureDevice(uniqueID: id) != nil }

    /// Na imagem do sensor deitado, a mesma referência usada pelo iOS.
    private func focus(_ p: CGPoint) {
        guard let d = device, d.isFocusPointOfInterestSupported, current.af != "manual", d.isFocusModeSupported(.autoFocus), (try? d.lockForConfiguration()) != nil else { return }
        d.focusPointOfInterest = p
        d.focusMode = .autoFocus
        d.unlockForConfiguration()
    }

    func use(_ lens: Lens) { queue.async { self.change { var s = $0; s.lens = lens.id; s.zoom = 1; return s } } }

    private func setBitrate(_ v: Double) { mbps = v; lockedEncoder()?.setBitrate(v) }

    // MARK: Conexão

    func scan(_ on: Bool) {
        scanning = on
        queue.async { self.reading = on; self.lookForCodes() }
        guard on else { return }
        queue.async { if let back = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back) { self.change { var s = $0; s.lens = back.uniqueID; s.profile = "sdr"; return s } } }
    }

    /// O leitor de QR só gasta bateria enquanto a tela de leitura está aberta.
    private func lookForCodes() {
        codes.metadataObjectTypes = reading && codes.availableMetadataObjectTypes.contains(.qr) ? [.qr] : []
    }

    func metadataOutput(_ output: AVCaptureMetadataOutput, didOutput objects: [AVMetadataObject], from connection: AVCaptureConnection) {
        guard let text = (objects.first as? AVMetadataMachineReadableCodeObject)?.stringValue, let link = PcLink(text) else { return }
        DispatchQueue.main.async { if self.scanning { self.connect(link) } }
    }

    /// Um link pode vir de uma página qualquer: fora do leitor do próprio app, ele exige confirmação.
    func open(_ url: URL) { offered = PcLink(url.absoluteString) }

    func connect(_ link: PcLink) {
        scan(false)
        offered = nil
        Identity.trusted.insert(link.fingerprint) // ler o QR na tela do PC é a autorização
        self.link = link
        queue.async { self.linkToken = link.token }
        UserDefaults.standard.set(try? JSONEncoder().encode(link), forKey: "pc")
        server.drop()
        server.dial(link)
    }

    func forget() {
        link = nil
        UserDefaults.standard.removeObject(forKey: "pc")
    }

    private func tick() {
        if mbps < current.bitrate, Date().timeIntervalSince(congestedAt) > 5 { setBitrate(min(current.bitrate, mbps * 1.1)) }
        server.announce(.state, state())
        DispatchQueue.main.async { if self.pc == nil, let l = self.link { self.server.dial(l) } }
    }

    // MARK: O que o PC recebe

    private func hello() -> [String: Any] {
        guard let d = device else { return ["device": "iPhone", "lenses": [], "sizes": []] }
        let f = d.activeFormat
        var sizes: [(w: Int, h: Int, fps: Double)] = []
        for x in formats(d, current.profile) {
            let s = size(x), r = rate(x)
            if let i = sizes.firstIndex(where: { $0.w == s.w && $0.h == s.h }) { sizes[i].fps = max(sizes[i].fps, r) } else { sizes.append((s.w, s.h, r)) }
        }
        sizes.sort { $0.w * $0.h > $1.w * $1.h }
        var caps: [String: Any] = [
            "ev": [d.minExposureTargetBias, d.maxExposureTargetBias, 0.1], "zoom": [1, topZoom(d)], "torch": d.hasTorch,
            "focus": d.isLockingFocusWithCustomLensPositionSupported, "ois": false, "eis": f.isVideoStabilizationModeSupported(.standard),
            "hlg": !formats(d, "hlg").isEmpty, "log": !formats(d, "log").isEmpty, "locks": true,
        ]
        var no = ["ois": "No iPhone a estabilização óptica é sempre controlada pelo próprio aparelho."]
        if d.isExposureModeSupported(.custom) {
            caps["iso"] = [f.minISO, f.maxISO]
            caps["shutterNs"] = [CMTimeGetSeconds(f.minExposureDuration) * 1e9, CMTimeGetSeconds(f.maxExposureDuration) * 1e9]
        } else { no["iso"] = "Esta lente não aceita exposição manual."; no["shutterNs"] = no["iso"] }
        if d.isLockingWhiteBalanceWithCustomDeviceGainsSupported { caps["kelvin"] = [2300, 10000]; caps["tint"] = true }
        else { no["kelvin"] = "Esta lente não aceita balanço de branco manual."; no["tint"] = no["kelvin"] }
        if caps["focus"] as? Bool == false { no["focus"] = "Esta lente tem foco fixo." }
        if !d.hasTorch { no["torch"] = "Esta lente não tem lanterna." }
        if caps["eis"] as? Bool == false { no["eis"] = "Indisponível nesta resolução e cadência." }
        if caps["hlg"] as? Bool == false { no["hlg"] = "Esta lente não captura HDR de 10 bits." }
        if caps["log"] as? Bool == false { no["log"] = "Apple Log exige um iPhone 15 Pro ou mais novo compatível, com iOS 17." }
        let list = lensList
        return [
            "device": UIDevice.current.name, "platform": "ios", "system": "iOS \(UIDevice.current.systemVersion)", "address": Network4.address().map { "\($0):\(Wire.port)" } ?? "", "token": linkToken ?? "",
            "lenses": list.map { ["id": $0.id, "label": $0.label, "facing": $0.device.position == .front ? "front" : "back"] },
            "sizes": sizes.map { s in ["w": s.w, "h": s.h, "fps": [24, 25, 30, 50, 60].filter { Double($0) <= s.fps + 0.01 }] as [String: Any] },
            "codecs": Encoder.supports(hevc: true) ? (current.transfer == .sdr ? ["hevc", "h264"] : ["hevc"]) : ["h264"], "caps": caps, "unavailable": no,
        ]
    }

    private func state() -> [String: Any] {
        var s = current.dictionary
        if let d = device {
            if current.ae != "manual" { s["iso"] = d.iso; s["shutterNs"] = CMTimeGetSeconds(d.exposureDuration) * 1e9 }
            if current.af != "manual" { s["focus"] = d.lensPosition }
            if current.wb != "manual" {
                if let t = kelvin(d) { s["kelvin"] = Int(t.temperature); s["tint"] = Int(t.tint / 1.5) }
            }
        }
        if UIDevice.current.batteryLevel >= 0 {
            s["battery"] = Int((UIDevice.current.batteryLevel * 100).rounded())
            s["charging"] = UIDevice.current.batteryState != .unplugged
        }
        lock.lock(); s["dropped"] = server.dropped + droppedByCamera; lock.unlock()
        switch ProcessInfo.processInfo.thermalState { case .fair: s["thermal"] = "Leve"; case .serious: s["thermal"] = "Alta"; case .critical: s["thermal"] = "Crítica"; default: s["thermal"] = "Normal" }
        return s
    }

    /// Cópias, em `queue`, do que a tela publica.
    private var lensList: [Lens] = []
    private var linkToken: String?

    // MARK: Quadros

    func captureOutput(_ output: AVCaptureOutput, didOutput sample: CMSampleBuffer, from connection: AVCaptureConnection) {
        lock.lock(); let e = live ? encoder : nil; lock.unlock()
        guard let e, let image = CMSampleBufferGetImageBuffer(sample) else { return }
        e.encode(image, CMSampleBufferGetPresentationTimeStamp(sample))
    }

    func captureOutput(_ output: AVCaptureOutput, didDrop sample: CMSampleBuffer, from connection: AVCaptureConnection) {
        lock.lock(); if live { droppedByCamera += 1 }; lock.unlock()
    }

    private func lockedEncoder() -> Encoder? { lock.lock(); defer { lock.unlock() }; return encoder }

    // MARK: Tela

    private func orient() {
        let front = settings.lens.isEmpty ? false : AVCaptureDevice(uniqueID: settings.lens)?.position == .front
        lock.lock(); defer { lock.unlock() }
        // Giro horário que deixa em pé a imagem capturada em landscapeRight.
        switch UIDevice.current.orientation {
        case .landscapeLeft: rotation = 0
        case .landscapeRight: rotation = 180
        case .portrait: rotation = front ? 270 : 90
        case .portraitUpsideDown: rotation = front ? 90 : 270
        default: break // deitado na mesa: mantém o último
        }
    }

    private func publish() {
        let s = current
        s.save()
        DispatchQueue.main.async { self.settings = s; self.orient() }
    }

    private func show(_ text: String?) { DispatchQueue.main.async { if self.error != text { self.error = text } } }
}

/// Endereço IPv4 do Wi-Fi.
enum Network4 {
    static func address() -> String? {
        var list: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&list) == 0 else { return nil }
        defer { freeifaddrs(list) }
        var next = list
        while let i = next?.pointee {
            if let a = i.ifa_addr, a.pointee.sa_family == UInt8(AF_INET), String(cString: i.ifa_name) == "en0" {
                var host = [CChar](repeating: 0, count: Int(NI_MAXHOST))
                if getnameinfo(a, socklen_t(a.pointee.sa_len), &host, socklen_t(host.count), nil, 0, NI_NUMERICHOST) == 0 { return String(cString: host) }
            }
            next = i.ifa_next
        }
        return nil
    }
}
