import AppKit
import AVFoundation
import CoreImage
import ScreenCaptureKit

/// 앱 안에서 바로 촬영하기: 화면 여러 개, 카메라 여러 대, 마이크, 컴퓨터 소리를 받아 파일마다 따로 쓴다.
/// 모든 장면과 소리의 시각은 맥의 시계 하나(host clock)로 적는다. 그래서 파일들이 서로 얼마나 늦게 시작했는지를 소리로 견주지 않고도 정확히 안다.
/// DUOCUT_CAPTURE=fake면 진짜 장치 대신 만든 장면과 소리(CaptureFake.swift)를 쓴다. 쓰기와 미리보기는 같은 길을 지난다. 시험은 이것만 쓴다(허락을 묻지 않는다).
enum Capture {
    static var fake: Bool { ProcessInfo.processInfo.environment["DUOCUT_CAPTURE"] == "fake" }
    private static let lock = NSLock()
    nonisolated(unsafe) private static var session: CaptureSession?
    static var now: CaptureSession? { lock.withLock { session } }
    static let ci = CIContext(options: [.cacheIntermediates: false])
    static func clock() -> CMTime { CMClockGetTime(CMClockGetHostTimeClock()) }

    static let noCamera = "카메라를 쓰도록 허락되지 않았습니다. 시스템 설정 > 개인정보 보호 및 보안 > 카메라에서 DuoCut을 켜 주세요"
    static let noMic = "마이크를 쓰도록 허락되지 않았습니다. 시스템 설정 > 개인정보 보호 및 보안 > 마이크에서 DuoCut을 켜 주세요"
    static let noScreen = "화면을 녹화하도록 허락되지 않았습니다. 시스템 설정 > 개인정보 보호 및 보안 > 화면 및 시스템 오디오 녹음에서 DuoCut을 켠 뒤 앱을 다시 열어 주세요"

    /// 고를 수 있는 화면, 카메라, 마이크. 늘어놓기만 하므로 맥이 허락을 묻지 않는다(화면은 ScreenCaptureKit에 묻지 않고 연결된 모니터를 센다).
    static func sources() -> [String: Any] {
        if fake { return Fake.sources }
        var ids = [CGDirectDisplayID](repeating: 0, count: 16), n: UInt32 = 0
        CGGetActiveDisplayList(16, &ids, &n)
        let names = Dictionary(NSScreen.screens.compactMap { s in (s.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber).map { ($0.uint32Value, s.localizedName) } }, uniquingKeysWith: { a, _ in a })
        let screens = ids.prefix(Int(n)).enumerated().map { i, d -> [String: Any] in
            let size = pixels(d)
            return ["id": "screen:\(d)", "name": names[d] ?? "화면 \(i + 1)", "width": size.0, "height": size.1]
        }
        return ["screens": screens, "cameras": cameras().map { ["id": $0.uniqueID, "name": $0.localizedName] }, "mics": mics().map { ["id": $0.uniqueID, "name": $0.localizedName] }]
    }
    static func cameras() -> [AVCaptureDevice] {
        var kinds: [AVCaptureDevice.DeviceType] = [.builtInWideAngleCamera]
        if #available(macOS 14.0, *) { kinds += [.external, .continuityCamera] } else { kinds.append(.externalUnknown) }
        return AVCaptureDevice.DiscoverySession(deviceTypes: kinds, mediaType: .video, position: .unspecified).devices
    }
    static func mics() -> [AVCaptureDevice] {
        var kinds: [AVCaptureDevice.DeviceType] = []
        if #available(macOS 14.0, *) { kinds = [.microphone, .external] } else { kinds = [.builtInMicrophone, .externalUnknown] }
        return AVCaptureDevice.DiscoverySession(deviceTypes: kinds, mediaType: .audio, position: .unspecified).devices
    }
    /// 모니터의 실제 점 수(레티나는 보이는 크기의 두 배)
    static func pixels(_ d: CGDirectDisplayID) -> (Int, Int) {
        if let m = CGDisplayCopyDisplayMode(d), m.pixelWidth > 0 { return (m.pixelWidth, m.pixelHeight) }
        return (CGDisplayPixelsWide(d), CGDisplayPixelsHigh(d))
    }
    /// 쓸 영상의 크기. H.264가 받는 가장 큰 크기(4096x2304) 안으로, 정한 높이가 있으면 그보다 크지 않게 줄인다. 짝수로 맞춘다.
    static func fit(_ w: Int, _ h: Int, _ height: Int?) -> (Int, Int) {
        let k = min(1, 4096 / Double(max(1, w)), Double(min(height ?? 2304, 2304)) / Double(max(1, h)))
        return (max(2, Int((Double(w) * k / 2).rounded()) * 2), max(2, Int((Double(h) * k / 2).rounded()) * 2))
    }

