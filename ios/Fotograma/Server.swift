import Foundation
import Network
import Security

/// Atende um computador por vez em TLS 1.3 com certificado dos dois lados.
///
/// O iPhone é sempre o servidor TLS. Quando é ele quem chama o PC (QR), a
/// conexão TCP de saída é ligada à própria porta local, porque o Network
/// framework não aceita ser servidor TLS em conexões de saída.
final class Server {
    struct Request { let name: String; let code: String; let answer: (Bool) -> Void }

    var hello: () -> [String: Any] = { [:] }
    var onControl: ([String: Any]) -> Void = { _ in }
    var onClient: (String?) -> Void = { _ in }
    var onRequest: (Request?) -> Void = { _ in }
    var onKeyFrame: () -> Void = {}
    var onCongested: () -> Void = {}
    var onError: (String) -> Void = { _ in }

    let queue = DispatchQueue(label: "fotograma.server", qos: .userInteractive)
    private var listener: NWListener?
    private var client: Client?
    private var bridge: Bridge?
    private var config: Data?
    private var me = ""
    private(set) var sentFrames = 0, sentBytes = 0, dropped = 0

    private final class Client {
        let connection: NWConnection
        var fingerprint = "", parser = Wire.Parser(), ready = false, waitingForKey = true
        /// Instantes de entrega à rede dos quadros ainda não enviados.
        var pending: [UInt64] = []
        init(_ c: NWConnection) { connection = c }
    }

    func start() {
        queue.async { [self] in
            do {
                let mine = try Identity.load()
                me = mine.fingerprint
                let tls = NWProtocolTLS.Options(), o = tls.securityProtocolOptions
                sec_protocol_options_set_local_identity(o, sec_identity_create(mine.identity)!)
                sec_protocol_options_set_min_tls_protocol_version(o, .TLSv13)
                sec_protocol_options_set_peer_authentication_required(o, true)
                // Qualquer certificado passa pelo TLS; quem pode ver a câmera é decidido em seguida, pela impressão digital.
                sec_protocol_options_set_verify_block(o, { _, _, done in done(true) }, queue)
                let tcp = NWProtocolTCP.Options()
                tcp.noDelay = true
                let p = NWParameters(tls: tls, tcp: tcp)
                p.allowLocalEndpointReuse = true
                let l = try NWListener(using: p, on: NWEndpoint.Port(rawValue: Wire.port)!)
                l.newConnectionHandler = { [weak self] c in self?.accept(c) }
                l.stateUpdateHandler = { [weak self] s in
                    guard let self, case .failed(let e) = s else { return }
                    self.onError("A porta \(Wire.port) não abriu: \(e.localizedDescription)")
                    self.listener = nil
                    self.queue.asyncAfter(deadline: .now() + 2) { self.start() }
                }
                l.start(queue: queue)
                listener = l
            } catch {
                onError(error.localizedDescription)
                queue.asyncAfter(deadline: .now() + 2) { [weak self] in self?.start() }
            }
        }
    }

    // MARK: Conexões

    private func accept(_ c: NWConnection) {
        let next = Client(c)
        c.stateUpdateHandler = { [weak self, weak next] state in
            guard let self, let next else { return }
            switch state {
            case .ready:
                next.fingerprint = Self.peer(c)
                self.send(next, Wire.preamble)
                self.receive(next)
            case .failed, .cancelled: self.gone(next)
            default: break
            }
        }
        c.start(queue: queue)
        // Quem conecta e não se apresenta não fica segurando a porta.
        queue.asyncAfter(deadline: .now() + 100) { if !next.ready { c.cancel() } }
    }

    private static func peer(_ c: NWConnection) -> String {
        guard let m = c.metadata(definition: NWProtocolTLS.definition) as? NWProtocolTLS.Metadata else { return "" }
        var first: Data?
        sec_protocol_metadata_access_peer_certificate_chain(m.securityProtocolMetadata) { cert in
            if first == nil { first = SecCertificateCopyData(sec_certificate_copy_ref(cert).takeRetainedValue()) as Data }
        }
        return first.map(Identity.fingerprint) ?? ""
    }

    private func receive(_ c: Client) {
        c.connection.receive(minimumIncompleteLength: 1, maximumLength: 64 * 1024) { [weak self, weak c] data, _, done, error in
            guard let self, let c else { return }
            if let data { c.parser.append(data) }
            do { while let m = try c.parser.next() { self.handle(c, m.kind, m.payload) } } catch { c.connection.cancel(); return }
            if done || error != nil { c.connection.cancel() } else { self.receive(c) }
        }
    }

    private func handle(_ c: Client, _ kind: UInt8, _ payload: Data) {
        func object() -> [String: Any] { (try? JSONSerialization.jsonObject(with: payload)) as? [String: Any] ?? [:] }
        switch Wire.Kind(rawValue: kind) {
        case .clientHello where !c.ready:
            introduce(c, String((object()["name"] as? String ?? "PC").prefix(64)))
        case .control where c.ready: onControl(object())
        case .ping where c.ready: send(c, Wire.message(.pong, payload, Wire.le(Clock.micros())))
        default: break
        }
    }

