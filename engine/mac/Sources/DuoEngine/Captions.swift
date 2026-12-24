import AVFoundation
import Speech

/// 맥 내장 음성 인식으로 말을 글자로 옮긴다. 늘 이 컴퓨터 안에서만 한다.
enum Captions {
    /// 말한 구간 하나에서 알아들은 낱말들. 시간은 타임라인 초.
    struct Heard { var end: Double; var words: [(Double, Double, String)] }
    static let rate = 16000.0

    static func authorize() async -> Bool {
        await withCheckedContinuation { c in SFSpeechRecognizer.requestAuthorization { c.resume(returning: $0 == .authorized) } }
    }

    /// 이 언어를 알아듣는 것. 이 컴퓨터 안에서 못 하는 언어는 애플 서버로 소리를 보내야 하는데, 그런 일은 하지 않는다.
    static func recognizer(_ language: String) throws -> SFSpeechRecognizer {
        let name = Locale(identifier: "ko_KR").localizedString(forIdentifier: language) ?? language
        let other = "다른 방법으로는, 이 앱 설정의 AI에서 \"말소리를 글자로\"를 ElevenLabs로 골라 주세요."
        guard let rec = SFSpeechRecognizer(locale: Locale(identifier: language)) else { throw DuoError("맥에 들어 있는 음성 인식은 이 언어를 알아듣지 못합니다: \(name). \(other)") }
        guard rec.supportsOnDeviceRecognition else {
            throw DuoError("이 맥에는 이 언어의 음성 인식 자료가 없습니다: \(name). 소리를 인터넷으로 보내지 않고 이 컴퓨터 안에서만 알아듣기 때문에 그 자료가 있어야 합니다. 시스템 설정 > 키보드 > 받아쓰기에서 이 언어를 더하고, 자료를 다 받은 뒤 다시 해 주세요. \(other)")
        }
        return rec
    }

    /// 말하는 구간마다 따로 인식한다. 긴 소리를 한 번에 넣으면 앞부분이 빠지는 일이 있어서다.
    static func transcribe(_ rec: SFSpeechRecognizer, sound: (Double, Double) -> [Float], regions: [(Double, Double)], progress: @escaping @Sendable (Double) -> Void) async throws -> [Heard] {
        guard rec.isAvailable else { throw DuoError("지금은 맥의 음성 인식을 쓸 수 없습니다. 잠시 뒤에 다시 해 주세요.") }
        let queue = OperationQueue()   // 화면을 그리는 줄(main)을 기다리지 않게
        queue.maxConcurrentOperationCount = 1
        rec.queue = queue
        guard let format = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: rate, channels: 1, interleaved: false) else { throw DuoError("오디오 형식 오류") }
        var out: [Heard] = [], failure: Error?
        for (n, r) in regions.enumerated() {
            let x = sound(r.0, r.1)
            guard x.count > Int(rate * 0.3), let buf = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(x.count)) else { continue }
            buf.frameLength = AVAudioFrameCount(x.count)
            buf.floatChannelData![0].update(from: x, count: x.count)
            let req = SFSpeechAudioBufferRecognitionRequest()
            req.shouldReportPartialResults = false
            req.requiresOnDeviceRecognition = true
            req.addsPunctuation = true
            req.append(buf)
            req.endAudio()
            let (words, error): ([(Double, Double, String)], Error?) = await withCheckedContinuation { c in
                var done = false
                rec.recognitionTask(with: req) { result, error in
                    guard !done, error != nil || result?.isFinal == true else { return }
                    done = true
                    c.resume(returning: (result?.bestTranscription.segments.map { ($0.timestamp, $0.timestamp + $0.duration, $0.substring) } ?? [], error))
                }
            }
            // 말이 없는 구간도 오류(1110)로 알려 온다. 그것은 잘못된 것이 아니다.
            if let e = error as NSError?, !(e.domain == "kAFAssistantErrorDomain" && e.code == 1110) { failure = e }
            out.append(Heard(end: r.1, words: words.compactMap { w in
                let t = w.2.trimmingCharacters(in: .whitespacesAndNewlines)
                return t.isEmpty ? nil : (r.0 + w.0, r.0 + w.1, t)
            }))
            progress(Double(n + 1) / Double(regions.count))
        }
        // 하나라도 알아들었으면 그것을 쓴다. 아무것도 못 알아들었으면 말이 없어서인지, 할 수 없어서인지 알려 준다.
        if let failure, out.allSatisfy({ $0.words.isEmpty }) {
            throw DuoError("맥의 음성 인식이 말소리를 알아듣지 못했습니다. 시스템 설정 > 키보드에서 받아쓰기가 켜져 있는지 확인해 주세요. (까닭: \(failure.localizedDescription))")
        }
        return out
    }
}
