import AVFoundation

/// 내보내기: 그린 장면과 섞은 소리를 직접 읽어 파일에 적는다.
/// 맥의 내보내기(AVAssetExportSession)를 쓰지 않는 까닭: 영상을 겹쳐 읽는 맥의 부품은 멀쩡한 영상에서도 아무 말 없이 멈춰 설 때가 있다.
/// 맥 27.3에서 얼굴이 있는 영상은 장면 5만~10만 개에 한 번꼴이라, 한 시간이 넘는 녹화는 끝까지 가기 어려웠다. (소리를 빼도, 맥에 들어 있는 그리개로 그려도 같았다)
/// 직접 읽어도 멈춰 서기는 하지만, 읽는 곳만 새로 만들어 그 자리부터 이어 갈 수 있다.
enum Export {
    static let fail = "넣은 영상과 소리가 끝까지 재생되는지, 저장할 곳에 자리가 남아 있는지 확인해 주세요"
    /// 있어야 할 장면이 여럿 오지 않았다. 맥의 영상 해독기가 죽었다 살아난 것이면 다시 읽을 때 온다.
    private struct Lost: Error {}
    /// 한 줄기(장면 또는 소리)가 읽는 것과 적는 곳. 시작한 뒤에는 그 줄기에서만 만진다. 읽기를 그만두라고 하는 것만 밖에서 한다.
    private struct Lane: @unchecked Sendable {
        let reader: AVAssetReader, out: AVAssetReaderOutput, input: AVAssetWriterInput, writer: AVAssetWriter
        var painter: DuoCompositor? { (out as? AVAssetReaderVideoCompositionOutput)?.customVideoCompositor as? DuoCompositor }
        func drop() { DispatchQueue.global().async { reader.cancelReading() } }   // 상한 파일을 읽다가 막힌 것은 그만두라고 해도 돌아오지 않는다(재어 본 것). 기다리지 않는다.
    }
    /// 장면을 적는 줄기, 소리를 적는 줄기, 지켜보는 쪽이 함께 보는 것
    private final class State: @unchecked Sendable {
        struct Now {
            var at = CMTime.negativeInfinity, heard = 0.0   // 마지막으로 적은 장면과 소리의 시간
            var turn = 0, drew = false, spoke = false       // 지금 장면을 읽는 줄기의 번호, 장면과 소리를 다 적었는지
            var stop: Error?, end: Error?                   // 장면을 읽다가 그친 까닭(새로 읽어 본다), 더 갈 수 없는 까닭
            func mine(_ t: Int?) -> Bool { end == nil && (t == nil || t == turn) }
        }
        private let lock = NSLock()
        private var now = Now()
        var value: Now { lock.withLock { now } }
        func set<T>(_ f: (inout Now) -> T) -> T { lock.withLock { f(&now) } }
    }

    static func run(_ b: Built, to: URL, patience: Double, hook: (Double) -> Void) async throws {
        let comp = b.composition, size = b.video.renderSize, total = max(0.1, comp.duration.seconds), sounds = comp.tracks(withMediaType: .audio), state = State()
        let writer = try AVAssetWriter(outputURL: to, fileType: .mp4)
        writer.shouldOptimizeForNetworkUse = true   // 영상 정보를 앞에 둔다. 인스타그램이 그렇게 바란다
        // 화면 녹화의 글자가 뭉개지지 않을 만큼: 1080p에 12Mbps쯤, 크기에 비례. 윈도우(windows.rs)와 같다.
        let rate = Int(min(60e6, max(2e6, size.width * size.height * 6)))
        let pictures = AVAssetWriterInput(mediaType: .video, outputSettings: [
            AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: Int(size.width), AVVideoHeightKey: Int(size.height),
            AVVideoColorPropertiesKey: [AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2, AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2, AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2],
            AVVideoCompressionPropertiesKey: [AVVideoAverageBitRateKey: rate, AVVideoProfileLevelKey: AVVideoProfileLevelH264HighAutoLevel, AVVideoExpectedSourceFrameRateKey: 30, AVVideoMaxKeyFrameIntervalDurationKey: 1]])
        let voice = AVAssetWriterInput(mediaType: .audio, outputSettings: [AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: 48000, AVNumberOfChannelsKey: 2, AVEncoderBitRateKey: 192_000])
        for input in sounds.isEmpty ? [pictures] : [pictures, voice] {
            input.expectsMediaDataInRealTime = false
            writer.add(input)
        }

        /// 줄기 하나를 돌린다. 압축기는 장면과 소리가 번갈아 와야 다음 것을 받으므로 둘을 함께 돌린다.
        /// 읽기가 막히면 그 줄기는 영영 묶이므로, 몇 개뿐인 Swift의 줄기를 쓰지 않는다. turn은 장면을 읽는 줄기의 번호이고 소리에는 없다.
        func start(_ l: Lane, turn: Int? = nil, picky: Bool = false) throws {
            l.out.alwaysCopiesSampleData = false
            l.reader.add(l.out)
            guard l.reader.startReading() else { throw l.reader.error ?? DuoError(fail) }
            let painter = l.painter
            DispatchQueue(label: "duocut.export").async {
                var more = true
                while more, state.value.mine(turn), l.writer.status == .writing {
                    guard l.input.isReadyForMoreMediaData else { usleep(turn == nil ? 10_000 : 1_000); continue }
                    more = autoreleasepool {   // 긴 영상에서 다 쓴 장면이 메모리에 쌓이지 않게
                        guard let s = l.out.copyNextSampleBuffer() else { return false }
                        let time = s.presentationTimeStamp
                        return state.set { now in
                            guard now.mine(turn) else { return false }   // 버려진 줄기가 뒤늦게 깨어났다
                            if turn != nil, time <= now.at { return true }   // 새로 읽을 때 조금 앞에서부터 다시 그린 장면
                            if picky, let painter, painter.missed > 2 { now.stop = Lost(); return false }
                            if let painter, painter.bare > 15 { now.end = DuoError("영상에 읽지 못하는 장면이 이어져서 그만두었습니다. 넣은 영상이 끝까지 재생되는지 확인해 주세요."); return false }
                            guard l.writer.status == .writing, l.input.append(s) else { now.end = l.writer.error ?? DuoError(fail); return false }
                            if turn != nil { now.at = time } else { now.heard = time.seconds }
                            return true
                        }
                    }
                }
                state.set { now in
                    guard now.mine(turn), now.stop == nil || turn == nil else { return }
                    if l.writer.status != .writing { now.end = l.writer.error ?? DuoError(fail) }
                    else if l.reader.status == .completed { l.input.markAsFinished(); if turn != nil { now.drew = true } else { now.spoke = true } }
                    else if turn == nil { now.end = l.reader.error ?? DuoError(fail) }
                    else { now.stop = l.reader.error ?? DuoError(fail) }
                }
            }
        }
        var last: Lane?
        /// 장면을 읽기 시작한다. 이미 적은 것이 있으면 그 1초 앞에서부터 그린다. 그래야 오지 않은 장면을 메우려고 들고 있던 앞 장면이나 사람의 모양이, 끊지 않고 그렸을 때와 같아진다.
        func draw(picky: Bool) throws {
            let reader = try AVAssetReader(asset: comp), (at, turn) = state.set { now in (now.turn, now.stop) = (now.turn + 1, nil); return (now.at, now.turn) }
            last?.drop()
            let frames = AVAssetReaderVideoCompositionOutput(videoTracks: comp.tracks(withMediaType: .video), videoSettings: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA])
            frames.videoComposition = b.video
            if at.isNumeric { reader.timeRange = CMTimeRange(start: max(.zero, at - CMTime(value: 1, timescale: 1)), end: comp.duration) }
            let new = Lane(reader: reader, out: frames, input: pictures, writer: writer)
            last = new
            try start(new, turn: turn, picky: picky)
        }

