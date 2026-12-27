import AVFoundation
import Accelerate
import CryptoKit

/// 빠르기를 바꾼 조각의 소리를 높낮이는 그대로 둔 채 미리 만들어 둔다. 공통 엔진(soft/mix.rs의 Stretch)과 같은 방식이다.
/// 맥에 들어 있는 것(audioTimePitchAlgorithm의 timeDomain·spectral)을 쓰지 않는 까닭: 장면과 소리가 잘게 섞여 적힌 보통의 mp4에서 소리가 밀린다.
/// 16초짜리에서 0.6~1초까지 밀렸다(재어 본 것). varispeed는 정확하지만 목소리가 가늘어진다. 그래서 다 만들 때까지 미리보기에만 쓴다.
struct Pace {
    let track: AVAssetTrack, path: String, index: Int
    let part: CMTimeRange, fit: CMTime, speed: Double
    static let rate = 48000, hop = 960, seek = 600
    private static var dir: URL { Blank.home.appendingPathComponent("pace") }

    /// 만들어 둘 자리. 파일이 바뀌면 이름도 달라진다.
    private var file: URL {
        let a = try? FileManager.default.attributesOfItem(atPath: path)
        let name = "\(path)|\(a?[.size] ?? 0)|\((a?[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0)|\(index)|\(part.start.seconds)|\(part.duration.seconds)|\(fit.seconds)|\(speed)"
        return Self.dir.appendingPathComponent(SHA256.hash(data: Data(name.utf8)).prefix(12).map { String(format: "%02x", $0) }.joined() + ".caf")
    }
    /// 이미 만들어 둔 것
    var ready: String? {
        let f = file
        guard FileManager.default.fileExists(atPath: f.path) else { return nil }
        try? FileManager.default.setAttributes([.modificationDate: Date()], ofItemAtPath: f.path)   // 쓰고 있다는 표시
        return f.path
    }
    /// 없으면 만든다. go가 거짓을 주면 그만둔다.
    func make(_ go: () -> Bool = { true }) async throws -> String {
        if let f = ready { return f }
        let fm = FileManager.default, to = file, tmp = Self.dir.appendingPathComponent(UUID().uuidString + ".caf")
        try fm.createDirectory(at: Self.dir, withIntermediateDirectories: true)
        // 하루 넘게 쓰지 않은 것은 치운다. 없으면 다시 만들면 된다.
        for f in (try? fm.contentsOfDirectory(at: Self.dir, includingPropertiesForKeys: [.contentModificationDateKey])) ?? [] where f.pathExtension == "caf" {
            if let d = try? f.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate, d.timeIntervalSinceNow < -86400 { try? fm.removeItem(at: f) }
        }
        do { try await write(tmp, go) } catch { try? fm.removeItem(at: tmp); throw error }
        if fm.fileExists(atPath: to.path) { try? fm.removeItem(at: tmp) } else { try fm.moveItem(at: tmp, to: to) }
        return to.path
    }

    private func write(_ to: URL, _ go: () -> Bool) async throws {
        let bad = DuoError("소리의 빠르기를 바꾸지 못했습니다: \((path as NSString).lastPathComponent.precomposedStringWithCanonicalMapping)")
        let comp = AVMutableComposition()
        guard let t = comp.addMutableTrack(withMediaType: .audio, preferredTrackID: 1) else { throw bad }
        try t.insertTimeRange(part, of: track, at: .zero)
        let format = try await track.load(.formatDescriptions).first.flatMap { CMAudioFormatDescriptionGetStreamBasicDescription($0)?.pointee.mChannelsPerFrame } ?? 2
        let ch = min(2, max(1, Int(format))), hop = Self.hop, seek = Self.seek, total = Int((fit.seconds * Double(Self.rate)).rounded())
        let reader = try AVAssetReader(asset: comp)
        let out = AVAssetReaderTrackOutput(track: t, outputSettings: [
            AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: Self.rate, AVNumberOfChannelsKey: ch,
            AVLinearPCMBitDepthKey: 32, AVLinearPCMIsFloatKey: true, AVLinearPCMIsNonInterleaved: false, AVLinearPCMIsBigEndianKey: false,
        ])
        reader.add(out)
        guard reader.startReading() else { throw bad }
        let file = try AVAudioFile(forWriting: to, settings: [AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: Self.rate, AVNumberOfChannelsKey: ch, AVLinearPCMBitDepthKey: 16, AVLinearPCMIsFloatKey: false, AVLinearPCMIsBigEndianKey: false],
                                   commonFormat: .pcmFormatFloat32, interleaved: true)
        let room = hop * 256
        guard let sheet = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: AVAudioFrameCount(room)) else { throw bad }

