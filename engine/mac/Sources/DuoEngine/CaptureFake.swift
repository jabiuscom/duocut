import AVFoundation
import CoreText

/// 시험용 가짜 장치: 화면 둘, 카메라 둘, 마이크 하나. 진짜 장치를 건드리지 않아서 맥이 허락을 묻지 않는다.
/// 맥의 시계에 맞춘 타이머로 장면(한 가지 색, 움직이는 막대, 장면 번호)과 소리(마이크는 440Hz, 컴퓨터 소리는 880Hz)를 만들어 진짜와 같은 길로 보낸다.
enum Fake {
    static let screen = "screen:fake", screens = [screen, "screen:fake-2"], cams = ["fake-cam-1", "fake-cam-2"], mic = "fake-mic"
    /// 둘째 카메라는 쓰기 시작하고 이만큼 뒤에야 첫 장면을 보낸다. 늦게 시작한 파일의 시각을 제대로 재는지 보려는 것이다.
    static let late = 0.5
    static var sources: [String: Any] {
        ["screens": [["id": screen, "name": "가짜 화면", "width": 1280, "height": 720], ["id": screens[1], "name": "가짜 화면 2", "width": 960, "height": 540]], "cameras": cams.enumerated().map { ["id": $1, "name": "가짜 카메라 \($0 + 1)"] }, "mics": [["id": mic, "name": "가짜 마이크"]]]
    }
    static func open(_ s: CaptureSession, screens picks: [[String: Any]], cameras: [String], mic m: String?, system: Bool, _ bad: (String, String, String, String) -> Void) {
        for pick in picks {
            let id = pick["id"] as? String ?? "", fps = Double(pick["fps"] as? Int ?? 30)
            if s.order.contains(id) { continue }
            guard let i = screens.firstIndex(of: id) else { bad(id, "screen", "missing", "연결되어 있지 않은 화면입니다"); continue }
            s.add(id, fps: fps, sparse: false)
            s.feeds.append(i == 0 ? FakeVideo(s, id, 1280, 720, fps, [0.10, 0.25, 0.45], 0) : FakeVideo(s, id, 960, 540, fps, [0.35, 0.30, 0.10], 0))
        }
        for id in cameras {
            guard let i = cams.firstIndex(of: id) else { bad(id, "camera", "missing", "연결되어 있지 않은 카메라입니다"); continue }
            s.add(id, fps: 30, sparse: false)
            s.feeds.append(FakeVideo(s, id, 640, 360, 30, i == 0 ? [0.45, 0.20, 0.15] : [0.15, 0.40, 0.20], i == 1 ? late : 0))
        }
        if let m { if m == mic { s.mic = true; s.feeds.append(FakeTone(s, 0, 440, 1)) } else { bad(m, "mic", "missing", "연결되어 있지 않은 마이크입니다") } }
        if system { s.system = true; s.feeds.append(FakeTone(s, 1, 880, 2)) }
    }
}

private final class FakeVideo: Feed {
    private let timer: DispatchSourceTimer
    private var n = 0, quiet = CMTime.invalid
    private let late: Double
    init(_ owner: CaptureSession, _ id: String, _ w: Int, _ h: Int, _ fps: Double, _ color: [CGFloat], _ late: Double) {
        self.late = late
        timer = DispatchSource.makeTimerSource(flags: .strict, queue: owner.work)
        timer.schedule(deadline: .now(), repeating: 1 / fps, leeway: .milliseconds(1))
        let font = CTFontCreateWithName("Menlo-Bold" as CFString, CGFloat(h) / 5, nil)
        timer.setEventHandler { [weak owner, weak self] in
            guard let owner, let self else { return }
            let at = Capture.clock()
            if self.quiet.isValid && at < self.quiet { return }
            self.n += 1
            var px: CVPixelBuffer?
            CVPixelBufferCreate(kCFAllocatorDefault, w, h, kCVPixelFormatType_32BGRA, [kCVPixelBufferIOSurfacePropertiesKey: [:]] as CFDictionary, &px)
            guard let px else { return }
            CVPixelBufferLockBaseAddress(px, [])
            if let g = CGContext(data: CVPixelBufferGetBaseAddress(px), width: w, height: h, bitsPerComponent: 8, bytesPerRow: CVPixelBufferGetBytesPerRow(px), space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue) {
                g.setFillColor(red: color[0], green: color[1], blue: color[2], alpha: 1); g.fill(CGRect(x: 0, y: 0, width: w, height: h))
                // 막대의 자리는 맥의 시계를 따른다(4초에 한 번 지나간다). 같은 시각의 장면이면 어느 가짜 장치에서나 같은 자리다.
                g.setFillColor(red: 1, green: 1, blue: 1, alpha: 1); g.fill(CGRect(x: CGFloat(at.seconds.truncatingRemainder(dividingBy: 4) / 4) * CGFloat(w - w / 20), y: 0, width: CGFloat(w / 20), height: CGFloat(h) / 4))
                let line = CTLineCreateWithAttributedString(NSAttributedString(string: "\(self.n)", attributes: [NSAttributedString.Key(kCTFontAttributeName as String): font, NSAttributedString.Key(kCTForegroundColorAttributeName as String): CGColor(red: 1, green: 1, blue: 1, alpha: 1)]))
                g.textPosition = CGPoint(x: CGFloat(w) / 10, y: CGFloat(h) / 2); CTLineDraw(line, g)
            }
            CVPixelBufferUnlockBaseAddress(px, [])
            if let sb = Capture.sample(px, at: at, fps: fps) { owner.picture(id, sb) }
        }
        timer.resume()
    }
    func began(_ at: CMTime) { if late > 0 { quiet = at + CMTime(seconds: late, preferredTimescale: 600_000) } }
    func stop() { timer.cancel() }
}