    /// 구성대로 장치를 열어 미리보기를 시작한다(쓰지는 않는다). 처음 쓰는 장치는 여기서 맥이 허락을 묻는다.
    /// 열지 못한 장치는 까닭과 함께 problems에 적고 나머지는 연다. live는 지금 영상이 오는 것들(화면들이 먼저, 카메라는 고른 차례).
    static func open(_ o: [String: Any]) async throws -> [String: Any] {
        if let old = now { guard !old.recording else { throw DuoError("촬영하는 동안에는 구성을 바꿀 수 없습니다") }; close() }
        let s = CaptureSession()
        var problems: [[String: Any]] = []
        func bad(_ id: String, _ kind: String, _ why: String, _ text: String) { problems.append(["id": id, "kind": kind, "why": why, "text": text]) }
        // 화면은 넷까지다. 예전 구성은 화면을 하나(screen)로 적었다.
        let screens = Array((o["screens"] as? [[String: Any]] ?? (o["screen"] as? [String: Any]).map { [$0] } ?? []).prefix(4)), cams = (o["cameras"] as? [[String: Any]] ?? []).compactMap { $0["id"] as? String }
        let mic = o["mic"] as? String, system = o["system_audio"] as? Bool ?? false
        s.height = o["height"] as? Int
        if fake { Fake.open(s, screens: screens, cameras: cams, mic: mic, system: system, bad) }
        else {
            // 화면마다 따로 받는다. 컴퓨터 소리는 처음 열린 화면에서 함께 받고, 화면이 없으면 소리만 받는다(그때 장면은 버린다).
            var heard = false
            if !screens.isEmpty || system {
                var all = [CGDirectDisplayID](repeating: 0, count: 16), n: UInt32 = 0
                CGGetActiveDisplayList(16, &all, &n)
                if !CGPreflightScreenCaptureAccess() { CGRequestScreenCaptureAccess() }   // 처음 한 번만 맥이 묻는다
                for screen in screens {
                    let id = screen["id"] as? String ?? "", fps = screen["fps"] as? Int ?? 30
                    if s.order.contains(id) { continue }
                    guard let display = CGDirectDisplayID(id.replacingOccurrences(of: "screen:", with: "")), all.prefix(Int(n)).contains(display) else { bad(id, "screen", "missing", "연결되어 있지 않은 화면입니다"); continue }
                    do {
                        s.feeds.append(try await ScreenFeed.make(s, id: id, display: display, fps: fps, cursor: screen["cursor"] as? Bool ?? true, video: true, audio: system && !heard))
                        s.add(id, fps: Double(fps), sparse: true)
                        if system { heard = true; s.system = true }
                    } catch {
                        let denied = !CGPreflightScreenCaptureAccess()
                        bad(id, "screen", denied ? "denied" : "failed", denied ? noScreen : "화면 녹화를 시작하지 못했습니다 (까닭: \(error.localizedDescription))")
                    }
                }
                if system && !heard {
                    do { s.feeds.append(try await ScreenFeed.make(s, id: "", display: CGMainDisplayID(), fps: 30, cursor: false, video: false, audio: true)); s.system = true }
                    catch {
                        let denied = !CGPreflightScreenCaptureAccess()
                        bad("system", "screen", denied ? "denied" : "failed", denied ? noScreen : "컴퓨터 소리를 받지 못했습니다 (까닭: \(error.localizedDescription))")
                    }
                }
            }
            if !cams.isEmpty {
                let ok = await AVCaptureDevice.requestAccess(for: .video)
                for id in cams {
                    guard ok else { bad(id, "camera", "denied", noCamera); continue }
                    guard let d = AVCaptureDevice(uniqueID: id) else { bad(id, "camera", "missing", "연결되어 있지 않은 카메라입니다"); continue }
                    do { s.feeds.append(try CameraFeed(s, d)); s.add(id, fps: 30, sparse: false) }
                    catch { bad(id, "camera", "failed", "카메라를 열지 못했습니다. 다른 프로그램이 쓰고 있지 않은지 봐 주세요 (까닭: \(error.localizedDescription))") }
                }
            }
            if let id = mic {
                if !(await AVCaptureDevice.requestAccess(for: .audio)) { bad(id, "mic", "denied", noMic) }
                else if let d = AVCaptureDevice(uniqueID: id) {
                    do { s.feeds.append(try MicFeed(s, d)); s.mic = true }
                    catch { bad(id, "mic", "failed", "마이크를 열지 못했습니다 (까닭: \(error.localizedDescription))") }
                } else { bad(id, "mic", "missing", "연결되어 있지 않은 마이크입니다") }
            }
        }
        lock.withLock { session = s }
        return ["problems": problems, "live": s.order]
    }
    static func close() {
        guard let s = lock.withLock({ let s = session; session = nil; return s }) else { return }
        s.shut()
    }
    static func need() throws -> CaptureSession { guard let s = now else { throw DuoError("촬영 화면이 열려 있지 않습니다") }; return s }

