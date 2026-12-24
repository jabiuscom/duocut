import AVFoundation
import Accelerate
import CoreGraphics

struct DuoError: LocalizedError {
    let text: String
    init(_ t: String) { text = t }
    var errorDescription: String? { text }
}

struct SilenceResult {
    var ranges: [(Double, Double)]
    var threshold: Double
}

enum Analysis {
    static let rate = 8000.0
    static let window = 0.03

    /// 오디오 트랙 하나를 모노 실수 배열로 읽는다. limit(초)이 있으면 거기까지만 읽는다. pick은 트랙이 몇 개인지 받아 몇 번째를 읽을지 정한다.
    static func readAudio(_ url: URL, rate: Double = Analysis.rate, limit: Double? = nil, pick: (Int) -> Int = { _ in 0 }) async throws -> [Float] {
        let asset = AVURLAsset(url: url), name = url.lastPathComponent.precomposedStringWithCanonicalMapping   // 맥의 URL은 한글 이름을 자모로 풀어서 준다
        let tracks = try await asset.loadTracks(withMediaType: .audio), index = pick(tracks.count)
        guard tracks.indices.contains(index) else { throw DuoError("오디오 트랙이 없습니다: \(name)") }
        let reader = try AVAssetReader(asset: asset)
        // 곧바로 8000Hz로 달라고 하면 표본이 조금씩 더 와서 뒤로 갈수록 시간이 늦어진다. 파일마다 다른데, 소리 트랙이 둘인 화면 녹화는 20분쯤에서 0.6초까지 늦었다(재어 본 값).
        // 48000Hz는 어긋나지 않는다. 그렇게 받아 여기서 step분의 1로 줄인다.
        let step = max(1, Int((48000 / rate).rounded())), sieve = lowPass(step), half = sieve.count / 2
        let out = AVAssetReaderAudioMixOutput(audioTracks: [tracks[index]], audioSettings: [
            AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 48000, AVNumberOfChannelsKey: 1,
            AVLinearPCMBitDepthKey: 32, AVLinearPCMIsFloatKey: true,
            AVLinearPCMIsNonInterleaved: false, AVLinearPCMIsBigEndianKey: false,
        ])
        reader.add(out)
        let end = await Real.end(tracks[index])   // 끊긴 파일이면 있는 곳까지만 읽는다
        guard end != .zero else { throw DuoError("끊기거나 덜 복사되어 소리가 없는 파일입니다: \(name)") }
        if limit != nil || end != nil { reader.timeRange = CMTimeRange(start: .zero, end: CMTimeMinimum(limit.map { CMTime(seconds: $0, preferredTimescale: 600) } ?? .positiveInfinity, end ?? .positiveInfinity)) }
        guard reader.startReading() else { throw DuoError("소리를 풀지 못했습니다: \(name) (까닭: \(reader.error?.localizedDescription ?? "알 수 없음"))") }
        // 앞뒤에 0을 채워, k번째 값이 정확히 k/rate초의 소리가 되게 한다.
        let pad = [Float](repeating: 0, count: half)
        var samples: [Float] = [], rest = pad
        func thin() {
            guard rest.count >= sieve.count else { return }
            var small = [Float](repeating: 0, count: (rest.count - sieve.count) / step + 1)
            vDSP_desamp(rest, vDSP_Stride(step), sieve, &small, vDSP_Length(small.count), vDSP_Length(sieve.count))
            samples += small
            rest.removeFirst(small.count * step)
        }
        while let sb = out.copyNextSampleBuffer() {
            guard let bb = CMSampleBufferGetDataBuffer(sb) else { continue }
            let len = CMBlockBufferGetDataLength(bb)
            var chunk = [Float](repeating: 0, count: len / 4)
            chunk.withUnsafeMutableBytes { _ = CMBlockBufferCopyDataBytes(bb, atOffset: 0, dataLength: len, destination: $0.baseAddress!) }
            // 깨진 파일에는 숫자가 아닌 값(NaN)이나 말이 안 되게 큰 값이 들어 있을 수 있다. 하나만 섞여도 뒤의 계산이 모두 망가진다.
            for i in chunk.indices where !(abs(chunk[i]) <= 16) { chunk[i] = chunk[i].isFinite ? (chunk[i] < 0 ? -16 : 16) : 0 }
            rest += chunk
            thin()
        }
        // 읽다가 탈이 나도 끝난 것처럼 멈춘다. 그대로 돌려주면 그 뒤의 말이 모두 무음이 되어 잘려 나간다.
        if reader.status == .failed { throw DuoError("소리를 끝까지 읽지 못했습니다: \(name) (까닭: \(reader.error?.localizedDescription ?? "알 수 없음"))") }
        rest += pad
        thin()
        return samples
    }
    /// 소리 트랙이 몇 개인지. 소리가 없거나 그림인 파일은 0. 읽다가 난 탈과 가려내려고 먼저 센다.
    static func sounds(_ url: URL) async -> Int { (try? await AVURLAsset(url: url).loadTracks(withMediaType: .audio).count) ?? 0 }