/// 끊기지 않는 한 음(크기만 바뀐다). 표본의 수로 시각을 적으므로 틈이 없다.
private final class FakeTone: Feed {
    private let timer: DispatchSourceTimer
    private var sent: Int64 = 0
    init(_ owner: CaptureSession, _ track: Int, _ hz: Double, _ channels: Int) {
        timer = DispatchSource.makeTimerSource(queue: owner.work)
        timer.schedule(deadline: .now(), repeating: 0.02, leeway: .milliseconds(2))
        let zero = Capture.clock().convertScale(48000, method: .default)
        var a = AudioStreamBasicDescription(mSampleRate: 48000, mFormatID: kAudioFormatLinearPCM, mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked, mBytesPerPacket: UInt32(4 * channels), mFramesPerPacket: 1, mBytesPerFrame: UInt32(4 * channels), mChannelsPerFrame: UInt32(channels), mBitsPerChannel: 32, mReserved: 0)
        var format: CMAudioFormatDescription?
        CMAudioFormatDescriptionCreate(allocator: kCFAllocatorDefault, asbd: &a, layoutSize: 0, layout: nil, magicCookieSize: 0, magicCookie: nil, extensions: nil, formatDescriptionOut: &format)
        timer.setEventHandler { [weak owner, weak self] in
            guard let owner, let self, let format else { return }
            let want = Capture.clock().convertScale(48000, method: .default).value - zero.value, n = Int(want - self.sent)
            guard n > 0 else { return }
            var v = [Float](repeating: 0, count: n * channels)
            // 0.12초마다 크기가 불규칙하게 바뀐다(말소리처럼). 소리로 싱크를 맞추는 길도 이 소리로 시험한다.
            for i in 0..<n { let k = self.sent + Int64(i), loud = ((k / 5760) &* 2654435761) >> 7 & 1 == 1; let x = Float(sin(2 * Double.pi * hz * Double(k) / 48000) * (loud ? 0.25 : 0.02)); for c in 0..<channels { v[i * channels + c] = x } }
            var bb: CMBlockBuffer?, sb: CMSampleBuffer?
            let len = v.count * 4
            guard CMBlockBufferCreateWithMemoryBlock(allocator: kCFAllocatorDefault, memoryBlock: nil, blockLength: len, blockAllocator: kCFAllocatorDefault, customBlockSource: nil, offsetToData: 0, dataLength: len, flags: kCMBlockBufferAssureMemoryNowFlag, blockBufferOut: &bb) == noErr, let bb else { return }
            CMBlockBufferReplaceDataBytes(with: v, blockBuffer: bb, offsetIntoDestination: 0, dataLength: len)
            CMAudioSampleBufferCreateReadyWithPacketDescriptions(allocator: kCFAllocatorDefault, dataBuffer: bb, formatDescription: format, sampleCount: n, presentationTimeStamp: CMTime(value: zero.value + self.sent, timescale: 48000), packetDescriptions: nil, sampleBufferOut: &sb)
            self.sent += Int64(n)
            if let sb { owner.sound(track, sb) }
        }
        timer.resume()
    }
    func stop() { timer.cancel() }
}