    /// 장면 하나를 맥의 시계로 시각을 적은 표본으로 만든다.
    static func sample(_ px: CVPixelBuffer, at: CMTime, fps: Double) -> CMSampleBuffer? {
        var format: CMVideoFormatDescription?, out: CMSampleBuffer?
        CMVideoFormatDescriptionCreateForImageBuffer(allocator: kCFAllocatorDefault, imageBuffer: px, formatDescriptionOut: &format)
        guard let format else { return nil }
        var t = CMSampleTimingInfo(duration: CMTime(seconds: 1 / fps, preferredTimescale: 600_000), presentationTimeStamp: at, decodeTimeStamp: .invalid)
        CMSampleBufferCreateReadyWithImageBuffer(allocator: kCFAllocatorDefault, imageBuffer: px, formatDescription: format, sampleTiming: &t, sampleBufferOut: &out)
        return out
    }
    /// 장치의 시계로 적힌 시각을 맥의 시계로 바꿔 적는다. 장치마다 시계가 조금씩 달리 가서, 그대로 쓰면 파일끼리 어긋난다.
    static func hosted(_ sb: CMSampleBuffer, _ from: CMClock?) -> CMSampleBuffer {
        let host = CMClockGetHostTimeClock()
        guard let from, from != host else { return sb }
        var n: CMItemCount = 0
        CMSampleBufferGetSampleTimingInfoArray(sb, entryCount: 0, arrayToFill: nil, entriesNeededOut: &n)
        var t = [CMSampleTimingInfo](repeating: CMSampleTimingInfo(), count: max(1, n))
        CMSampleBufferGetSampleTimingInfoArray(sb, entryCount: t.count, arrayToFill: &t, entriesNeededOut: &n)
        for i in t.indices { t[i].presentationTimeStamp = CMSyncConvertTime(t[i].presentationTimeStamp, from: from, to: host); t[i].decodeTimeStamp = .invalid }
        var out: CMSampleBuffer?
        CMSampleBufferCreateCopyWithNewTiming(allocator: kCFAllocatorDefault, sampleBuffer: sb, sampleTimingEntryCount: t.count, sampleTimingArray: &t, sampleBufferOut: &out)
        return out ?? sb
    }
    static func why(_ e: Error?, _ url: URL) -> String {
        let n = e as NSError?, under = n?.userInfo[NSUnderlyingErrorKey] as? NSError
        if n?.code == AVError.diskFull.rawValue || [n?.code, under?.code].contains(NSFileWriteOutOfSpaceError) || under?.code == Int(ENOSPC) { return "디스크에 빈 자리가 없어 촬영을 멈췄습니다" }
        return "촬영한 것을 파일에 쓰지 못했습니다: \(url.lastPathComponent.precomposedStringWithCanonicalMapping) (까닭: \(e?.localizedDescription ?? "알 수 없음"))"
    }
}

