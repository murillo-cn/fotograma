import Network
import XCTest
@testable import Fotograma

/// O servidor de verdade, com um "PC" de teste do outro lado, em TLS 1.3 com certificado mútuo.
final class ServerTests: XCTestCase {
    /// Um só servidor: a porta leva um instante para ser liberada entre testes.
    private static let shared = Server()
    private var server: Server { Self.shared }

    override class func setUp() { shared.start() }
    override class func tearDown() { shared.stop() }

    override func setUp() {
        Identity.trusted = []
        server.hello = { ["device": "Teste", "lenses": []] }
        server.onError = { XCTFail($0) }
        (server.onRequest, server.onClient, server.onControl) = ({ _ in }, { _ in }, { _ in })
    }

    func testIdentityIsStable() throws {
        XCTAssertEqual(try Identity.load().fingerprint, try Identity.load().fingerprint)
    }

    func testPairsStreamsAndRemembersThePc() throws {
        let asked = expectation(description: "pede autorização")
        server.onRequest = { r in
            guard let r else { return }
            XCTAssertEqual(r.name, "PC de teste"); XCTAssertEqual(r.code.count, 6)
            asked.fulfill(); r.answer(true)
        }
        let controlled = expectation(description: "controle")
        server.onControl = { c in if (c["set"] as? [String: Any])?["iso"] as? Int == 400 { controlled.fulfill() } }
        server.setConfig(Wire.config(hevc: true, width: 1920, height: 1080, fps: 30, transfer: .sdr))
        let pc = try Pc(port: Wire.port)
        XCTAssertEqual(try pc.next().kind, Wire.Kind.pairing.rawValue)
        XCTAssertEqual(try pc.next().kind, Wire.Kind.pairResult.rawValue)
        XCTAssertEqual(try pc.next().kind, Wire.Kind.hello.rawValue)
        XCTAssertEqual(try pc.next().kind, Wire.Kind.config.rawValue)
        pc.send(Wire.json(.control, ["set": ["iso": 400]]))
        pc.send(Wire.message(.ping, Data(count: 8)))
        XCTAssertEqual(try pc.next().payload.count, 16)
        // Antes do primeiro quadro-chave nada é enviado.
        server.submit(key: false, ptsMicros: 1, rotation: 0, Data([1]))
        server.submit(key: true, ptsMicros: 2, rotation: 90, Data(repeating: 7, count: 300_000))
        let frame = try pc.next()
        XCTAssertEqual(frame.kind, Wire.Kind.frame.rawValue); XCTAssertEqual(frame.payload.count, 300_011)
        wait(for: [asked, controlled], timeout: 5)
        pc.close()

        server.onRequest = { if $0 != nil { XCTFail("PC conhecido não pede de novo") } }
        let again = try Pc(port: Wire.port)
        XCTAssertEqual(try again.next().kind, Wire.Kind.hello.rawValue)
        again.close()
    }

    /// O caminho do QR: o celular chama, mas continua sendo o servidor TLS.
    func testDialsThePc() throws {
        let mine = try Identity.load()
        Identity.trusted = [mine.fingerprint]
        let connected = expectation(description: "PC conectado")
        connected.assertForOverFulfill = false
        server.onClient = { if $0 != nil { connected.fulfill() } }
        let relay = try Relay()
        let link = try XCTUnwrap(PcLink("fotograma://pair?h=127.0.0.1&p=\(relay.port)&fp=\(mine.fingerprint)&t=x"))
        server.dial(link)
        let pc = try Pc(port: relay.port)
        XCTAssertEqual(try pc.next().kind, Wire.Kind.hello.rawValue)
        wait(for: [connected], timeout: 5)
        pc.close()
    }
}

/// Cliente TLS que se apresenta como o PC. Usa a identidade do próprio aparelho como certificado.
private final class Pc {
    private let connection: NWConnection
    private let queue = DispatchQueue(label: "pc")
    private var parser = Wire.Parser(), messages: [(kind: UInt8, payload: Data)] = [], skipped = 0
    private let arrived = DispatchSemaphore(value: 0)

    init(port: UInt16) throws {
        let tls = NWProtocolTLS.Options(), o = tls.securityProtocolOptions
        sec_protocol_options_set_local_identity(o, sec_identity_create(try Identity.load().identity)!)
        sec_protocol_options_set_min_tls_protocol_version(o, .TLSv13)
        sec_protocol_options_set_verify_block(o, { _, _, done in done(true) }, queue)
        connection = NWConnection(host: "127.0.0.1", port: NWEndpoint.Port(rawValue: port)!, using: NWParameters(tls: tls, tcp: NWProtocolTCP.Options()))
        connection.start(queue: queue)
        receive()
        send(Wire.json(.clientHello, ["name": "PC de teste"]))
    }

    private func receive() {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 1 << 20) { [weak self] data, _, end, error in
            guard let self else { return }
            if var d = data {
                let n = min(d.count, 8 - self.skipped) // preâmbulo
                self.skipped += n; d = Data(d.dropFirst(n)); self.parser.append(d)
                while let m = try? self.parser.next() { self.messages.append(m); self.arrived.signal() }
            }
            if !end, error == nil { self.receive() }
        }
    }

    func next() throws -> (kind: UInt8, payload: Data) {
        guard arrived.wait(timeout: .now() + 10) == .success else { throw Failure("O celular não respondeu") }
        return queue.sync { messages.removeFirst() }
    }

    func send(_ d: Data) { connection.send(content: d, completion: .contentProcessed { _ in }) }
    func close() { connection.cancel() }
}

/// Junta as duas primeiras conexões que recebe: o celular que chama e o PC.
private final class Relay {
    let port: UInt16
    private let listener: NWListener
    private let queue = DispatchQueue(label: "relay")
    private var first: NWConnection?, second: NWConnection?

    init() throws {
        listener = try NWListener(using: .tcp, on: 47955)
        port = 47955
        let ready = DispatchSemaphore(value: 0)
        listener.stateUpdateHandler = { if case .ready = $0 { ready.signal() } }
        listener.newConnectionHandler = { [unowned self] c in
            c.start(queue: queue)
            guard let a = first else { first = c; return }
            second = c; pump(a, c); pump(c, a)
        }
        listener.start(queue: queue)
        guard ready.wait(timeout: .now() + 5) == .success else { throw Failure("relay") }
    }

    private func pump(_ from: NWConnection, _ to: NWConnection) {
        from.receive(minimumIncompleteLength: 1, maximumLength: 65536) { [weak self] d, _, end, e in
            guard let d, e == nil else { to.cancel(); return }
            to.send(content: d, completion: .contentProcessed { _ in if !end { self?.pump(from, to) } })
        }
    }
}
