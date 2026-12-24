import CoreMedia
import Foundation
import VideoToolbox

enum Clock {
    /// Relógio do aparelho em µs, o mesmo dos carimbos da câmera.
    static func micros(_ t: CMTime = CMClockGetTime(CMClockGetHostTimeClock())) -> Int64 {
        CMTimeConvertScale(t, timescale: 1_000_000, method: .default).value
    }
}

/// H.264 ou HEVC (8 ou 10 bits) no codificador de hardware, sem quadros B.
final class Encoder {
    private var session: VTCompressionSession?
    private let hevc: Bool
    private let onFrame: (Bool, Int64, Data) -> Void
    private let lock = NSLock()
    private var wantsKey = true

    static func supports(hevc: Bool) -> Bool { !hevc || VTIsHardwareDecodeSupported(kCMVideoCodecType_HEVC) }

    init(hevc: Bool, width: Int, height: Int, fps: Int, transfer: Wire.Transfer, mbps: Double, onFrame: @escaping (Bool, Int64, Data) -> Void) throws {
        self.hevc = hevc
        self.onFrame = onFrame
        let status = VTCompressionSessionCreate(allocator: nil, width: Int32(width), height: Int32(height),
            codecType: hevc ? kCMVideoCodecType_HEVC : kCMVideoCodecType_H264, encoderSpecification: nil, imageBufferAttributes: nil,
            compressedDataAllocator: nil, outputCallback: nil, refcon: nil, compressionSessionOut: &session)
        guard status == noErr, let s = session else { throw Failure("O codificador recusou \(width)×\(height) (\(status))") }
        func set(_ k: CFString, _ v: Any) { VTSessionSetProperty(s, key: k, value: v as CFTypeRef) }
        set(kVTCompressionPropertyKey_RealTime, true)
        set(kVTCompressionPropertyKey_AllowFrameReordering, false)
        set(kVTCompressionPropertyKey_PrioritizeEncodingSpeedOverQuality, true)
        set(kVTCompressionPropertyKey_ExpectedFrameRate, fps)
        set(kVTCompressionPropertyKey_MaxKeyFrameInterval, fps * 2)
        set(kVTCompressionPropertyKey_ProfileLevel, transfer != .sdr ? kVTProfileLevel_HEVC_Main10_AutoLevel : hevc ? kVTProfileLevel_HEVC_Main_AutoLevel : kVTProfileLevel_H264_High_AutoLevel)
        let wide = transfer != .sdr
        set(kVTCompressionPropertyKey_ColorPrimaries, wide ? kCMFormatDescriptionColorPrimaries_ITU_R_2020 : kCMFormatDescriptionColorPrimaries_ITU_R_709_2)
        set(kVTCompressionPropertyKey_YCbCrMatrix, wide ? kCMFormatDescriptionYCbCrMatrix_ITU_R_2020 : kCMFormatDescriptionYCbCrMatrix_ITU_R_709_2)
        // O Apple Log não tem código próprio no fluxo; o PC é avisado pelo CONFIG.
        if transfer == .hlg { set(kVTCompressionPropertyKey_TransferFunction, kCMFormatDescriptionTransferFunction_ITU_R_2100_HLG) }
        if transfer == .sdr { set(kVTCompressionPropertyKey_TransferFunction, kCMFormatDescriptionTransferFunction_ITU_R_709_2) }
        setBitrate(mbps)
        VTCompressionSessionPrepareToEncodeFrames(s)
    }

    func setBitrate(_ mbps: Double) {
        guard let s = session else { return }
        VTSessionSetProperty(s, key: kVTCompressionPropertyKey_AverageBitRate, value: Int(mbps * 1e6) as CFNumber)
        // Teto por segundo, para um quadro difícil não travar o Wi-Fi.
        VTSessionSetProperty(s, key: kVTCompressionPropertyKey_DataRateLimits, value: [Int(mbps * 1e6 / 8 * 1.5), 1] as CFArray)
    }

    func requestKeyFrame() { lock.lock(); wantsKey = true; lock.unlock() }

    func encode(_ image: CVImageBuffer, _ pts: CMTime) {
        guard let s = session else { return }
        lock.lock(); let key = wantsKey; wantsKey = false; lock.unlock()
        let options = key ? [kVTEncodeFrameOptionKey_ForceKeyFrame: true] as CFDictionary : nil
        VTCompressionSessionEncodeFrame(s, imageBuffer: image, presentationTimeStamp: pts, duration: .invalid, frameProperties: options, infoFlagsOut: nil) { [weak self] status, _, sample in
            guard let self, status == noErr, let sample, CMSampleBufferDataIsReady(sample) else { return }
            self.output(sample)
        }
    }

    private func output(_ sample: CMSampleBuffer) {
        guard let block = CMSampleBufferGetDataBuffer(sample) else { return }
        var data = Data(count: CMBlockBufferGetDataLength(block))
        let copied = data.withUnsafeMutableBytes { CMBlockBufferCopyDataBytes(block, atOffset: 0, dataLength: $0.count, destination: $0.baseAddress!) }
        guard copied == noErr else { return }
        let info = (CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false) as? [[CFString: Any]])?.first
        let key = !(info?[kCMSampleAttachmentKey_NotSync] as? Bool ?? false)
        let sets = key ? CMSampleBufferGetFormatDescription(sample).map(parameterSets) ?? [] : []
        onFrame(key, Clock.micros(CMSampleBufferGetPresentationTimeStamp(sample)), Wire.annexB(data, parameterSets: sets))
    }

    private func parameterSets(_ f: CMFormatDescription) -> [Data] {
        var sets: [Data] = [], count = 1, i = 0
        while i < count {
            var p: UnsafePointer<UInt8>?, n = 0
            let status = hevc
                ? CMVideoFormatDescriptionGetHEVCParameterSetAtIndex(f, parameterSetIndex: i, parameterSetPointerOut: &p, parameterSetSizeOut: &n, parameterSetCountOut: &count, nalUnitHeaderLengthOut: nil)
                : CMVideoFormatDescriptionGetH264ParameterSetAtIndex(f, parameterSetIndex: i, parameterSetPointerOut: &p, parameterSetSizeOut: &n, parameterSetCountOut: &count, nalUnitHeaderLengthOut: nil)
            guard status == noErr, let p else { break }
            sets.append(Data(bytes: p, count: n))
            i += 1
        }
        return sets
    }

    func stop() {
        guard let s = session else { return }
        session = nil
        VTCompressionSessionCompleteFrames(s, untilPresentationTimeStamp: .invalid)
        VTCompressionSessionInvalidate(s)
    }
}