    /// 표본을 step분의 1로 줄일 때 쓰는 거르개(창을 씌운 sinc). 줄인 뒤에 담을 수 없는 높은 소리는 낮은 잡음으로 바뀌어 섞이므로(말의 "ㅅ, ㅊ" 소리) 미리 걸러 낸다.
    private static func lowPass(_ step: Int) -> [Float] {
        let half = 16 * step
        let v = (-half...half).map { i -> Double in
            let x = Double.pi * 0.9 * Double(i) / Double(step)
            return (i == 0 ? 1 : sin(x) / x) * (1 + cos(.pi * Double(i) / Double(half + 1)))
        }
        let sum = v.reduce(0, +)
        return v.map { Float($0 / sum) }
    }

    /// 30ms 구간별 소리 크기(dB).
    static func envelopeDB(_ x: [Float]) -> [Float] {
        let n = Int(rate * window)
        guard x.count >= n else { return [] }
        var out = [Float](repeating: -120, count: x.count / n)
        x.withUnsafeBufferPointer { p in
            for i in 0..<out.count {
                var rms: Float = 0
                vDSP_rmsqv(p.baseAddress! + i * n, 1, &rms, vDSP_Length(n))
                out[i] = 20 * log10(rms.isFinite ? max(rms, 1e-7) : 1e-7)
            }
        }
        return out
    }

    /// 말소리가 없는 구간을 찾는다. 말소리 자체가 없으면 nil.
    static func silences(db: [Float], settings: Settings, duration: Double) -> SilenceResult? {
        guard db.count > 10 else { return nil }
        let sorted = db.sorted()
        let floor = Double(sorted[Int(Double(sorted.count) * 0.15)])
        let high = Double(sorted[Int(Double(sorted.count) * 0.95)])
        let thr: Double
        if let t = settings.silenceThresholdDB { thr = t } else {
            guard high - floor >= 8 else { return nil }
            thr = floor + max(6, (high - floor) * 0.3)
        }
        var speech = db.map { Double($0) > thr }
        // 0.1초보다 짧은 소리(딸깍 등)는 말로 치지 않는다.
        var i = 0
        while i < speech.count {
            guard speech[i] else { i += 1; continue }
            var j = i
            while j < speech.count && speech[j] { j += 1 }
            if j - i < 3 { for k in i..<j { speech[k] = false } }
            i = j
        }
        var ranges: [(Double, Double)] = []
        i = 0
        while i < speech.count {
            guard !speech[i] else { i += 1; continue }
            var j = i
            while j < speech.count && !speech[j] { j += 1 }
            let a = Double(i) * window, b = j == speech.count ? duration : Double(j) * window
            if b - a >= settings.silenceMin {
                let s = i == 0 ? 0 : a + settings.silencePad
                let e = j == speech.count ? duration : b - settings.silencePad
                if e - s >= 0.3 { ranges.append((s, e)) }
            }
            i = j
        }
        return SilenceResult(ranges: ranges, threshold: thr)
    }