/// 장면이나 소리를 보내는 것 하나(화면, 카메라, 마이크, 시험용 가짜).
protocol Feed: AnyObject {
    func stop()
    /// 쓰기 시작한 때를 알린다. 가짜 카메라가 일부러 늦게 시작할 때만 쓴다.
    func began(_ at: CMTime)
}
extension Feed { func began(_ at: CMTime) {} }

/// 미리보기에 보일 가장 새 장면(JPEG)
private final class Shown { var n: UInt64 = 0, jpeg = Data(), at = 0.0, busy = false }

/// 열어 둔 촬영 하나. 장면과 소리는 모두 work 줄 하나로 온다. 그래서 쓰는 쪽은 잠그지 않는다.
final class CaptureSession: @unchecked Sendable {
    let work = DispatchQueue(label: "duocut.capture", qos: .userInitiated)
    private let draw = DispatchQueue(label: "duocut.capture.preview", qos: .utility)
    private let lock = NSLock()
    var feeds: [Feed] = []
    /// 영상이 오는 것들의 이름표. 화면이 먼저다.
    private(set) var order: [String] = []
    private var shown: [String: Shown] = [:], rate: [String: Double] = [:], sparse: Set<String> = []
    /// 화면은 바뀔 때만 장면이 온다. 쓰기 시작할 때와 마칠 때 넣을 마지막 장면을 들고 있는다.
    private var held: [String: CVPixelBuffer] = [:], sizes: [String: (Int, Int)] = [:]
    var mic = false, system = false, height: Int?
    private var take: Take?
    private var level = 0.0, lost: [String: Int] = [:], failed: String?
    var recording: Bool { work.sync { take != nil } }

    func add(_ id: String, fps: Double, sparse s: Bool) { order.append(id); shown[id] = Shown(); rate[id] = fps; if s { sparse.insert(id) } }
    func fail(_ text: String) { lock.withLock { if failed == nil { failed = text } } }
    func drop(_ id: String) { lock.withLock { lost[id, default: 0] += 1 } }

    /// 장면 하나가 왔다(work에서 부른다).
    func picture(_ id: String, _ sb: CMSampleBuffer) {
        guard let px = CMSampleBufferGetImageBuffer(sb) else { return }
        if sparse.contains(id) { held[id] = px }
        sizes[id] = (CVPixelBufferGetWidth(px), CVPixelBufferGetHeight(px))
        take?.by[id]?.picture(sb)
        preview(id, px)
    }
    /// 소리가 왔다(work에서 부른다). track 0은 마이크, 1은 컴퓨터 소리다.
    func sound(_ track: Int, _ sb: CMSampleBuffer) {
        if track == 0 { let v = loudness(sb); lock.withLock { level = v } }
        guard let t = take else { return }
        if track == 0 { for r in t.all { r.sound(sb, 0) } } else { t.all[0].sound(sb, mic ? 1 : 0) }
    }
    private func loudness(_ sb: CMSampleBuffer) -> Double {
        guard let f = CMSampleBufferGetFormatDescription(sb), let a = CMAudioFormatDescriptionGetStreamBasicDescription(f)?.pointee, a.mFormatFlags & kAudioFormatFlagIsFloat != 0, a.mBitsPerChannel == 32, let bb = CMSampleBufferGetDataBuffer(sb) else { return 0 }
        var len = 0, p: UnsafeMutablePointer<CChar>?
        guard CMBlockBufferGetDataPointer(bb, atOffset: 0, lengthAtOffsetOut: &len, totalLengthOut: nil, dataPointerOut: &p) == noErr, let p, len >= 4 else { return 0 }
        let n = len / 4, sum = p.withMemoryRebound(to: Float.self, capacity: n) { x in (0..<n).reduce(0.0) { $0 + Double(x[$1]) * Double(x[$1]) } }
        let db = 10 * log10(max(1e-10, sum / Double(n)))
        return db.isFinite ? max(0, min(1, (db + 50) / 50)) : 0
    }
    /// 1초에 열 장까지만, 높이 360까지로 줄여 JPEG로 만든다. 만드는 동안 온 장면은 건너뛴다.
    private func preview(_ id: String, _ px: CVPixelBuffer) {
        guard let v = shown[id] else { return }
        let now = CACurrentMediaTime()
        guard lock.withLock({ if v.busy || now - v.at < 0.1 { return false }; v.busy = true; v.at = now; return true }) else { return }
        draw.async {
            let img = CIImage(cvPixelBuffer: px), k = min(1, 360 / max(1, img.extent.height))
            let d = Capture.ci.jpegRepresentation(of: img.transformed(by: CGAffineTransform(scaleX: k, y: k)), colorSpace: CGColorSpace(name: CGColorSpace.sRGB)!, options: [kCGImageDestinationLossyCompressionQuality as CIImageRepresentationOption: 0.6])
            self.lock.withLock { if let d { v.jpeg = d; v.n += 1 }; v.busy = false }
        }
    }
    func frame(_ id: String, after: UInt64) -> (UInt64, Data)? {
        lock.withLock { guard let v = shown[id], v.n > after else { return nil }; return (v.n, v.jpeg) }
    }

