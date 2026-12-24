import Security
import XCTest
@testable import Fotograma

final class WireTests: XCTestCase {
    func testFrameLayoutMatchesThePc() {
        let d = [UInt8](Wire.frame(key: true, ptsMicros: 0x0102, rotation: 90, Data([9])))
        XCTAssertEqual(d, [0x11, 12, 0, 0, 0, 1, 2, 1, 0, 0, 0, 0, 0, 0, 90, 0, 9])
        let c = [UInt8](Wire.config(hevc: true, width: 1920, height: 1080, fps: 30, transfer: .appleLog))
        XCTAssertEqual(c, [0x10, 11, 0, 0, 0, 2, 0x80, 7, 0x38, 4, 30, 0, 10, 2, 1, 0])
    }

    func testParserWaitsForWholeMessages() throws {
        var p = Wire.Parser()
        let m = Wire.message(.control, Data("{}".utf8))
        p.append(m.prefix(4)); XCTAssertNil(try p.next())
        p.append(m.dropFirst(4) + m)
        XCTAssertEqual(try p.next()?.payload, Data("{}".utf8)); XCTAssertEqual(try p.next()?.kind, 3); XCTAssertNil(try p.next())
        p.append(Data([3, 255, 255, 255, 127])); XCTAssertThrowsError(try p.next())
    }

    func testAnnexB() {
        XCTAssertEqual([UInt8](Wire.annexB(Data([0, 0, 0, 2, 7, 8, 0, 0, 0, 1, 9]), parameterSets: [Data([5])])), [0, 0, 0, 1, 5, 0, 0, 0, 1, 7, 8, 0, 0, 0, 1, 9])
    }

    func testLinkNeedsAWholeFingerprint() {
        let fp = String(repeating: "ab", count: 32)
        XCTAssertEqual(PcLink("fotograma://pair?h=192.168.0.2&p=47802&fp=\(fp)&t=x")?.port, 47802)
        XCTAssertNil(PcLink("fotograma://pair?h=192.168.0.2&p=47802&fp=ab&t=x"))
        XCTAssertNil(PcLink("https://pair?h=1&p=47802&fp=\(fp)"))
    }

    func testMergeIgnoresWrongTypes() {
        let s = Settings().merging(["iso": 800, "fps": "sessenta", "nada": 1, "torch": true])
        XCTAssertEqual(s.iso, 800); XCTAssertEqual(s.fps, 30); XCTAssertTrue(s.torch)
    }

    func testCertificateIsAcceptedBySecurity() throws {
        let key = try XCTUnwrap(SecKeyCreateRandomKey([kSecAttrKeyType: kSecAttrKeyTypeECSECPrimeRandom, kSecAttrKeySizeInBits: 256] as CFDictionary, nil))
        let point = SecKeyCopyExternalRepresentation(SecKeyCopyPublicKey(key)!, nil)! as Data
        let der = Identity.certificate(point: point, name: "Teste") { SecKeyCreateSignature(key, .ecdsaSignatureMessageX962SHA256, $0 as CFData, nil)! as Data }
        let cert = try XCTUnwrap(SecCertificateCreateWithData(nil, der as CFData))
        XCTAssertEqual(SecKeyCopyExternalRepresentation(SecCertificateCopyKey(cert)!, nil)! as Data, point)
    }
}
