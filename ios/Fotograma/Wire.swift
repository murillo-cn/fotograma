import Foundation

/// Protocolo do Fotograma, lado do celular. Espelha `engine/src/proto.rs`:
/// `u8 tipo, u32 tamanho, conteúdo`, inteiros little-endian, dentro de TLS 1.3.
enum Wire {
    static let port: UInt16 = 47800
    static let pcPort: UInt16 = 47802
    static let maxMessage = 1 << 20 // o PC só envia mensagens pequenas

    enum Kind: UInt8 {
        case hello = 0x01, state = 0x02, control = 0x03, pairing = 0x04, clientHello = 0x05, pairResult = 0x06
        case config = 0x10, frame = 0x11, ping = 0x20, pong = 0x21
    }

    enum Transfer: UInt8 { case sdr = 0, hlg = 1, appleLog = 2 }

    static let preamble = Data([0x46, 0x47, 0x52, 0x4D, 2, 0, 0, 0]) // "FGRM", versão 2

    static func message(_ kind: Kind, _ parts: Data...) -> Data {
        var d = Data(capacity: 5 + parts.reduce(0) { $0 + $1.count })
        d.append(kind.rawValue)
        d.append(le(UInt32(parts.reduce(0) { $0 + $1.count })))
        parts.forEach { d.append($0) }
        return d
    }

    static func json(_ kind: Kind, _ object: [String: Any]) -> Data {
        message(kind, (try? JSONSerialization.data(withJSONObject: object)) ?? Data("{}".utf8))
    }

    static func config(hevc: Bool, width: Int, height: Int, fps: Int, transfer: Transfer) -> Data {
        var d = Data([hevc ? 2 : 1])
        for v in [width, height, fps] { d.append(le(UInt16(v))) }
        d.append(contentsOf: [transfer == .sdr ? 8 : 10, transfer.rawValue, transfer == .sdr ? 0 : 1, 0])
        return message(.config, d)
    }

    static func frame(key: Bool, ptsMicros: Int64, rotation: Int, _ accessUnit: Data) -> Data {
        var h = Data([key ? 1 : 0])
        h.append(le(ptsMicros))
        h.append(le(UInt16(rotation)))
        return message(.frame, h, accessUnit)
    }

    static func le<T: FixedWidthInteger>(_ v: T) -> Data { withUnsafeBytes(of: v.littleEndian) { Data($0) } }

    /// Junta bytes recebidos e devolve mensagens completas.
    struct Parser {
        private var buffer = Data()

        mutating func append(_ data: Data) { buffer.append(data) }

        /// `nil` quando falta conteúdo.
        mutating func next() throws -> (kind: UInt8, payload: Data)? {
            guard buffer.count >= 5 else { return nil }
            let b = [UInt8](buffer.prefix(5))
            let n = Int(b[1]) | Int(b[2]) << 8 | Int(b[3]) << 16 | Int(b[4]) << 24
            guard n <= Wire.maxMessage else { throw Failure("Mensagem grande demais") }
            guard buffer.count >= 5 + n else { return nil }
            let payload = Data(buffer.dropFirst(5).prefix(n))
            buffer = Data(buffer.dropFirst(5 + n))
            return (b[0], payload)
        }
    }

    /// Troca os tamanhos do formato da Apple (AVCC/HVCC, 4 bytes) por marcadores Annex B.
    static func annexB(_ avcc: Data, parameterSets: [Data] = []) -> Data {
        let start = Data([0, 0, 0, 1])
        var out = Data(capacity: avcc.count + parameterSets.reduce(0) { $0 + $1.count + 4 })
        for p in parameterSets { out.append(start); out.append(p) }
        var i = avcc.startIndex
        while avcc.distance(from: i, to: avcc.endIndex) > 4 {
            let n = avcc[i..<(i + 4)].reduce(0) { $0 << 8 | Int($1) }
            guard n > 0, i + 4 + n <= avcc.endIndex else { break }
            out.append(start)
            out.append(avcc[(i + 4)..<(i + 4 + n)])
            i += 4 + n
        }
        return out
    }
}

struct Failure: LocalizedError {
    let errorDescription: String?
    init(_ text: String) { errorDescription = text }
}

/// O computador a chamar, lido do QR: `fotograma://pair?h=…&p=47802&fp=…&t=…`
struct PcLink: Codable, Equatable {
    var host: String
    var port: UInt16
    var fingerprint: String
    var token: String?

    init?(_ text: String) {
        guard let u = URLComponents(string: text), u.scheme == "fotograma", u.host == "pair" else { return nil }
        func q(_ k: String) -> String? { u.queryItems?.first { $0.name == k }?.value }
        guard let h = q("h"), !h.isEmpty, let p = q("p").flatMap(UInt16.init), let f = q("fp")?.lowercased(),
              f.count == 64, f.allSatisfy({ "0123456789abcdef".contains($0) }) else { return nil }
        (host, port, fingerprint, token) = (h, p, f, q("t"))
    }
}