    /// 쓰기 시작한다. files는 영상이 오는 차례대로다: 첫 파일이 중심 영상(첫 화면, 없으면 첫 카메라)이고 마이크와 컴퓨터 소리가 거기에 들어간다. 다른 화면과 카메라의 파일에는 마이크만 들어간다.
    func start(_ files: [String]) throws {
        guard !recording else { throw DuoError("이미 촬영하고 있습니다") }
        guard !order.isEmpty else { throw DuoError("촬영할 화면이나 카메라가 없습니다") }
        guard files.count == order.count else { throw DuoError("파일의 수가 촬영할 영상의 수와 다릅니다") }
        for f in files where FileManager.default.fileExists(atPath: f) { throw DuoError("같은 이름의 파일이 이미 있습니다: \(URL(fileURLWithPath: f).lastPathComponent.precomposedStringWithCanonicalMapping)") }
        let all = zip(order, files).enumerated().map { i, x in Recorder(x.1, sounds: i == 0 ? (mic ? [1] : []) + (system ? [2] : []) : (mic ? [1] : []), fps: rate[x.0] ?? 30, height: height) }
        // 미리보기로 크기를 아는 것은 파일을 먼저 만들어 둔다. 쓸 수 없는 폴더면 여기서 안다.
        let known = work.sync { sizes }
        do { for (id, r) in zip(order, all) { if let k = known[id] { try r.prepare(k.0, k.1) } } }
        catch { let why = Capture.why(error, URL(fileURLWithPath: files[0])); all.forEach { $0.cancel() }; throw DuoError(why) }
        let t = Take(all: all, by: Dictionary(uniqueKeysWithValues: zip(order, all)), began: Capture.clock())
        lock.withLock { failed = nil; lost = [:] }
        for f in feeds { f.began(t.began) }
        work.sync {
            take = t
            for (id, px) in held { if let sb = Capture.sample(px, at: Capture.clock(), fps: rate[id] ?? 30) { t.by[id]?.picture(sb) } }
        }
    }
    func state() -> [String: Any] {
        let (level, lost, failed) = lock.withLock { (level, lost, failed) }
        return work.sync {
            guard let t = take else { return ["recording": false, "seconds": 0, "level": level, "dropped": 0, "error": failed ?? ""] }
            // 장면을 버린 것은 어느 것인지도 알린다(화면이 그 칸에 표시한다).
            var drops = lost
            for (id, r) in t.by where r.dropped > 0 { drops[id, default: 0] += r.dropped }
            return ["recording": true, "seconds": (Capture.clock() - t.began).seconds, "level": level, "dropped": drops.values.reduce(0, +), "drops": drops, "error": failed ?? t.all.compactMap(\.error).first ?? ""]
        }
    }
    /// 쓰기를 마친다. 파일마다 첫 장면이 중심 영상의 첫 장면보다 얼마나 늦었는지(start, 초)를 준다. 장면을 하나도 받지 못한 카메라는 notes에 적고 뺀다.
    func stop() async throws -> [String: Any] {
        let t: Take? = work.sync {
            guard let t = take else { return nil }
            // 화면이 멈춰 있었으면 마지막 장면을 지금 시각으로 한 번 더 넣는다. 넣지 않으면 영상이 소리보다 일찍 끝난다.
            for (id, px) in held { if let sb = Capture.sample(px, at: Capture.clock(), fps: rate[id] ?? 30) { t.by[id]?.picture(sb) } }
            take = nil
            return t
        }
        guard let t else { throw DuoError("촬영하고 있지 않습니다") }
        let seconds = (Capture.clock() - t.began).seconds, lost = lock.withLock { self.lost.values.reduce(0, +) }
        var errors: [String?] = []
        for r in t.all { errors.append(await r.finish()) }
        guard let zero = t.all[0].first, errors[0] == nil else { throw DuoError(errors[0] ?? "촬영한 영상을 쓰지 못했습니다") }
        var files: [[String: Any]] = [], notes: [String] = []
        for (i, r) in t.all.enumerated() {
            if let e = errors[i] { notes.append(e); continue }
            files.append(["id": order[i], "path": r.path, "start": ((r.first ?? zero) - zero).seconds])
        }
        return ["files": files, "seconds": seconds, "dropped": lost + t.all.reduce(0) { $0 + $1.dropped }, "notes": notes]
    }
    func shut() {
        for f in feeds { f.stop() }
        feeds = []
        // 쓰던 것이 있으면 여기까지를 파일로 남긴다.
        let t: Take? = work.sync { let t = take; take = nil; held = [:]; return t }
        if let t { let done = DispatchSemaphore(value: 0); Task.detached { for r in t.all { _ = await r.finish() }; done.signal() }; done.wait() }
    }
}

