import AppKit
import AVFoundation
import AVKit

// Rust가 부르는 입구. 주고받는 값은 모두 JSON 글자다. 오래 걸리는 일은 부른 쪽 줄기에서 기다린다(main에서 부르지 말 것).

public typealias DuoProgress = @convention(c) (UnsafeMutableRawPointer?, Double) -> Void

private struct Hook: @unchecked Sendable {
    let f: DuoProgress?, ctx: UnsafeMutableRawPointer?
    func callAsFunction(_ v: Double) { f?(ctx, v) }
}
private final class Slot: @unchecked Sendable { var value: Any = NSNull(); var error: String? }
/// 멈춰 선 일을 알아챈다. 맥은 오류도 내지 않고 영영 기다릴 때가 있다: 파일의 없는 곳을 읽을 때(도중에 빈 파일), 멀쩡한 영상을 내보낼 때(길수록 자주, Export의 설명).
/// step초마다 불러 mark가 그대로인 시간만 센다. 시계가 아니라 부른 횟수로 세므로 컴퓨터가 잠들었던 시간은 들어가지 않는다.
/// 그동안 앱이 계산을 하고 있었으면 멈춘 것이 아니라 오래 걸리는 것이기 쉬워(긴 녹화의 먼 곳까지 해독하기) 열에 하나로만 센다.
struct Idle {
    static let step = 0.3
    static let why = DuoError("내보내기가 도중에 멈춰 서서 그만두었습니다. 넣은 영상과 소리가 끝까지 재생되는지 확인해 주세요. 멀쩡하면 영상을 쓰는 다른 앱을 닫고 다시 내보내 주세요.")
    var limit: Double
    private var last = -1.0, used = 0.0, still = 0.0
    init(_ limit: Double) { self.limit = limit }
    mutating func over(_ mark: Double) -> Bool {
        let now = Double(clock_gettime_nsec_np(CLOCK_PROCESS_CPUTIME_ID)) / 1e9
        still = mark == last ? still + (now - used < Self.step / 10 ? Self.step : Self.step / 10) : 0
        (last, used) = (mark, now)
        return still >= limit
    }
}

