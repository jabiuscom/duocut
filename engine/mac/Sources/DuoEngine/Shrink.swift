import AVFoundation

/// 읽는 곳과 쓰는 곳을 잇는 한 줄기(영상 또는 소리). 저마다 한 곳에서만 돌린다.
private struct Lane: @unchecked Sendable {
    let out: AVAssetReaderOutput, input: AVAssetWriterInput, writer: AVAssetWriter
    /// 압축기가 받을 수 있을 때마다 하나씩 옮긴다. keep은 그 시간의 것을 남길지 정한다.
    func run(_ keep: (Double) -> Bool = { _ in true }) async throws {
        var more = true
        while more {
            while !input.isReadyForMoreMediaData {
                guard writer.status == .writing else { throw writer.error ?? DuoError(Shrink.fail) }
                try await Task.sleep(nanoseconds: 1_000_000)
            }
            more = try autoreleasepool {   // 긴 영상에서 다 쓴 장면이 메모리에 쌓이지 않게
                guard let s = out.copyNextSampleBuffer() else { return false }
                if keep(s.presentationTimeStamp.seconds), !input.append(s) { throw writer.error ?? DuoError(Shrink.fail) }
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
            return Lane(out: mix, input: ain, writer: writer)
        }
        guard reader.startReading() else { throw reader.error ?? DuoError(fail) }
        guard writer.startWriting() else { throw writer.error ?? DuoError(fail) }
        writer.startSession(atSourceTime: .zero)

        do {
            // 압축기는 영상과 소리가 번갈아 와야 다음 것을 받는다. 그래서 두 줄기를 함께 돌린다.
            async let heard: Void? = sound?.run()
            let total = max(0.1, length.seconds)
            // 1초에 30장이 넘는 영상은 30장까지만 남긴다.
            var last = -1.0
            try await Lane(out: frames, input: vin, writer: writer).run { t in
                if t - last < 1.0 / 30 - 0.004 { return false }
                last = t
                progress(min(1, t / total))
                return true
            }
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