private final class Take {
    let all: [Recorder], by: [String: Recorder], began: CMTime
    init(all: [Recorder], by: [String: Recorder], began: CMTime) { self.all = all; self.by = by; self.began = began }
}

/// 파일 하나를 쓴다: 영상 하나와 소리 트랙들. 첫 장면이 올 때 파일을 만든다(그때 크기를 안다). 늦은 장면은 기다리지 않고 버리고 센다.
final class Recorder: @unchecked Sendable {
    /// 받은 글자 그대로의 자리. 맥이 돌려주는 자리는 한글을 풀어 적어서(NFD) 받은 것과 달라진다.
    let path: String, url: URL
    /// 소리 트랙마다의 채널 수
    private let sounds: [Int], fps: Double, height: Int?
    private var writer: AVAssetWriter?, video: AVAssetWriterInput?, audio: [AVAssetWriterInput] = []
    private(set) var first: CMTime?, dropped = 0, error: String?
    private var last = CMTime.invalid
    init(_ path: String, sounds: [Int], fps: Double, height: Int?) { self.path = path; url = URL(fileURLWithPath: path); self.sounds = sounds; self.fps = fps; self.height = height }

    /// 파일을 만들고 쓸 준비를 한다. 영상을 누르는 장치를 준비하는 데 0.3초쯤 걸려서, 크기를 알면 찍기 전에 미리 해 둔다.
    func prepare(_ width: Int, _ height: Int) throws {
        let w = try AVAssetWriter(outputURL: url, fileType: .mov)
        // 10초마다 여기까지를 파일에 적어 둔다. 앱이나 맥이 꺼져도 그때까지는 재생된다.
        w.movieFragmentInterval = CMTime(seconds: 10, preferredTimescale: 600)
        let size = Capture.fit(width, height, self.height)
        let bits = min(60_000_000, max(1_500_000, Int(Double(size.0 * size.1) * 4 * max(1, fps / 30))))
        let v = AVAssetWriterInput(mediaType: .video, outputSettings: [AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: size.0, AVVideoHeightKey: size.1,
            AVVideoCompressionPropertiesKey: [AVVideoAverageBitRateKey: bits, AVVideoExpectedSourceFrameRateKey: fps, AVVideoMaxKeyFrameIntervalDurationKey: 2, AVVideoAllowFrameReorderingKey: false, AVVideoProfileLevelKey: AVVideoProfileLevelH264HighAutoLevel] as [String: Any]])
        v.expectsMediaDataInRealTime = true
        guard w.canAdd(v) else { throw DuoError("영상을 쓸 준비를 하지 못했습니다") }
        w.add(v)
        var tracks: [AVAssetWriterInput] = []
        for ch in sounds {
            let a = AVAssetWriterInput(mediaType: .audio, outputSettings: [AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: 48000, AVNumberOfChannelsKey: ch, AVEncoderBitRateKey: ch == 1 ? 96_000 : 160_000])
            a.expectsMediaDataInRealTime = true
            guard w.canAdd(a) else { throw DuoError("소리를 쓸 준비를 하지 못했습니다") }
            w.add(a); tracks.append(a)
        }
        guard w.startWriting() else { throw w.error ?? DuoError("쓰기를 시작하지 못했습니다") }
        (writer, video, audio) = (w, v, tracks)
    }
    /// 찍기를 시작하지 못했을 때, 만들던 파일을 지운다.
    func cancel() { writer?.cancelWriting(); writer = nil }
    func picture(_ sb: CMSampleBuffer) {
        guard error == nil, let px = CMSampleBufferGetImageBuffer(sb) else { return }
        let at = CMSampleBufferGetPresentationTimeStamp(sb)
        if writer == nil { do { try prepare(CVPixelBufferGetWidth(px), CVPixelBufferGetHeight(px)) } catch { self.error = Capture.why(error, url); return } }
        guard let w = writer, let v = video, !last.isValid || at > last else { return }
        if w.status != .writing { error = Capture.why(w.error, url); return }
        if first == nil { w.startSession(atSourceTime: at); first = at }
        guard v.isReadyForMoreMediaData else { dropped += 1; return }
        if v.append(sb) { last = at } else { error = Capture.why(w.error, url) }
    }
    /// 첫 장면보다 먼저 온 소리는 버린다. 그래야 영상이 파일의 처음이 된다.
    func sound(_ sb: CMSampleBuffer, _ track: Int) {
        guard error == nil, let w = writer, let first, audio.indices.contains(track), CMSampleBufferGetPresentationTimeStamp(sb) >= first else { return }
        if w.status != .writing { error = Capture.why(w.error, url); return }
        let a = audio[track]
        if a.isReadyForMoreMediaData && !a.append(sb) { error = Capture.why(w.error, url) }
    }
    /// 파일을 마무리한다. 잘 되었으면 nil.
    func finish() async -> String? {
        guard let w = writer, first != nil else { cancel(); return error ?? "장면을 하나도 받지 못해 파일을 만들지 않았습니다: \(url.lastPathComponent.precomposedStringWithCanonicalMapping)" }
        if w.status == .writing { video?.markAsFinished(); audio.forEach { $0.markAsFinished() }; await w.finishWriting() }
        if w.status != .completed { return error ?? Capture.why(w.error, url) }
        return error
    }
}