/// 숫자가 아닌 값(NaN, 무한대)이나 모르는 값이 하나라도 있으면 JSONSerialization은 오류를 돌려주지 않고 앱을 그대로 끝내 버린다. 그래서 먼저 확인하고, 있으면 고친다.
private func text(_ o: [String: Any]) -> UnsafeMutablePointer<CChar>? {
    let o = JSONSerialization.isValidJSONObject(o) ? o : clean(o)
    let d = JSONSerialization.isValidJSONObject(o) ? try? JSONSerialization.data(withJSONObject: o) : nil
    return strdup(String(decoding: d ?? Data(#"{"error":"답을 만들지 못했습니다"}"#.utf8), as: UTF8.self))
}
private func clean(_ o: Any) -> Any {
    switch o {
    case let d as [String: Any]: return d.mapValues(clean)
    case let a as [Any]: return a.map(clean)
    case let n as NSNumber: return n.doubleValue.isFinite ? n : 0
    case is String, is NSNull: return o
    default: return NSNull()
    }
}
private func plain<T: Encodable>(_ v: T) -> Any { (try? JSONSerialization.jsonObject(with: JSONEncoder().encode(v))) ?? NSNull() }
/// 길이를 알 수 없는 파일(NaN)은 0초로 본다.
func seconds(_ t: CMTime) -> Double { t.seconds.isFinite ? t.seconds : 0 }
/// 초를 맥의 시간(1/600초 단위)으로 바꾼다. 맥은 남는 것을 버리므로 가장 가까운 칸으로 맞춘다.
/// 버리게 두면 잘라 낸 장면이 이음매에 한 장 비치고, 조각의 처음으로 가면 앞 조각이 보이며, 조각이 많을수록 뒤가 어긋난다.
func moment(_ s: Double) -> CMTime { .near(s) }

@_cdecl("duo_free") public func duoFree(_ p: UnsafeMutablePointer<CChar>?) { free(p) }

/// 작은 그림을 뽑는 일은 둘까지만 함께 한다. 한꺼번에 벌이면 맥의 영상 해독 서비스가 죽어(-108) 미리보기와 저장한 장면까지 검게 나온다.
private let pictures = DispatchSemaphore(value: 2)

@_cdecl("duo_call") public func duoCall(_ op: UnsafePointer<CChar>, _ json: UnsafePointer<CChar>, _ f: DuoProgress?, _ ctx: UnsafeMutableRawPointer?) -> UnsafeMutablePointer<CChar>? {
    let op = String(cString: op), data = Data(String(cString: json).utf8), hook = Hook(f: f, ctx: ctx), slot = Slot(), done = DispatchSemaphore(value: 0)
    let small = op == "strip" || op == "thumb"
    if small { pictures.wait() }
    defer { if small { pictures.signal() } }
    Task.detached {
        do { slot.value = try await run(op, data, hook) } catch { slot.error = error.localizedDescription }
        done.signal()
    }
    if op == "snapshot" {
        // 장면 하나는 길어야 몇 초다. 멈춰 선 그림 뽑기는 취소를 부탁해도 돌아오지 않으므로(재어 본 것) 기다리는 쪽이 그만둔다.
        var idle = Idle(((try? JSONSerialization.jsonObject(with: data)) as? [String: Any])?["patience"] as? Double ?? 30)
        while done.wait(timeout: .now() + Idle.step) == .timedOut { if idle.over(0) { return text(["error": "장면이 나오지 않아 그만두었습니다. 넣은 영상이 그 자리에서 재생되는지 확인해 주세요."]) } }
    } else { done.wait() }
    if let e = slot.error { return text(["error": e]) }
    return text(["ok": slot.value])
}

private func run(_ op: String, _ data: Data, _ hook: Hook) async throws -> Any {
    let o = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] ?? [:]
    func str(_ k: String) throws -> String { guard let s = o[k] as? String else { throw DuoError("\(k)가 없습니다") }; return s }
    func url(_ k: String) throws -> URL { URL(fileURLWithPath: try str(k)) }
    func source(_ k: String = "path") async throws -> URL { URL(fileURLWithPath: try await Blank.file(try str(k))) }
    func project() throws -> Project {
        guard let v = o["project"], let d = try? JSONSerialization.data(withJSONObject: v), let p = Project.load(d) else { throw DuoError("편집 내용을 읽지 못했습니다") }
        return p
    }
    switch op {
    case "home":
        Blank.home = try url("dir")
        return NSNull()
    case "probe":
        let url = try await source()
        if let src = CGImageSourceCreateWithURL(url as CFURL, nil), let q = CGImageSourceCopyPropertiesAtIndex(src, 0, nil) as? [CFString: Any], let w = q[kCGImagePropertyPixelWidth] as? Double, let h = q[kCGImagePropertyPixelHeight] as? Double {
            let side = (q[kCGImagePropertyOrientation] as? Int ?? 1) >= 5   // 눕혀 찍은 사진
            return ["duration": 0, "width": side ? h : w, "height": side ? w : h, "audio": 0]
        }
        let a = AVURLAsset(url: url)
        let v = try await a.loadTracks(withMediaType: .video).first
        var size = try await v?.load(.naturalSize) ?? .zero
        if let v { let r = CGRect(origin: .zero, size: size).applying(try await v.load(.preferredTransform)); size = CGSize(width: abs(r.width), height: abs(r.height)) }
        return ["duration": seconds(try await Real.measure(a).length), "width": Double(size.width), "height": Double(size.height), "audio": try await a.loadTracks(withMediaType: .audio).count]
    case "envelopes":
        let url = try await source(), asset = AVURLAsset(url: url)
        let all = ((try? await asset.loadTracks(withMediaType: .audio)) ?? []).prefix(2), ends = (try? await Real.measure(asset).ends) ?? [:]
        // 풀지 못하거나 비어 있는 트랙은 빼고 듣는다(그런 것뿐이면 읽어 보아 까닭을 알린다). 읽다가 그친 트랙은 빼지 않는다. 빼면 거기서부터의 말이 무음이 된다.
        let some = all.contains { ends[$0.trackID] != .zero }
        var out: [[Float]] = []
        for (i, t) in all.enumerated() where !some || ends[t.trackID] != .zero { out.append(Analysis.envelopeDB(try await Analysis.readAudio(url, pick: { _ in i }))) }
        return out
    case "sync":
        // track: 화면 영상에서 말소리가 든 트랙. 그 트랙이 없으면 하나뿐인 첫 트랙이 말소리다.
        let track = o["track"] as? Int ?? 0
        // 견주는 데 쓰는 것은 앞의 90초까지다. 긴 녹화를 끝까지 읽으면 1시간에 10초쯤 걸린다.
        let screen = try await Analysis.readAudio(try url("screen"), limit: 100) { track < $0 ? track : 0 }, face = try await Analysis.readAudio(try url("face"), limit: 100)
        return Analysis.syncOffset(face: face, screen: screen).map { [$0.offset, $0.confidence] as Any } ?? NSNull()
    case "activity":
        let a = await Analysis.screenActivity(try await source(), duration: o["duration"] as? Double ?? 0)
        return ["step": a.step, "values": a.values]
    case "transcribe":
        let rec = try Captions.recognizer(try str("language"))   // 못 알아듣는 언어면 허락부터 묻지 않는다
        guard await Captions.authorize() else { throw DuoError("음성 인식이 허용되지 않았습니다. 시스템 설정 > 개인정보 보호 및 보안 > 음성 인식에서 켜 주세요.") }
        let regions = (o["regions"] as? [[Double]] ?? []).map { ($0[0], $0[1]) }
        let heard = try await Captions.transcribe(rec, sound: try await sound(try project(), rate: Captions.rate), regions: regions) { hook($0) }
        return heard.map { h in ["end": h.end, "words": h.words.map { [$0.0, $0.1, $0.2] as [Any] }] as [String: Any] }
    case "voice":
        // 바깥 받아쓰기 서비스에 보낼 소리: 16kHz, 한 채널, 16비트(작은 쪽 먼저), 머리글 없음.
        let p = try project(), read = try await sound(p, rate: 16000), to = try url("path")
        try Data().write(to: to)
        let file = try FileHandle(forWritingTo: to)
        defer { try? file.close() }
        for t in stride(from: 0, to: p.duration, by: 60) {
            let pcm = read(t, min(t + 60, p.duration)).map { Int16(max(-1, min(1, $0)) * 32767).littleEndian }
            try file.write(contentsOf: pcm.withUnsafeBufferPointer { Data(buffer: $0) })
        }
        return NSNull()
    case "pcm":
        return try await Mic.pcm(try url("path"), track: o["track"] as? Int ?? 0, to: try url("to"))
    case "record":
        try await Mic.start(try url("path"))
        return NSNull()
    case "recording":
        return Mic.now().map { [$0.0, $0.1] as Any } ?? NSNull()
    case "recordStop":
        return try Mic.stop()
    case "captureSources":
        return Capture.sources()
    case "captureOpen":
        return try await Capture.open(o["setup"] as? [String: Any] ?? [:])
    case "captureClose":
        Capture.close()
        return NSNull()
    case "captureStart":
        try Capture.need().start(o["files"] as? [String] ?? [])
        return NSNull()
    case "captureState":
        return Capture.now?.state() ?? ["recording": false, "seconds": 0, "level": 0, "dropped": 0, "error": ""]
    case "captureStop":
        guard let s = Capture.now else { throw DuoError("촬영하고 있지 않습니다") }
        return try await s.stop()
    case "snapshot":
        let b = try await Builder.build(try project(), maxHeight: (o["height"] as? Double).map { CGFloat($0) }, highQuality: false, quick: true)
        // 맨 끝 시간에는 그릴 장면이 없다(재생 막대를 끝에 두고 장면을 저장할 때). 마지막 장면을 준다.
        let t = min(output(b.segments, o["time"] as? Double ?? 0), seconds(b.composition.duration) - 0.01)
        // 있어야 할 장면이 오지 않았으면(맥의 해독기가 바쁠 때) 잠시 뒤에 다시 그린다. 그대로 두면 검은 그림이 저장된다.
        var drawn: CGImage?
        for (n, pause) in [0, 0.3, 0.8, 2].enumerated() {
            if pause > 0 { try await Task.sleep(nanoseconds: UInt64(pause * 1e9)) }
            let g = AVAssetImageGenerator(asset: b.composition)
            g.videoComposition = b.video
            g.requestedTimeToleranceBefore = .zero; g.requestedTimeToleranceAfter = .zero
            do {
                drawn = try await g.image(at: moment(t)).image
                if (g.customVideoCompositor as? DuoCompositor)?.missed ?? 0 == 0 { break }
            } catch where n < 3 { continue }
        }
        guard let img = drawn else { throw DuoError("장면을 그리지 못했습니다") }
        guard let png = NSBitmapImageRep(cgImage: img).representation(using: try str("path").hasSuffix(".jpg") ? .jpeg : .png, properties: [.compressionFactor: 0.8]) else { throw DuoError("그림으로 저장하지 못했습니다") }
        try png.write(to: try url("path"))
        return try str("path")
    case "export":
        // 창이 가려져 있어도 맥이 속도를 낮추지 않게 한다. (낮추면 두 배쯤 걸린다)
        let act = ProcessInfo.processInfo.beginActivity(options: [.userInitiated, .idleSystemSleepDisabled], reason: "영상 내보내기")
        defer { ProcessInfo.processInfo.endActivity(act) }
        let b = try await Builder.build(try project(), maxHeight: nil, highQuality: true)
        do { try await Export.run(b, to: try url("path"), patience: o["patience"] as? Double ?? 60) { hook($0) } }   // patience는 시험에서만 정한다
        catch { throw error is DuoError ? error : DuoError("\(Export.fail). (까닭: \(error.localizedDescription))") }
        return try str("path")
    case "shrink":
        let act = ProcessInfo.processInfo.beginActivity(options: [.userInitiated, .idleSystemSleepDisabled], reason: "작은 영상 만들기")
        defer { ProcessInfo.processInfo.endActivity(act) }
        func n(_ k: String) -> Int { o[k] as? Int ?? 0 }
        do { try await Shrink.run(try url("path"), to: try url("to"), width: n("width"), height: n("height"), video: n("video"), audio: n("audio")) { hook($0) } }
        catch { throw error is DuoError ? error : DuoError("\(Shrink.fail). (까닭: \(error.localizedDescription))") }
        return NSNull()
    case "blank":
        return try await Blank.make(try str("color"))
    case "thumb":
        let side = CGFloat(o["size"] as? Double ?? 240)
        var img: CGImage?
        let url = try await source()
        if let src = CGImageSourceCreateWithURL(url as CFURL, nil), CGImageSourceGetCount(src) > 0 {
            img = CGImageSourceCreateThumbnailAtIndex(src, 0, [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceThumbnailMaxPixelSize: side] as CFDictionary)
        } else {
            let a = AVURLAsset(url: url), g = AVAssetImageGenerator(asset: a), d = seconds(try await Real.measure(a).length)
            g.appliesPreferredTrackTransform = true
            g.maximumSize = CGSize(width: side, height: side)
            img = try await g.image(at: CMTime(seconds: min(d * 0.5, o["at"] as? Double ?? 2), preferredTimescale: 600)).image
        }
        guard let img else { throw DuoError("그림을 만들지 못했습니다") }
        // 투명한 그림은 PNG로 둔다.
        let clear = ![.none, .noneSkipLast, .noneSkipFirst].contains(img.alphaInfo)
        guard let d = NSBitmapImageRep(cgImage: img).representation(using: clear ? .png : .jpeg, properties: [.compressionFactor: 0.7]) else { throw DuoError("그림을 만들지 못했습니다") }
        return "data:image/\(clear ? "png" : "jpeg");base64," + d.base64EncodedString()
    case "strip":
        let a = AVURLAsset(url: try await source()), n = max(1, o["count"] as? Int ?? 20), d = seconds(try await Real.measure(a).length)
        let g = AVAssetImageGenerator(asset: a)
        g.appliesPreferredTrackTransform = true
        g.maximumSize = CGSize(width: 0, height: 96)
        g.requestedTimeToleranceBefore = CMTime(seconds: d / Double(n), preferredTimescale: 600); g.requestedTimeToleranceAfter = g.requestedTimeToleranceBefore
        // 한꺼번에 부탁해야 맥이 해독기 하나로 차례차례 뽑는다. 한 장씩 부탁하면 장마다 해독기를 새로 만든다.
        let at = (0..<n).map { CMTime(seconds: (Double($0) + 0.5) * d / Double(n), preferredTimescale: 600) }
        var out = [String](repeating: "", count: n)
        for await r in g.images(for: at) {
            guard let img = try? r.image, let jpg = NSBitmapImageRep(cgImage: img).representation(using: .jpeg, properties: [.compressionFactor: 0.6]),
                  let i = at.indices.first(where: { out[$0].isEmpty && at[$0] == r.requestedTime }) else { continue }
            out[i] = "data:image/jpeg;base64," + jpg.base64EncodedString()
        }
        return out
    case "compare":   // Rust 계산이 이 엔진과 같은지 맞춰 볼 때만 쓴다
        let p = try project()
        return ["segments": p.segments().map { ["start": $0.start, "end": $0.end, "layout": $0.layout.rawValue, "outStart": $0.outStart, "afterCut": $0.afterCut, "beforeCut": $0.beforeCut, "clip": $0.clip, "run": $0.run, "speed": $0.speed, "mute": $0.mute, "cam": $0.cam, "main": $0.main ?? NSNull() as Any, "place": $0.place?.rawValue ?? NSNull() as Any, "scale": $0.scale ?? NSNull() as Any, "x": $0.x ?? NSNull() as Any, "y": $0.y ?? NSNull() as Any, "fade": $0.fade ?? NSNull() as Any, "transition": $0.transition ?? NSNull() as Any, "windows": $0.windows.isEmpty ? NSNull() : plain($0.windows)] as [String: Any] },
                "windows": p.segments().map { plain($0.windowsAt(p.settings)) },
                "tokens": p.tokens().map { ["start": $0.start, "end": $0.end, "text": $0.text, "cut": $0.cut, "word": $0.word < 0 ? NSNull() : $0.word as Any, "clip": $0.clip] as [String: Any] },
                "layers": plain(p.spokenLayers)]
    case "compareEdit":
        var p = try project()
        let ts = p.tokens(), picked = Set(o["picked"] as? [Int] ?? [])
        switch try str("edit") {
        case "cut": _ = p.cutTokens(ts, picked) { t, lo, hi in min(max(t, lo), max(lo, hi)) }
        case "restore": p.restoreTokens(ts, picked)
        case "paste": p.paste(p.copyRange(o["a"] as! Double, o["b"] as! Double), at: o["t"] as! Double)
        case "trim": p.trim(try str("clip"), start: o["a"] as! Double, end: o["b"] as! Double)
        case "move": p.moveRange(o["a"] as! Double, o["b"] as! Double, to: o["t"] as! Double)
        default: p.removeRange(o["a"] as! Double, o["b"] as! Double)
        }
        return plain(p)
    case "compareSilence":
        let db = (o["db"] as? [NSNumber] ?? []).map(\.floatValue), d = o["duration"] as? Double ?? 0
        guard let r = Analysis.silences(db: db, settings: try project().settings, duration: d) else { return NSNull() }
        return ["ranges": r.ranges.map { [$0.0, $0.1] }, "threshold": r.threshold]
    case "renderMs":
        let r = DuoCompositor.recent
        return r.isEmpty ? NSNull() : r.reduce(0, +) / Double(r.count) as Any
    default: throw DuoError("모르는 일입니다: \(op)")
    }
}

/// 타임라인 순서로 이은 말소리에서 (시작, 끝)초를 꺼내 주는 것. 영상마다 말소리 트랙을 쓴다. 통째로 이어 두면 긴 녹화에서 메모리가 몇 GB씩 든다.
private func sound(_ p: Project, rate: Double) async throws -> (Double, Double) -> [Float] {
    var files: [String: [Float]] = [:]
    for path in Set(p.track.map(\.path)) {
        let url = URL(fileURLWithPath: path)
        files[path] = await Analysis.sounds(url) > 0 ? try await Analysis.readAudio(url, rate: rate, pick: p.settings.voiceTrack) : []
    }
    guard files.values.contains(where: { !$0.isEmpty }) else { throw DuoError("소리가 없는 영상입니다") }
    let clips = zip(p.track, p.clipStarts).map { c, a in
        let x = files[c.path] ?? [], from = max(0, Int(c.start * rate)), to = Int(a * rate)
        return (x: x, from: from, to: to, end: to + min(Int(c.length * rate), x.count - from))
    }
    let count = Int(p.duration * rate)
    return { a, b in
        let lo = max(0, Int(a * rate)), hi = min(count, Int(b * rate))
        var out = [Float](repeating: 0, count: max(0, hi - lo))
        for c in clips {
            let i = max(lo, c.to), j = min(hi, c.end)
            if i < j { out.replaceSubrange((i - lo)..<(j - lo), with: c.x[(i - c.to + c.from)..<(j - c.to + c.from)]) }
        }
        return out
    }
}

/// 타임라인 시간과 결과 영상 시간을 바꾼다. 인트로가 붙은 만큼도 들어 있는, 실제로 놓인 자리(Built.segments)를 쓴다.
private func output(_ segs: [Segment], _ t: Double) -> Double {
    if let s = segs.first(where: { t >= $0.start && t < $0.end }) { return s.outStart + (t - s.start) / s.speed }
    if let next = segs.first(where: { $0.start >= t }) { return next.outStart }
    return segs.last.map { $0.outStart + $0.outLength } ?? 0
}
private func source(_ segs: [Segment], _ o: Double) -> Double {
    guard let s = segs.last(where: { $0.outStart <= o + 0.0001 }) else { return segs.first?.start ?? 0 }
    return min(s.end, s.start + (o - s.outStart) * s.speed)
}

/// 촬영 미리보기의 새 장면(JPEG). after번보다 새것이 없으면 nil. 받은 쪽이 duo_free로 돌려준다. 1초에 여러 번 부르므로 JSON을 거치지 않는다.
@_cdecl("duo_capture_frame") public func duoCaptureFrame(_ id: UnsafePointer<CChar>, _ after: UInt64, _ n: UnsafeMutablePointer<UInt64>, _ len: UnsafeMutablePointer<Int>) -> UnsafeMutableRawPointer? {
    guard let (k, d) = Capture.now?.frame(String(cString: id), after: after), !d.isEmpty, let p = malloc(d.count) else { return nil }
    d.copyBytes(to: p.assumingMemoryBound(to: UInt8.self), count: d.count)
    (n.pointee, len.pointee) = (k, d.count)
    return p
}

// MARK: 미리보기. 전부 main에서만 부른다.

/// 누르기는 아래 화면(웹)으로 넘기고 그림만 보여 준다.
private final class StageView: AVPlayerView { override func hitTest(_ point: NSPoint) -> NSView? { nil } }

/// 미리보기가 보이는 자리. 보기를 키우면 그림이 이보다 커지고, 넘치는 곳은 잘린다.
private final class PortView: NSView { override var isFlipped: Bool { true }; override func hitTest(_ point: NSPoint) -> NSView? { nil } }

/// 고른 것의 테두리와 안내선. 영상이 화면(웹)보다 위에 있어서 여기서 그린다.
private final class MarkView: NSView {
    struct Mark: Decodable { var x = 0.0, y = 0.0, w = 0.0, h = 0.0; var handles = false; var guides: [String] = [] }
    var mark: Mark? { didSet { needsDisplay = true } }
    /// 그림이 놓인 자리(이 뷰 안에서). 테두리는 그림 밖으로 나간 손잡이까지 그린다
    var pic = NSRect.zero { didSet { if pic != oldValue { needsDisplay = true } } }
    override var isFlipped: Bool { true }
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
    override func draw(_ dirty: NSRect) {
        guard let m = mark else { return }
        let W = pic.width, H = pic.height, accent = NSColor(red: 0x21 / 255, green: 0xcc / 255, blue: 0xd6 / 255, alpha: 1)
        let move = NSAffineTransform(); move.translateX(by: pic.minX, yBy: pic.minY); move.concat()
        accent.setStroke()
        for g in m.guides {
            let l = NSBezierPath(); l.lineWidth = 1
            if g == "x" { l.move(to: NSPoint(x: W / 2, y: 0)); l.line(to: NSPoint(x: W / 2, y: H)) } else { l.move(to: NSPoint(x: 0, y: H / 2)); l.line(to: NSPoint(x: W, y: H / 2)) }
            l.stroke()
        }
        guard m.w > 0 else { return }
        let r = NSRect(x: (m.x - m.w / 2) * W, y: (m.y - m.h / 2) * H, width: m.w * W, height: m.h * H)
        let b = NSBezierPath(rect: r); b.lineWidth = 1.5; b.stroke()
        guard m.handles else { return }
        for (x, y) in [(r.minX, r.minY), (r.maxX, r.minY), (r.minX, r.maxY), (r.maxX, r.maxY)] {
            let k = NSBezierPath(roundedRect: NSRect(x: x - 5, y: y - 5, width: 10, height: 10), xRadius: 2, yRadius: 2)
            NSColor.white.setFill(); k.fill(); k.lineWidth = 1.5; k.stroke()
        }
    }
}

@MainActor private final class Stage {
    static let shared = Stage()
    let player = AVPlayer()
    let view = StageView()
    let marks = MarkView()
    let port = PortView()
    private var shown: Built?
    private var segments: [Segment] = []
    private var generation = 0
    /// 마지막으로 가라고 한 곳. 새로 만드는 동안 옮긴 것도 다 만든 뒤에 그대로 따른다. out이면 결과 영상의 시간이고, 음수는 끝에서부터 센다.
    private var wanted = (time: 0.0, out: false)
    private var place: CMTime {
        let t = wanted.time, end = t < 0 ? seconds(shown?.composition.duration ?? .zero) : 0
        return moment(wanted.out ? max(0, end + t) : output(segments, t))
    }
    var error = ""

    init() { view.player = player; view.controlsStyle = .none; view.allowsVideoFrameAnalysis = false; port.clipsToBounds = true; port.addSubview(view); port.addSubview(marks) }

    func seek(_ t: Double, out: Bool = false) { wanted = (t, out); player.seek(to: place, toleranceBefore: .zero, toleranceAfter: .zero) }
    var time: Double { let o = player.currentTime().seconds; return o.isFinite ? source(segments, o) : 0 }

    /// 빠르기를 바꾼 소리를 뒤에서 만들고, 그 사이에 편집이 바뀌지 않았으면 갈아 끼운다. 막대를 끄는 동안에는 시작하지 않는다.
    private func finish(_ list: [Pace], _ json: Data, _ g: Int) {
        let live = Live(); live.set(true); making?.set(false); making = live
        Task.detached {
            try? await Task.sleep(nanoseconds: 400_000_000)
            var some = false
            for p in list where live.on { some = (try? await p.make { live.on }) != nil || some }
            guard some, live.on else { return }
            await MainActor.run { if g == self.generation { self.load(json, at: self.time) } }
        }
    }
    private final class Live: @unchecked Sendable { private let lock = NSLock(); private var v = false; var on: Bool { lock.withLock { v } }; func set(_ x: Bool) { lock.withLock { v = x } } }
    private var making: Live?

    func load(_ json: Data, at time: Double) {
        generation += 1
        making?.set(false)
        let g = generation
        wanted = (time, false)
        guard let p = Project.load(json), !p.track.isEmpty else { player.replaceCurrentItem(with: nil); shown = nil; segments = []; error = ""; return }
        Task {
            do {
                let b = try await Builder.build(p, maxHeight: 1080, highQuality: false, quick: true)
                guard g == generation else { return }
                error = ""
                defer { if !b.waiting.isEmpty { finish(b.waiting, json, g) } }
                // 자르는 곳과 소리가 그대로면 영상을 갈아 끼우지 않는다(깜박임 방지).
                if let old = shown, let cur = player.currentItem, cur.asset === old.composition, old.composition.tracks.map(\.trackID) == b.composition.tracks.map(\.trackID),
                   old.composition.duration == b.composition.duration, old.video.renderSize == b.video.renderSize, old.key == b.key,
                   old.segments.map({ [$0.start, $0.end] }) == b.segments.map({ [$0.start, $0.end] }), old.sources.map(\.url) == b.sources.map(\.url) {
                    cur.videoComposition = b.video
                    cur.audioMix = b.audioMix
                    segments = b.segments
                    return
                }
                let item = AVPlayerItem(asset: b.composition)
                item.videoComposition = b.video
                item.audioMix = b.audioMix
                let playing = player.rate > 0
                player.replaceCurrentItem(with: item)
                shown = b
                segments = b.segments
                await player.seek(to: place, toleranceBefore: .zero, toleranceAfter: .zero)
                if playing { player.play() }
            } catch {
                guard g == generation else { return }
                self.error = error.localizedDescription
                player.replaceCurrentItem(with: nil); shown = nil
            }
        }
    }
}

/// 창(NSView) 위의 자리(왼쪽 위 기준)에 미리보기를 올린다. x, y, w, h는 그림의 자리고 v로 시작하는 것은 보이는 자리다. 크기가 0이면 감춘다.
@_cdecl("duo_stage_place") public func duoStagePlace(_ parent: UnsafeMutableRawPointer, _ x: Double, _ y: Double, _ w: Double, _ h: Double, _ vx: Double, _ vy: Double, _ vw: Double, _ vh: Double) {
    let box = Unmanaged<NSView>.fromOpaque(parent).takeUnretainedValue()
    MainActor.assumeIsolated {
        let s = Stage.shared, v = s.port
        if v.superview !== box { box.addSubview(v, positioned: .above, relativeTo: nil) }
        v.isHidden = w < 1 || h < 1 || vw < 1 || vh < 1
        // 화면(웹)의 y는 제목줄 아래에서 시작한다. 창 전체를 기준으로 한 자리로 바꾼다.
        let bar = box.window.map { max(0, box.bounds.height - $0.contentLayoutRect.height) } ?? 0
        v.frame = NSRect(x: vx, y: box.isFlipped ? vy + bar : box.bounds.height - bar - vy - vh, width: vw, height: vh)
        let pic = NSRect(x: x - vx, y: y - vy, width: w, height: h)
        s.view.frame = pic
        (s.marks.frame, s.marks.pic) = (v.bounds, pic)
    }
}
/// 고른 것의 테두리. 빈 값이면 지운다.
@_cdecl("duo_stage_mark") public func duoStageMark(_ json: UnsafePointer<CChar>) {
    let m = try? JSONDecoder().decode(MarkView.Mark.self, from: Data(String(cString: json).utf8))
    MainActor.assumeIsolated { Stage.shared.marks.mark = m }
}
/// 결과 영상의 시간으로 옮긴다. 음수면 끝에서부터 센다(아웃트로 보기).
@_cdecl("duo_stage_seek_out") public func duoStageSeekOut(_ t: Double) {
    MainActor.assumeIsolated { Stage.shared.seek(t, out: true) }
}
@_cdecl("duo_stage_load") public func duoStageLoad(_ json: UnsafePointer<CChar>, _ at: Double) {
    let d = Data(String(cString: json).utf8)
    MainActor.assumeIsolated { Stage.shared.load(d, at: at) }
}
@_cdecl("duo_stage_play") public func duoStagePlay(_ on: Bool) {
    MainActor.assumeIsolated {
        let p = Stage.shared.player
        if !on { p.pause(); return }
        if let d = p.currentItem?.duration.seconds, p.currentTime().seconds >= d - 0.05 { p.seek(to: .zero) }
        p.play()
    }
}
@_cdecl("duo_stage_seek") public func duoStageSeek(_ t: Double) {
    MainActor.assumeIsolated { Stage.shared.seek(t) }
}
/// {time(타임라인), out(결과 영상), playing, ready, error}
@_cdecl("duo_stage_state") public func duoStageState() -> UnsafeMutablePointer<CChar>? {
    MainActor.assumeIsolated {
        let s = Stage.shared, t = s.player.currentTime().seconds
        let b = DuoCompositor.boxes, d = s.player.currentItem?.duration.seconds ?? 0, now = s.time
        // 다른 장면(장면 저장 등)을 그린 자리는 주지 않는다.
        let boxes: Any = abs(b.time - now) < 0.2 ? b.boxes.map { ["id": $0.0, "kind": $0.1, "x": Double($0.2.minX), "y": Double($0.2.minY), "w": Double($0.2.width), "h": Double($0.2.height)] as [String: Any] } : NSNull()
        return text(["time": now, "length": d.isFinite ? d : 0, "boxes": boxes, "out": t.isFinite ? t : 0, "playing": s.player.rate > 0, "ready": s.player.currentItem?.status == .readyToPlay, "error": s.error])
    }
}
