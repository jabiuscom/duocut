import AVFoundation
import CoreImage

enum Blank {
    static let length = 600.0
    /// 앱 자료 폴더. 앱이 켜질 때 정해 준다(Bridge의 "home"). 정해 주지 않으면 운영체제가 앱 자료를 두는 곳의 DuoCutRust 폴더.
    static var home: URL { get { lock.withLock { folder } } set { lock.withLock { folder = newValue } } }
    nonisolated(unsafe) private static var folder = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("DuoCutRust")
    private static let lock = NSLock()
    /// 빈 화면 파일이면 그 색("#RRGGBB"). blank 폴더의 "빈 화면 RRGGBB"라는 이름만 보고 안다(Rust의 blank_hex와 같은 규칙).
    /// 예전 버전은 다른 곳에 만들었으므로 어디의 blank 폴더인지는 따지지 않는다. 한글을 풀어 쓴 이름(NFD)도 Swift가 같은 글자로 본다.
    static func hex(_ path: String) -> String? {
        let p = path as NSString, name = "빈 화면 ", stem = (p.lastPathComponent as NSString).deletingPathExtension
        guard (p.deletingLastPathComponent as NSString).lastPathComponent == "blank", stem.hasPrefix(name) else { return nil }
        let color = "#" + stem.dropFirst(name.count)
        return valid(color) ? color : nil
    }
    /// 색만 알면 다시 만들 수 있는 파일이다. 예전 폴더가 지워졌어도 편집이 열리게, 없으면 지금 폴더에 만들어 그것을 쓴다.
    static func file(_ path: String) async throws -> String {
        guard let color = hex(path), !FileManager.default.fileExists(atPath: path) else { return path }
        return try await make(color)
    }
    /// 만든 그래픽과 같은 색으로 보이도록 영상의 색 공간에서 읽는다.
    static func color(_ hex: String, _ space: CGColorSpace) -> CIColor? {
        guard valid(hex), let v = UInt32(hex.dropFirst(), radix: 16) else { return nil }
        return CIColor(red: CGFloat(v >> 16 & 255) / 255, green: CGFloat(v >> 8 & 255) / 255, blue: CGFloat(v & 255) / 255, colorSpace: space)
    }
    static func valid(_ color: String) -> Bool { color.range(of: "^#[0-9a-fA-F]{6}\\z", options: .regularExpression) != nil }

    @discardableResult
    static func make(_ color: String) async throws -> String {
        guard valid(color) else { throw DuoError("색은 #RRGGBB로 적어 주세요") }
        let dir = home.appendingPathComponent("blank"), to = dir.appendingPathComponent("빈 화면 \(color.dropFirst()).mp4").path
        if FileManager.default.fileExists(atPath: to) { return to }
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let tmp = dir.appendingPathComponent(UUID().uuidString + ".mp4")
        defer { try? FileManager.default.removeItem(at: tmp) }   // 만들다 만 파일을 남기지 않는다
        let w = try AVAssetWriter(outputURL: tmp, fileType: .mp4)
        let side = 64, fps: Int32 = 1
        let input = AVAssetWriterInput(mediaType: .video, outputSettings: [AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: side, AVVideoHeightKey: side,
            AVVideoCompressionPropertiesKey: [AVVideoMaxKeyFrameIntervalKey: 10, AVVideoAllowFrameReorderingKey: false],
            AVVideoColorPropertiesKey: [AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2, AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2, AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2]])
        let adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA])
        w.add(input)
        guard w.startWriting() else { throw DuoError("빈 화면을 만들지 못했습니다") }
        w.startSession(atSourceTime: .zero)
        var buf: CVPixelBuffer?
        CVPixelBufferCreate(nil, side, side, kCVPixelFormatType_32BGRA, nil, &buf)
        guard let buf else { throw DuoError("빈 화면을 만들지 못했습니다") }
        let v = UInt32(color.dropFirst(), radix: 16) ?? 0
        CVPixelBufferLockBaseAddress(buf, [])
        let base = CVPixelBufferGetBaseAddress(buf)!, row = CVPixelBufferGetBytesPerRow(buf)
        for y in 0..<side { let p = (base + y * row).assumingMemoryBound(to: UInt32.self); for x in 0..<side { p[x] = 0xFF00_0000 | v } }
        CVPixelBufferUnlockBaseAddress(buf, [])
        for i in 0..<Int(length) * Int(fps) {
            while !input.isReadyForMoreMediaData { guard w.status == .writing else { break }; try await Task.sleep(nanoseconds: 1_000_000) }
            guard adaptor.append(buf, withPresentationTime: CMTime(value: CMTimeValue(i), timescale: fps)) else { throw DuoError("빈 화면을 만들지 못했습니다") }
        }
        input.markAsFinished()
        w.endSession(atSourceTime: CMTime(seconds: length, preferredTimescale: 600))
        await w.finishWriting()
        guard w.status == .completed else { throw DuoError("빈 화면을 만들지 못했습니다: \(w.error?.localizedDescription ?? "")") }
        // 같은 색을 동시에 만들었으면 먼저 놓인 것을 쓴다.
        if (try? FileManager.default.moveItem(at: tmp, to: URL(fileURLWithPath: to))) == nil, !FileManager.default.fileExists(atPath: to) { throw DuoError("빈 화면을 만들지 못했습니다") }
        return to
    }
}

extension Project {
    static let prefix = "project-"
    var standalone: Bool { screenPath.hasPrefix(Self.prefix) }
}