// MARK: 진짜 장치

/// 카메라 한 대. 카메라마다 따로 연다(여러 대를 한꺼번에 여는 기능은 맥에 없다).
private final class CameraFeed: NSObject, Feed, AVCaptureVideoDataOutputSampleBufferDelegate {
    private let session = AVCaptureSession(), id: String
    private weak var owner: CaptureSession?
    init(_ owner: CaptureSession, _ d: AVCaptureDevice) throws {
        (self.owner, id) = (owner, d.uniqueID)
        super.init()
        let input = try AVCaptureDeviceInput(device: d), out = AVCaptureVideoDataOutput()
        guard session.canAddInput(input), session.canAddOutput(out) else { throw DuoError("이 카메라는 쓸 수 없습니다") }
        session.addInput(input)
        out.alwaysDiscardsLateVideoFrames = true
        out.videoSettings = [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange]
        out.setSampleBufferDelegate(self, queue: owner.work)
        session.addOutput(out)
        session.startRunning()
    }
    func captureOutput(_ o: AVCaptureOutput, didOutput sb: CMSampleBuffer, from c: AVCaptureConnection) { owner?.picture(id, Capture.hosted(sb, session.synchronizationClock)) }
    func captureOutput(_ o: AVCaptureOutput, didDrop sb: CMSampleBuffer, from c: AVCaptureConnection) { owner?.drop(id) }
    func stop() { session.stopRunning() }
}

