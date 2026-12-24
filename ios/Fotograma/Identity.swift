import CryptoKit
import Foundation
import Security

/// Certificado TLS deste iPhone e os computadores autorizados.
///
/// O iOS não cria certificados X.509; o autoassinado é montado aqui em DER e
/// assinado por uma chave P-256 que fica nas Chaves do aparelho.
enum Identity {
    private static let label = "app.fotograma.identity"
    private static let lock = NSLock()

    static func load() throws -> (identity: SecIdentity, fingerprint: String) {
        // Duas criações ao mesmo tempo apagariam o certificado uma da outra.
        lock.lock(); defer { lock.unlock() }
        if let found = find() { return found }
        try create()
        guard let made = find() else { throw Failure("As Chaves do iOS não devolveram o certificado") }
        return made
    }

    static func fingerprint(_ der: Data) -> String { SHA256.hash(data: der).map { String(format: "%02x", $0) }.joined() }

    /// Seis dígitos mostrados nas duas telas; mesma conta de `engine/src/identity.rs`.
    static func code(_ a: String, _ b: String) -> String {
        let d = Array(SHA256.hash(data: Data([a, b].sorted().joined(separator: ":").utf8)))
        return String(format: "%06d", (Int(d[0]) << 16 | Int(d[1]) << 8 | Int(d[2])) % 1_000_000)
    }

    static var trusted: Set<String> {
        get { Set(UserDefaults.standard.stringArray(forKey: "trusted") ?? []) }
        set { UserDefaults.standard.set(Array(newValue), forKey: "trusted") }
    }

    private static func find() -> (SecIdentity, String)? {
        let query: [CFString: Any] = [kSecClass: kSecClassIdentity, kSecAttrLabel: label, kSecReturnRef: true]
        var item: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &item) == errSecSuccess, let item else { return nil }
        let identity = item as! SecIdentity // o tipo é garantido por kSecClassIdentity
        var cert: SecCertificate?
        guard SecIdentityCopyCertificate(identity, &cert) == errSecSuccess, let cert else { return nil }
        return (identity, fingerprint(SecCertificateCopyData(cert) as Data))
    }

    private static func create() throws {
        for kind in [kSecClassCertificate, kSecClassKey] { SecItemDelete([kSecClass: kind, kSecAttrLabel: label] as CFDictionary) }
        var error: Unmanaged<CFError>?
        let attributes: [CFString: Any] = [
            kSecAttrKeyType: kSecAttrKeyTypeECSECPrimeRandom, kSecAttrKeySizeInBits: 256,
            kSecPrivateKeyAttrs: [kSecAttrIsPermanent: true, kSecAttrLabel: label, kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly] as [CFString: Any],
        ]
        guard let key = SecKeyCreateRandomKey(attributes as CFDictionary, &error), let pub = SecKeyCopyPublicKey(key),
              let point = SecKeyCopyExternalRepresentation(pub, &error) as Data? else {
            throw error?.takeRetainedValue() as Error? ?? Failure("Não foi possível criar a chave")
        }
        let der = try certificate(point: point, name: "Fotograma iPhone") { tbs in
            guard let s = SecKeyCreateSignature(key, .ecdsaSignatureMessageX962SHA256, tbs as CFData, &error) as Data? else {
                throw error?.takeRetainedValue() as Error? ?? Failure("Não foi possível assinar o certificado")
            }
            return s
        }
        guard let cert = SecCertificateCreateWithData(nil, der as CFData) else { throw Failure("Certificado inválido") }
        let status = SecItemAdd([kSecClass: kSecClassCertificate, kSecValueRef: cert, kSecAttrLabel: label] as CFDictionary, nil)
        guard status == errSecSuccess else { throw Failure("As Chaves recusaram o certificado (\(status))") }
    }

    // MARK: DER

    static func certificate(point: Data, name: String, now: Date = Date(), sign: (Data) throws -> Data) rethrows -> Data {
        func tlv(_ tag: UInt8, _ parts: Data...) -> Data {
            let body = parts.reduce(Data(), +)
            var d = Data([tag])
            if body.count < 128 { d.append(UInt8(body.count)) }
            else if body.count < 256 { d.append(contentsOf: [0x81, UInt8(body.count)]) }
            else { d.append(contentsOf: [0x82, UInt8(body.count >> 8), UInt8(body.count & 0xFF)]) }
            return d + body
        }
        func oid(_ bytes: UInt8...) -> Data { tlv(0x06, Data(bytes)) }
        let format = DateFormatter()
        format.locale = Locale(identifier: "en_US_POSIX"); format.timeZone = TimeZone(identifier: "UTC"); format.dateFormat = "yyyyMMddHHmmss'Z'"
        // RFC 5280: UTCTime até 2049, GeneralizedTime depois.
        func time(_ d: Date) -> Data {
            let s = format.string(from: d)
            return s < "2050" ? tlv(0x17, Data(s.dropFirst(2).utf8)) : tlv(0x18, Data(s.utf8))
        }
        let ecdsaSha256 = tlv(0x30, oid(0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x04, 0x03, 0x02))
        let subject = tlv(0x30, tlv(0x31, tlv(0x30, oid(0x55, 0x04, 0x03), tlv(0x0C, Data(name.utf8)))))
        let serial = Data([0x01]) + Data(SHA256.hash(data: point)).prefix(15)
        let tbs = tlv(0x30,
            tlv(0xA0, tlv(0x02, Data([2]))), // v3
            tlv(0x02, serial), ecdsaSha256, subject,
            tlv(0x30, time(now.addingTimeInterval(-86_400)), time(now.addingTimeInterval(30 * 365 * 86_400))),
            subject,
            tlv(0x30, tlv(0x30, oid(0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x02, 0x01), oid(0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x03, 0x01, 0x07)), tlv(0x03, Data([0]) + point)))
        return tlv(0x30, tbs, ecdsaSha256, tlv(0x03, Data([0]) + (try sign(tbs))))
    }
}