    private func introduce(_ c: Client, _ name: String) {
        guard !c.fingerprint.isEmpty else { c.connection.cancel(); return }
        if Identity.trusted.contains(c.fingerprint) { attach(c, name); return }
        let code = Identity.code(me, c.fingerprint)
        send(c, Wire.json(.pairing, ["code": code]))
        onRequest(Request(name: name, code: code) { [weak self, weak c] ok in
            guard let self else { return }
            self.queue.async {
                self.onRequest(nil)
                guard let c else { return }
                self.send(c, Wire.json(.pairResult, ["ok": ok]))
                if ok { Identity.trusted.insert(c.fingerprint); self.attach(c, name) }
                else { self.queue.asyncAfter(deadline: .now() + 0.5) { c.connection.cancel() } }
            }
        })
    }

    /// A conexão nova substitui a antiga: um PC que voltou não espera a morta expirar.
    private func attach(_ c: Client, _ name: String) {
        let old = client
        client = c
        c.ready = true
        old?.connection.cancel()
        send(c, Wire.json(.hello, hello()))
        if let config { send(c, config) }
        onClient(name)
        onKeyFrame()
    }

    private func gone(_ c: Client) {
        guard client === c else { return }
        client = nil
        onClient(nil)
    }

    private func send(_ c: Client, _ data: Data) { c.connection.send(content: data, completion: .contentProcessed { _ in }) }

    // MARK: Vídeo

    func setConfig(_ data: Data) {
        queue.async { [self] in
            config = data
            guard let c = client else { return }
            c.waitingForKey = true
            send(c, data)
        }
    }

    func announce(_ kind: Wire.Kind, _ object: [String: Any]) {
        queue.async { [self] in if let c = client { send(c, Wire.json(kind, object)) } }
    }

    func submit(key: Bool, ptsMicros: Int64, rotation: Int, _ unit: Data) {
        queue.async { [self] in
            guard let c = client else { return }
            if c.waitingForKey {
                guard key else { dropped += 1; return }
                c.waitingForKey = false
            }
            let now = DispatchTime.now().uptimeNanoseconds
            // Rede travada por mais de 300 ms: recomeçar de um quadro-chave é melhor que acumular atraso.
            if let oldest = c.pending.first, now - oldest > 300_000_000 {
                dropped += 1
                c.waitingForKey = true
                onKeyFrame()
                onCongested()
                return
            }
            c.pending.append(now)
            let message = Wire.frame(key: key, ptsMicros: ptsMicros, rotation: rotation, unit)
            c.connection.send(content: message, completion: .contentProcessed { [weak self, weak c] _ in
                guard let self, let c, !c.pending.isEmpty else { return }
                c.pending.removeFirst()
                self.sentFrames += 1
                self.sentBytes += message.count
            })
        }
    }

    // MARK: Chamada para o PC

    func dial(_ link: PcLink) {
        queue.async { [self] in
            guard client == nil, bridge == nil else { return }
            bridge = Bridge(link, queue) { [weak self] in self?.bridge = nil }
        }
    }

    func stop() { queue.sync { listener?.stateUpdateHandler = nil; listener?.cancel(); listener = nil; bridge?.close(); client?.connection.cancel(); client = nil } }

    func drop() { queue.async { [self] in bridge?.close(); client?.connection.cancel() } }

    /// Liga duas conexões TCP: PC ⇄ servidor TLS local. O conteúdo passa cifrado.
    private final class Bridge {
        private let ends: [NWConnection]
        private var done: (() -> Void)?

        init(_ link: PcLink, _ queue: DispatchQueue, _ done: @escaping () -> Void) {
            self.done = done
            let tcp = NWProtocolTCP.Options()
            tcp.noDelay = true
            tcp.connectionTimeout = 3
            let p = NWParameters(tls: nil, tcp: tcp)
            ends = [NWConnection(host: NWEndpoint.Host(link.host), port: NWEndpoint.Port(rawValue: link.port)!, using: p),
                    NWConnection(host: "127.0.0.1", port: NWEndpoint.Port(rawValue: Wire.port)!, using: p)]
            // A ponta local só abre depois que o PC atendeu.
            ends[0].stateUpdateHandler = { [self] s in
                if case .ready = s { ends[1].start(queue: queue) } else { check(s) }
            }
            ends[1].stateUpdateHandler = { [self] s in
                if case .ready = s { pump(ends[0], ends[1]); pump(ends[1], ends[0]) } else { check(s) }
            }
            ends[0].start(queue: queue)
        }

        private func check(_ s: NWConnection.State) {
            switch s { case .failed, .cancelled, .waiting: close(); default: break }
        }

        private func pump(_ from: NWConnection, _ to: NWConnection) {
            from.receive(minimumIncompleteLength: 1, maximumLength: 256 * 1024) { [self] data, _, end, error in
                guard error == nil, let data, !data.isEmpty else { close(); return }
                // Só lê mais depois de entregar: a rede lenta chega até o codificador.
                to.send(content: data, completion: .contentProcessed { [self] e in
                    if e != nil || end { close() } else { pump(from, to) }
                })
            }
        }

        func close() {
            guard let d = done else { return }
            done = nil
            ends.forEach { $0.stateUpdateHandler = nil; $0.cancel() }
            d()
        }
    }
}