    /// 두 파일에 같이 녹음된 마이크 소리를 겹쳐 보아 시간 차이를 찾는다.
    /// 결과 offset: 얼굴 시간 = 화면 시간 + offset.
    static func syncOffset(face: [Float], screen: [Float]) -> (offset: Double, confidence: Double)? {
        func half(_ x: [Float]) -> [Float] {
            var o = [Float](repeating: 0, count: x.count / 2)
            for i in 0..<o.count { o[i] = (x[2 * i] + x[2 * i + 1]) / 2 }
            return o
        }
        let a = half(face), b = half(screen), sr = rate / 2
        let L = Int(3 * sr)
        let n = min(a.count, b.count, Int(90 * sr)) - 2 * L
        guard n > Int(2 * sr) else { return nil }
        var best: Float = -.infinity, bestLag = 0, bb: Float = 0, aa: Float = 0
        a.withUnsafeBufferPointer { ap in
            b.withUnsafeBufferPointer { bp in
                vDSP_dotpr(bp.baseAddress! + L, 1, bp.baseAddress! + L, 1, &bb, vDSP_Length(n))
                for lag in -L...L {
                    var v: Float = 0
                    vDSP_dotpr(ap.baseAddress! + L + lag, 1, bp.baseAddress! + L, 1, &v, vDSP_Length(n))
                    if v > best { best = v; bestLag = lag }
                }
                vDSP_dotpr(ap.baseAddress! + L + bestLag, 1, ap.baseAddress! + L + bestLag, 1, &aa, vDSP_Length(n))
            }
        }
        let norm = sqrt(Double(aa) * Double(bb))
        guard norm > 0, norm.isFinite, best.isFinite else { return nil }
        return (Double(bestLag) / sr, Double(best) / norm)
    }

    /// 화면이 얼마나 바뀌는지 일정 간격으로 잰다 (0 = 그대로).
    static func screenActivity(_ url: URL, duration: Double) async -> (step: Double, values: [Float]) {
        let step = duration > 900 ? 2.0 : 1.0, w = 64, h = 36
        let gen = AVAssetImageGenerator(asset: AVURLAsset(url: url))
        gen.maximumSize = CGSize(width: 160, height: 90)
        gen.requestedTimeToleranceBefore = CMTime(seconds: step / 2, preferredTimescale: 600)
        gen.requestedTimeToleranceAfter = CMTime(seconds: step / 2, preferredTimescale: 600)
        // 한꺼번에 부탁한다. 한 장씩 부탁하면 장마다 해독기를 새로 만들어 앞의 온전한 장면부터 다시 읽는다(두 배쯤 느리다).
        let at = stride(from: step / 2, to: duration, by: step).map { CMTime(seconds: $0, preferredTimescale: 600) }
        if at.isEmpty { return (step, []) }   // 0.5초도 안 되는 영상. 한 장도 부탁하지 않으면 맥은 영영 답하지 않는다
        var seen: [CMTimeValue: [UInt8]] = [:]
        for await r in gen.images(for: at) {
            guard let img = try? r.image,
                  let ctx = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w,
                                      space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue) else { continue }
            ctx.draw(img, in: CGRect(x: 0, y: 0, width: w, height: h))
            seen[r.requestedTime.value] = Array(UnsafeBufferPointer(start: ctx.data!.assumingMemoryBound(to: UInt8.self), count: w * h))
        }
        var prev: [UInt8]?
        return (step, at.map { t in
            guard let cur = seen[t.value] else { return 0 }
            defer { prev = cur }
            guard let p = prev else { return 0 }
            var sum = 0
            for i in 0..<cur.count { sum += abs(Int(cur[i]) - Int(p[i])) }
            return Float(sum) / Float(cur.count) / 255
        })
    }
}