        guard writer.startWriting() else { throw writer.error ?? DuoError(fail) }
        do {
            writer.startSession(atSourceTime: .zero)
            if sounds.isEmpty { state.set { $0.spoke = true } } else {
                let mix = AVAssetReaderAudioMixOutput(audioTracks: sounds, audioSettings: [
                    AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 48000, AVNumberOfChannelsKey: 2, AVLinearPCMBitDepthKey: 16,
                    AVLinearPCMIsFloatKey: false, AVLinearPCMIsNonInterleaved: false, AVLinearPCMIsBigEndianKey: false])
                mix.audioMix = b.audioMix
                try start(Lane(reader: try AVAssetReader(asset: comp), out: mix, input: voice, writer: writer))
            }
            try draw(picky: true)
            var idle = Idle(patience), stood: CMTime?, lost = 0
            while true {
                try? await Task.sleep(nanoseconds: UInt64(Idle.step * 1e9))
                let now = state.value, done = max(0, now.at.seconds)
                hook(min(1, done / total))
                if let e = now.end { throw e }
                if now.drew, now.spoke { break }
                // 새로 읽고도 아직 한 장도 더 나아가지 못했거나 소리만 남았으면 더 해 볼 것이 없다. 긴 녹화의 먼 곳까지 해독하는 중일 수도 있으니 오래 기다리고, 그래도 그대로면 파일 탓이다.
                // 그 밖에는 잠깐만 기다렸다가 새로 읽어 본다. 멈춰 선 것이 아니었더라도 잃는 것이 거의 없다.
                let final = now.drew || stood.map { now.at <= $0 } == true
                idle.limit = final ? patience : patience / 6
                guard let e = now.stop ?? (idle.over(done + now.heard) ? Idle.why : nil) else { continue }
                if e is Lost { lost += 1 } else if final { throw e } else { stood = now.at }
                NSLog("내보내기: %.1f초에서 장면이 오지 않아 그 자리부터 새로 읽습니다 (%@)", done, "\(e)")
                if now.stop != nil { try? await Task.sleep(nanoseconds: 1_000_000_000) }   // 해독기가 죽었으면 다시 살아날 틈을 준다
                idle = Idle(patience)
                try draw(picky: lost < 3)   // 세 번을 새로 읽어도 오지 않는 장면은 바로 앞 장면으로 채운다
            }
            writer.endSession(atSourceTime: comp.duration)
            await writer.finishWriting()
            guard writer.status == .completed else { throw writer.error ?? DuoError(fail) }
            if let n = last?.painter?.missed, n > 0 { NSLog("내보내기: 읽지 못한 장면 %d개는 바로 앞 장면으로 채웠습니다", n) }
        } catch {
            state.set { $0.end = error; if writer.status == .writing { writer.cancelWriting() } }
            last?.drop()
            try? FileManager.default.removeItem(at: to)   // 쓰다 만 파일
            throw error
        }
    }
}