/// 마이크. 48kHz 한 채널로 받는다.
private final class MicFeed: NSObject, Feed, AVCaptureAudioDataOutputSampleBufferDelegate {
    private let session = AVCaptureSession()
    private weak var owner: CaptureSession?
    init(_ owner: CaptureSession, _ d: AVCaptureDevice) throws {
        self.owner = owner
        super.init()
        let input = try AVCaptureDeviceInput(device: d), out = AVCaptureAudioDataOutput()
        guard session.canAddInput(input), session.canAddOutput(out) else { throw DuoError("이 마이크는 쓸 수 없습니다") }
        session.addInput(input)
        out.audioSettings = [AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 48000, AVNumberOfChannelsKey: 1, AVLinearPCMBitDepthKey: 32, AVLinearPCMIsFloatKey: true, AVLinearPCMIsNonInterleaved: false, AVLinearPCMIsBigEndianKey: false]
        out.setSampleBufferDelegate(self, queue: owner.work)
        session.addOutput(out)
        session.startRunning()
    }
    func captureOutput(_ o: AVCaptureOutput, didOutput sb: CMSampleBuffer, from c: AVCaptureConnection) { owner?.sound(0, Capture.hosted(sb, session.synchronizationClock)) }
    func stop() { session.stopRunning() }
}

/// 화면과 컴퓨터 소리(ScreenCaptureKit). DuoCut의 창은 찍지 않는다.
private final class ScreenFeed: NSObject, Feed, SCStreamOutput, SCStreamDelegate {
    private var stream: SCStream?
    private let id: String, video: Bool
    private weak var owner: CaptureSession?
    private init(_ owner: CaptureSession, _ id: String, _ video: Bool) { (self.owner, self.id, self.video) = (owner, id, video) }
    static func make(_ owner: CaptureSession, id: String, display: CGDirectDisplayID, fps: Int, cursor: Bool, video: Bool, audio: Bool) async throws -> ScreenFeed {
        let all = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
        guard let d = all.displays.first(where: { $0.displayID == display }) ?? (video ? nil : all.displays.first) else { throw DuoError("그 화면을 찾지 못했습니다") }
        let f = ScreenFeed(owner, id, video), c = SCStreamConfiguration()
        let size = video ? Capture.fit(Capture.pixels(display).0, Capture.pixels(display).1, owner.height) : (16, 16)
        (c.width, c.height, c.showsCursor, c.queueDepth) = (size.0, size.1, cursor, 6)
        c.minimumFrameInterval = video ? CMTime(value: 1, timescale: CMTimeScale(fps == 60 ? 60 : 30)) : CMTime(value: 1, timescale: 1)
        c.pixelFormat = kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
        (c.capturesAudio, c.sampleRate, c.channelCount, c.excludesCurrentProcessAudio) = (audio, 48000, 2, true)
        let s = SCStream(filter: SCContentFilter(display: d, excludingApplications: all.applications.filter { $0.processID == getpid() }, exceptingWindows: []), configuration: c, delegate: f)
        try s.addStreamOutput(f, type: .screen, sampleHandlerQueue: owner.work)
        if audio { try s.addStreamOutput(f, type: .audio, sampleHandlerQueue: owner.work) }
        try await s.startCapture()
        f.stream = s
        return f
    }
    func stream(_ s: SCStream, didOutputSampleBuffer sb: CMSampleBuffer, of type: SCStreamOutputType) {
        if type == .audio { owner?.sound(1, sb); return }
        // 바뀐 것이 없을 때 오는 빈 장면은 버린다.
        guard type == .screen, video, let a = (CMSampleBufferGetSampleAttachmentsArray(sb, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]])?.first, let raw = a[.status] as? Int, SCFrameStatus(rawValue: raw) == .complete else { return }
        owner?.picture(id, sb)
    }
    func stream(_ s: SCStream, didStopWithError e: Error) { owner?.fail("화면 녹화가 멈췄습니다 (까닭: \(e.localizedDescription))") }
    func stop() { let s = stream; stream = nil; Task.detached { try? await s?.stopCapture() } }
}