        var buf: [Float] = [], base = 0, done = false   // buf는 base번째 표본부터 이어진 소리(채널이 번갈아)
        /// from번째부터 n개. 파일에 없는 곳은 0이다.
        func read(_ from: Int, _ n: Int) -> [Float] {
            while !done, base + buf.count / ch < from + n {
                guard let sb = out.copyNextSampleBuffer() else { done = true; break }
                guard let bb = CMSampleBufferGetDataBuffer(sb) else { continue }
                let len = CMBlockBufferGetDataLength(bb) / 4, at = sb.presentationTimeStamp.seconds, end = base + buf.count / ch
                let gap = at.isFinite ? Int((at * Double(Self.rate)).rounded()) - end : 0
                if gap > 48 { buf.append(contentsOf: repeatElement(0, count: min(gap, Self.rate * 60) * ch)) }   // 소리가 늦게 시작하거나 중간이 비었다
                let old = buf.count
                buf.append(contentsOf: repeatElement(0, count: len))
                buf.withUnsafeMutableBufferPointer { _ = CMBlockBufferCopyDataBytes(bb, atOffset: 0, dataLength: len * 4, destination: $0.baseAddress! + old) }
            }
            var x = [Float](repeating: 0, count: n * ch)
            let a = max(from, base), b = min(from + n, base + buf.count / ch)
            if a < b { x.replaceSubrange((a - from) * ch..<(b - from) * ch, with: buf[(a - base) * ch..<(b - base) * ch]) }
            return x
        }
        func one(_ x: [Float]) -> [Float] {
            guard ch == 2 else { return x }
            return (0..<x.count / 2).map { x[$0 * 2] + x[$0 * 2 + 1] }
        }
        let ramp = (0..<hop).map { Float(0.5 - 0.5 * cos(Double.pi * (Double($0) + 0.5) / Double(hop))) }
        var start = 0, k = 0, filled = 0
        while k * hop < total {
            if k % 256 == 0, !go() { throw CancellationError() }
            let want = Int((Double(k * hop) * speed).rounded())
            var piece = [Float]()
            if k == 0 { piece = read(0, hop) } else {
                let tail = read(start + hop, hop), near = read(want - seek, hop + 2 * seek), a = one(tail), b = one(near)
                func fit(_ d: Int, _ skip: Int) -> Float {
                    var xy: Float = 0, yy: Float = 0
                    b.withUnsafeBufferPointer { p in
                        vDSP_dotpr(a, vDSP_Stride(skip), p.baseAddress! + d, vDSP_Stride(skip), &xy, vDSP_Length(hop / skip))
                        vDSP_dotpr(p.baseAddress! + d, vDSP_Stride(skip), p.baseAddress! + d, vDSP_Stride(skip), &yy, vDSP_Length(hop / skip))
                    }
                    return xy / (yy + 1e-6).squareRoot()
                }
                // 앞에 놓은 것이 그대로 이어졌다면 났을 소리(tail)와 가장 닮은 자리. 성기게 찾고 그 둘레만 자세히 본다.
                func best(_ l: StrideThrough<Int>, _ skip: Int, _ first: Int) -> Int {
                    var m = (first, fit(first, skip))
                    for d in l { let x = fit(d, skip); if x > m.1 { m = (d, x) } }
                    return m.0
                }
                let rough = best(stride(from: 0, through: 2 * seek, by: 4), 4, seek)
                let d = best(stride(from: max(0, rough - 4), through: min(2 * seek, rough + 4), by: 1), 1, rough)
                piece = [Float](repeating: 0, count: hop * ch)
                for i in 0..<hop { for c in 0..<ch { let x = tail[i * ch + c]; piece[i * ch + c] = x + (near[(d + i) * ch + c] - x) * ramp[i] } }
                start = want - seek + d
                let old = min(want - seek - base, buf.count / ch)
                if old > Self.rate * 4 { buf.removeFirst(old * ch); base += old }
            }
            let n = min(hop, total - k * hop)
            piece.withUnsafeBufferPointer { sheet.floatChannelData![0].advanced(by: filled * ch).update(from: $0.baseAddress!, count: n * ch) }
            filled += n; k += 1
            if filled + hop > room || k * hop >= total { sheet.frameLength = AVAudioFrameCount(filled); try file.write(from: sheet); filled = 0 }
        }
        if reader.status == .failed { throw bad }
        reader.cancelReading()
    }
}
