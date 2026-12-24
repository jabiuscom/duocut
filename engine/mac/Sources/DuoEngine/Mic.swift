import AVFoundation

/// 목소리를 다듬는 데 쓰는 소리 꺼내기와 마이크 녹음.
enum Mic {
    /// 소리 트랙 하나를 머리글 없는 48kHz 실수(채널이 번갈아)로 쓰고 채널 수를 준다. 긴 녹화도 조금씩 읽어 가며 쓴다.
    static func pcm(_ url: URL, track: Int, to: URL) async throws -> Int {
        let asset = AVURLAsset(url: url), name = url.lastPathComponent.precomposedStringWithCanonicalMapping
        let tracks = try await asset.loadTracks(withMediaType: .audio)
        guard tracks.indices.contains(track) else { throw DuoError("오디오 트랙이 없습니다: \(name)") }
        let t = tracks[track], end = await Real.end(t)   // 끊긴 파일이면 있는 곳까지만 읽는다
        guard end != .zero else { throw DuoError("끊기거나 덜 복사되어 소리가 없는 파일입니다: \(name)") }
        let format = try await t.load(.formatDescriptions).first.flatMap { CMAudioFormatDescriptionGetStreamBasicDescription($0)?.pointee.mChannelsPerFrame } ?? 2
        let channels = min(2, max(1, Int(format))), reader = try AVAssetReader(asset: asset)
        let out = AVAssetReaderTrackOutput(track: t, outputSettings: [
            AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 48000, AVNumberOfChannelsKey: channels,
            AVLinearPCMBitDepthKey: 32, AVLinearPCMIsFloatKey: true, AVLinearPCMIsNonInterleaved: false, AVLinearPCMIsBigEndianKey: false,
        ])
        reader.add(out)
        if let end { reader.timeRange = CMTimeRange(start: .zero, end: end) }
        guard reader.startReading() else { throw DuoError("소리를 풀지 못했습니다: \(name) (까닭: \(reader.error?.localizedDescription ?? "알 수 없음"))") }
        try Data().write(to: to)
        let file = try FileHandle(forWritingTo: to)
        defer { try? file.close() }
        var done = 0   // 지금까지 쓴 표본 수(채널 하나). 소리가 늦게 시작하거나 중간이 비었으면 0으로 채워 시간을 맞춘다
        while let sb = out.copyNextSampleBuffer() {
            guard let bb = CMSampleBufferGetDataBuffer(sb) else { continue }
            let len = CMBlockBufferGetDataLength(bb), at = CMSampleBufferGetPresentationTimeStamp(sb).seconds
            var chunk = Data(count: len)
            _ = chunk.withUnsafeMutableBytes { CMBlockBufferCopyDataBytes(bb, atOffset: 0, dataLength: len, destination: $0.baseAddress!) }
            let gap = at.isFinite ? min(Int((at * 48000).rounded()) - done, 48000 * 3600) : 0
            if gap > 480 { var left = gap; while left > 0 { let n = min(left, 480_000); try file.write(contentsOf: Data(count: n * 4 * channels)); left -= n }; done += gap }
            try file.write(contentsOf: chunk)
            done += len / 4 / channels
        }
        if reader.status == .failed { throw DuoError("소리를 끝까지 읽지 못했습니다: \(name) (까닭: \(reader.error?.localizedDescription ?? "알 수 없음"))") }
        return channels
    }

    private static let lock = NSLock()
    private static var recorder: AVAudioRecorder?

    /// 마이크로 녹음한다. 처음에는 맥이 허락을 묻는다.
    static func start(_ url: URL) async throws {
        guard AVCaptureDevice.default(for: .audio) != nil else { throw DuoError("마이크를 찾지 못했습니다. 마이크가 연결되어 있는지 봐 주세요") }
        guard await AVCaptureDevice.requestAccess(for: .audio) else { throw DuoError("마이크를 쓰도록 허락되지 않았습니다. 시스템 설정 > 개인정보 보호 및 보안 > 마이크에서 DuoCut을 켜 주세요") }
        try begin(url)
    }
    private static func begin(_ url: URL) throws {
        lock.lock(); defer { lock.unlock() }
        guard recorder == nil else { throw DuoError("이미 녹음하고 있습니다") }
        let r = try AVAudioRecorder(url: url, settings: [AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 48000, AVNumberOfChannelsKey: 1, AVLinearPCMBitDepthKey: 16, AVLinearPCMIsFloatKey: false, AVLinearPCMIsBigEndianKey: false])
        r.isMeteringEnabled = true
        guard r.record() else { throw DuoError("녹음을 시작하지 못했습니다. 다른 프로그램이 마이크를 쓰고 있지 않은지 봐 주세요") }
        recorder = r
    }
    /// 녹음한 시간과 지금 소리 크기(0~1)
    static func now() -> (Double, Double)? {
        lock.lock(); defer { lock.unlock() }
        guard let r = recorder else { return nil }
        r.updateMeters()
        return (r.currentTime, max(0, min(1, Double(r.averagePower(forChannel: 0) + 50) / 50)))
    }
    static func stop() throws -> Double {
        lock.lock(); defer { lock.unlock() }
        guard let r = recorder else { throw DuoError("녹음하고 있지 않습니다") }
        recorder = nil
        let t = r.currentTime
        r.stop()
        return t
    }
}
