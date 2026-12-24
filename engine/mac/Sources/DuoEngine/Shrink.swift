import AVFoundation

/// 읽는 곳과 쓰는 곳을 잇는 한 줄기(영상 또는 소리). 저마다 한 곳에서만 돌린다.
private struct Lane: @unchecked Sendable {
    let out: AVAssetReaderOutput, input: AVAssetWriterInput, reader: AVAssetReader, writer: AVAssetWriter
    /// 제 실에서 끝까지 돌린다. 읽기는 다른 줄기가 나아갈 때까지 실을 붙잡고 서 있을 수 있다. Swift가 나눠 쓰는 실에서 돌리면,
    /// 코어가 적은 컴퓨터에서는 다른 줄기가 돌 실이 남지 않아 둘 다 영영 멈춘다.
    func run(gap: Double = 0, _ at: @escaping @Sendable (Double) -> Void = { _ in }) async throws {
        try await withCheckedThrowingContinuation { (k: CheckedContinuation<Void, Error>) in
            DispatchQueue(label: "duocut.shrink").async { k.resume(with: Result { try move(gap, at) }) }
        }
    }
    /// 압축기가 받을 수 있을 때마다 하나씩 옮긴다. 앞의 것과 gap초보다 가까운 것은 버린다.
    private func move(_ gap: Double, _ at: (Double) -> Void) throws {
        // 한 줄기가 그만두면 읽기를 거둔다. 그래야 다른 줄기도 기다리다 말고 끝난다.
        func stop() -> Error { reader.cancelReading(); return writer.error ?? reader.error ?? DuoError(Shrink.fail) }
        var more = true, last = -Double.infinity
        while more {
            var waited = 0
            while !input.isReadyForMoreMediaData {
                waited += 1   // 1분 넘게 하나도 받지 않으면 멈춘 것이다. 끝없이 기다리지 않는다
                guard waited < 60_000, writer.status == .writing, reader.status != .cancelled, reader.status != .failed else { throw stop() }
                Thread.sleep(forTimeInterval: 0.001)
            }
            more = try autoreleasepool {   // 긴 영상에서 다 쓴 장면이 메모리에 쌓이지 않게
                guard let s = out.copyNextSampleBuffer() else { return false }
                let t = s.presentationTimeStamp.seconds
                if t - last < gap { return true }
                last = t
                at(t)
                if !input.append(s) { throw stop() }
                return true
            }
        }
        input.markAsFinished()
    }
}

/// 다 만든 영상을 정해 준 크기와 용량(초당 비트)으로 다시 압축한다. 얼마로 할지는 Rust(soft/small.rs)가 정한다.
enum Shrink {
    static let fail = "영상을 작게 만들지 못했습니다"

    /// width·height는 바로 세운 크기다.
    static func run(_ from: URL, to: URL, width: Int, height: Int, video: Int, audio: Int, progress: @escaping @Sendable (Double) -> Void) async throws {
        let asset = AVURLAsset(url: from)
        guard let picture = try await asset.loadTracks(withMediaType: .video).first else { throw DuoError("영상이 아닌 파일입니다: \(from.lastPathComponent)") }
        let sounds = try await asset.loadTracks(withMediaType: .audio), length = try await asset.load(.duration)
        let (natural, turn) = try await picture.load(.naturalSize, .preferredTransform)
        // 누워 저장된 영상은 누운 채로 압축하고, 얼마나 돌려 볼지를 그대로 옮겨 적는다.
        let side = abs(turn.b) > abs(turn.a), w = side ? height : width, h = side ? width : height
        guard w > 0, h > 0, natural.width > 0, natural.height > 0 else { throw DuoError(fail) }

        let reader = try AVAssetReader(asset: asset)
        let frames = AVAssetReaderTrackOutput(track: picture, outputSettings: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange])
        frames.alwaysCopiesSampleData = false
        reader.add(frames)
        // 소리 트랙이 여럿이면 하나로 섞는다.
        let mix = sounds.isEmpty ? nil : AVAssetReaderAudioMixOutput(audioTracks: sounds, audioSettings: [
            AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 48000, AVNumberOfChannelsKey: 2, AVLinearPCMBitDepthKey: 16,
            AVLinearPCMIsFloatKey: false, AVLinearPCMIsNonInterleaved: false, AVLinearPCMIsBigEndianKey: false])
        if let mix { reader.add(mix) }

        let writer = try AVAssetWriter(outputURL: to, fileType: .mp4)
        writer.shouldOptimizeForNetworkUse = true   // 다 받기 전에도 볼 수 있게
        let vin = AVAssetWriterInput(mediaType: .video, outputSettings: [
            AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: w, AVVideoHeightKey: h, AVVideoScalingModeKey: AVVideoScalingModeResize,
            AVVideoColorPropertiesKey: [AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2, AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2, AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2],
            AVVideoCompressionPropertiesKey: [AVVideoAverageBitRateKey: video, AVVideoProfileLevelKey: AVVideoProfileLevelH264HighAutoLevel, AVVideoExpectedSourceFrameRateKey: 30, AVVideoMaxKeyFrameIntervalDurationKey: 5]])
        vin.transform = CGAffineTransform(a: turn.a, b: turn.b, c: turn.c, d: turn.d, tx: turn.tx * CGFloat(w) / natural.width, ty: turn.ty * CGFloat(h) / natural.height)
        vin.expectsMediaDataInRealTime = false
        writer.add(vin)
        let sound = mix.map { mix in
            let ain = AVAssetWriterInput(mediaType: .audio, outputSettings: [AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: 48000, AVNumberOfChannelsKey: 2, AVEncoderBitRateKey: audio])
            ain.expectsMediaDataInRealTime = false
            writer.add(ain)
            return Lane(out: mix, input: ain, reader: reader, writer: writer)
        }
        guard reader.startReading() else { throw reader.error ?? DuoError(fail) }
        guard writer.startWriting() else { throw writer.error ?? DuoError(fail) }
        writer.startSession(atSourceTime: .zero)

        do {
            // 압축기는 영상과 소리가 번갈아 와야 다음 것을 받는다. 그래서 두 줄기를 함께 돌린다.
            async let heard: Void? = sound?.run()
            let total = max(0.1, length.seconds)
            // 1초에 30장이 넘는 영상은 30장까지만 남긴다.
            try await Lane(out: frames, input: vin, reader: reader, writer: writer).run(gap: 1.0 / 30 - 0.004) { progress(min(1, $0 / total)) }
            _ = try await heard
            guard reader.status == .completed else { throw reader.error ?? DuoError(fail) }
            writer.endSession(atSourceTime: length)
            await writer.finishWriting()
            guard writer.status == .completed else { throw writer.error ?? DuoError(fail) }
        } catch {
            reader.cancelReading()
            if writer.status == .writing { writer.cancelWriting() }   // 쓰다 만 파일도 지워 준다
            throw error
        }
    }
}
