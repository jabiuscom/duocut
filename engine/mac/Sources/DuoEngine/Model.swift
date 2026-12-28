import Foundation

/// 화면 구성: 화면만, 화면 위에 작은 얼굴, 얼굴 크게.
enum Layout: String, Codable {
    case screenOnly, pip, faceFull
}

enum Kind: String, Codable {
    case sync, cut, layout
    case caption, text, effect, image, sound   // 타임라인에 올리는 레이어
    case speed   // 그 구간을 빠르게(느리게) 돌린다. 빠르기는 scale이고, volume이 0이면 그동안 영상의 소리를 끈다
    /// 검토 목록에 나오는 종류. 레이어는 타임라인에서 바로 다룬다.
    var reviewable: Bool { self == .sync || self == .cut || self == .layout }
}

enum Effect: String, Codable {
    case zoom, mono, vivid, warm, blur
}

/// 끌어다 놓거나 고른 파일의 종류.
enum MediaFile {
    static let videos: Set<String> = ["mov", "mp4", "m4v"]
    static func isVideo(_ path: String) -> Bool { videos.contains((path as NSString).pathExtension.lowercased()) }
}

/// 자막 모양.
enum CaptionStyle: String, Codable {
    case box, plain, outline, color, bar, neon, karaoke, word, pop
    /// 말하는 흐름에 맞춰 모양이 바뀌는 스타일인가.
    var timed: Bool { self == .karaoke || self == .word || self == .pop }
}

/// 자막 글자를 단어로 나눈다. *별표*로 감싼 말은 강조한다.
enum CaptionText {
    struct Word: Equatable { var text: String; var emph: Bool; var sep: String }
    static let colors: [(name: String, r: Double, g: Double, b: Double)] = [
        ("yellow", 1, 0.86, 0.1), ("teal", 0.13, 0.8, 0.84), ("pink", 1, 0.36, 0.62), ("green", 0.38, 0.95, 0.42), ("orange", 1, 0.56, 0.12), ("white", 1, 1, 1),
    ]
    static func rgb(_ name: String) -> (r: Double, g: Double, b: Double) {
        let c = colors.first { $0.name == name } ?? colors[0]
        return (c.r, c.g, c.b)
    }
    static func parse(_ raw: String) -> [Word] {
        var out: [Word] = [], cur = "", emph = false, curEmph = false
        func flush(_ sep: String) {
            if cur.isEmpty { if !out.isEmpty { out[out.count - 1].sep += sep }; return }
            out.append(Word(text: cur, emph: curEmph, sep: sep)); cur = ""
        }
        for ch in raw {
            if ch == "*" { flush(""); emph.toggle(); continue }
            if ch == " " || ch == "\n" { flush(String(ch)); continue }
            if cur.isEmpty { curEmph = emph }
            cur.append(ch)
        }
        flush("")
        return out
    }
    /// 구간의 f(0~1) 지점까지 말한 단어 수. 글자 수에 비례해 나눈다.
    static func spoken(_ words: [Word], _ f: Double) -> Int {
        let total = Double(max(1, words.reduce(0) { $0 + max(1, $1.text.count) }))
        var acc = 0.0, n = 0
        for w in words { if acc / total <= f * 1.06 { n += 1 }; acc += Double(max(1, w.text.count)) }
        return max(1, n)
    }
}

/// 글자나 이미지를 놓는 자리.
enum Place: String, Codable {
    case top, center, bottom, topLeft, topRight, bottomLeft, bottomRight
    /// 여러 줄인 글자를 어느 쪽에 맞춰 쓰나: -1 왼쪽, 0 가운데, 1 오른쪽
    var side: Int { switch self { case .topLeft, .bottomLeft: -1; case .topRight, .bottomRight: 1; default: 0 } }
}
enum Status: String, Codable { case pending, accepted, rejected }

/// 모든 편집은 "제안" 하나로 표현한다. 자동 분석도, 직접 지시도 같은 형태다.
/// 시간은 전부 원본 화면 영상 기준 초.
struct Proposal: Codable, Identifiable, Equatable {
    var id = String(UUID().uuidString.prefix(8)).lowercased()
    var kind: Kind
    var status: Status = .pending
    var origin = "auto"          // auto | manual
    var start = 0.0
    var end = 0.0
    var layout: Layout?
    var offset: Double?          // sync: 얼굴 시간 = 화면 시간 + offset
    var note = ""
    // 레이어용. 새 항목은 전부 선택값이라 예전 저장 파일도 그대로 읽힌다.
    var text: String?
    var effect: Effect?
    var path: String?            // image: 파일 경로
    var place: Place?
    var scale: Double?           // 글자·이미지 크기 배율, 확대 효과의 배율
    var style: String?           // 자막·제목 모양 (CaptionStyle). 없으면 전체 설정을 따른다
    var x: Double?               // 화면에서 직접 끌어 놓은 가운데 위치 (0~1, 왼쪽 위가 0). 있으면 place보다 먼저다.
    var y: Double?
    var volume: Double?          // sound: 소리 크기 0~2 (없으면 1)
    var trim: Double?            // 영상 레이어: 파일의 앞에서 건너뛰는 초
    var fade: Double?            // 나타나고 사라지는 데 걸리는 초 (없으면 종류마다 정해 둔 값, 0이면 바로)
    var voice: Voiced?           // sound: 다듬거나 바꾼 목소리. 있으면 path 대신 낸다
    var cam: Int?                // layout: 보여 줄 카메라. 없으면 0번(얼굴 영상)
    /// 거절된 것만 결과에서 빠진다. 대기 중인 제안은 미리보기에 반영된다.
    var active: Bool { status != .rejected }
}

extension Settings {
    var captionLook: CaptionStyle { CaptionStyle(rawValue: captionStyle ?? "") ?? (captionBox ? .box : .plain) }

    /// 작은 얼굴이 놓이는 자리 (화면에 대한 비율, 가운데 기준, y는 위에서부터).
    func pipBox(faceAspect: Double, frameAspect: Double) -> (x: Double, y: Double, w: Double, h: Double) {
        let h = pipScale, w = h * faceAspect / max(0.01, frameAspect)
        let m = removeBackground ? 0.01 : 0.02
        let dx = pipLeft ? m + w / 2 : 1 - m - w / 2
        let dy = removeBackground ? 1 - h / 2 : 1 - 0.02 * frameAspect - h / 2
        return (pipX ?? dx, pipY ?? dy, w, h)
    }
}

struct Settings: Codable, Equatable {
    var removeBackground = true
    var silenceMin = 1.0             // 이보다 긴 무음만 자른다
    var silencePad = 0.2             // 말 앞뒤로 남기는 여유
    var silenceThresholdDB: Double?  // nil이면 자동
    var defaultLayout = Layout.pip
    var pipScale = 0.36
    var pipLeft = false
    var faceFlip = false             // 얼굴 좌우 반전
    var pipX: Double?                // 얼굴을 끌어 옮긴 자리(가운데 기준, 0~1). 없으면 구석
    var pipY: Double?                // 위에서부터 0~1
    var layoutTransition = 0.35      // 화면 구성이 바뀔 때 움직이는 시간(초). 0이면 바로 바뀜
    var cutStyle = "none"            // none | fade | punch(컷마다 살짝 확대)
    var captionSize = 1.0
    var captionBox = true
    var captionStyle: String?        // CaptionStyle. 없으면 captionBox를 따른다(예전 저장 파일)
    var captionAccent = "yellow"     // 강조 색
    var captionPlace = Place.bottom
    var musicPath: String?
    var introPath: String?           // 맨 앞에 붙이는 영상
    var outroPath: String?           // 맨 뒤에 붙이는 영상
    var musicVolume = 0.15
    var micVolume = 1.0              // 화면 영상의 말소리(마이크)
    var keepActiveSilence = true     // 말이 없어도 화면이 움직이는 곳은 자르지 않는다
    var systemVolume = 1.0           // 화면 영상의 나머지 소리(컴퓨터에서 나는 소리)
    var musicDuck = false            // 말하는 동안 배경 음악을 줄인다. 어디서 얼마나 줄일지는 Rust가 정해 준다(Project.duck)
    var fill = 0.0                   // 화면과 모양이 다른 영상을 얼마나 키워 넣나. 0 = 다 보이게, 1 = 꽉 차게
    var swapAudio = false            // 말소리가 2번 소리 트랙에 들어 있다(보통은 1번)

    /// 소리 트랙이 count개인 파일에서 말소리가 든 트랙(0부터). 하나뿐이면 그것이 말소리다.
    func voiceTrack(_ count: Int) -> Int { swapAudio && count > 1 ? 1 : 0 }

    /// 저장 파일에 없는 설정은 기본값으로 채워 읽는다.
    static func lenient(_ saved: Any?) -> Settings {
        guard var base = (try? JSONSerialization.jsonObject(with: JSONEncoder().encode(Settings()))) as? [String: Any] else { return Settings() }
        for (k, v) in saved as? [String: Any] ?? [:] { base[k] = v }
        return (try? JSONDecoder().decode(Settings.self, from: JSONSerialization.data(withJSONObject: base))) ?? Settings()
    }
}

struct Segment: Equatable {
    var start: Double
    var end: Double
    var layout: Layout
    var outStart: Double
    var afterCut = false     // 이 조각 앞에서 잘렸다
    var beforeCut = false    // 이 조각 뒤에서 잘렸다
    var clip = 0             // track의 몇 번째 영상에서 왔는지
    var run = 0              // 몇 번째 이어진 덩어리인지 (컷 확대에 쓴다)
    var speed = 1.0          // 돌리는 빠르기
    var mute = false         // 그동안 영상의 소리를 끈다
    var cam = 0              // 얼굴 자리에 보여 줄 카메라
    /// 결과 영상에서의 길이
    var outLength: Double { (end - start) / speed }
}

/// 타임라인에 이어 붙인 영상 하나. start~end는 그 파일 안에서 쓰는 구간(초).
/// 타임라인 시간은 이 영상들을 순서대로 이어 놓은 시간이고, 모든 편집 항목은 타임라인 시간을 쓴다.
struct Clip: Codable, Identifiable, Equatable {
    var id = String(UUID().uuidString.prefix(8)).lowercased()
    var path: String
    var face: String?
    var start = 0.0
    var end = 0.0
    var offset: Double?          // 얼굴 시간 = 화면 시간 + offset. 없으면 0 (처음 연 녹화는 싱크 제안을 따른다)
    var volume: Double?          // 이 영상의 소리 크기 (없으면 1)
    var voice: Voiced?           // 다듬거나 바꾼 목소리. 이 파일의 말소리 트랙 대신 낸다
    var cams: [Cam]?             // 함께 찍은 다른 카메라들. 얼굴 영상이 0번 카메라고 cams[i]가 i+1번이다
    var length: Double { max(0, end - start) }
    /// n번 카메라의 파일
    func camPath(_ n: Int) -> String? { n == 0 ? face : cams.flatMap { n > 0 && n <= $0.count ? $0[n - 1].path : nil } }
    /// 얼굴로 쓰는 카메라. 얼굴 영상이 없으면 첫 카메라다.
    var firstCam: Int? { face != nil ? 0 : cams?.isEmpty == false ? 1 : nil }
    var name: String { Blank.hex(path) != nil ? "빈 화면" : (path as NSString).lastPathComponent }
}

/// 함께 찍은 카메라 하나. offset은 카메라 시간 − 화면 시간(얼굴의 싱크와 같은 뜻)이다.
struct Cam: Codable, Equatable {
    var path: String
    var offset = 0.0
    var name: String?
}

/// 다듬거나 바꾼 목소리: 만들어 둔 파일(시간은 원래 파일과 같다)과 만든 방법. track은 원래 파일에서 몇 번째 소리 트랙이었는지다.
struct Voiced: Codable, Equatable {
    var path: String
    var track = 0
    var denoise = false
    var clear = false
    var even = false
    var effect: String?
    var there: Bool { FileManager.default.fileExists(atPath: path) }   // 없으면 원래 소리를 낸다
}

/// 영상을 옮기고 나눌 때 쓰는 조각. base는 이 영상의 첫 장면이 예전 타임라인에서 있던 시간, lo~hi는 따라올 항목의 범위.
struct Piece {
    var clip: Clip
    var base: Double?
    var lo = 0.0
    var hi = 0.0
}

/// 복사해 둔 것. 시간은 복사한 구간의 시작이 0이다.
struct Clipboard {
    var clips: [Clip] = []
    var items: [Proposal] = []
    var length = 0.0
}

extension Project {
    /// 이어 붙인 영상들. 하나만 연 프로젝트는 그 녹화 전체가 유일한 영상이다.
    var track: [Clip] {
        if let c = clips, !c.isEmpty { return c }
        if standalone { return [] }   // 아직 아무것도 넣지 않은 새 프로젝트
        return [Clip(id: "main", path: screenPath, face: facePath, start: 0, end: duration)]
    }
    var hasFace: Bool { track.contains { $0.firstCam != nil } }
    /// 영상마다 타임라인에서 시작하는 시간.
    var clipStarts: [Double] {
        var t = 0.0
        return track.map { c in defer { t += c.length }; return t }
    }
    func clipIndex(at t: Double) -> Int { clipStarts.lastIndex { $0 <= t + 0.0005 } ?? 0 }
    func faceOffset(_ c: Clip) -> Double { c.offset ?? (c.path == screenPath ? syncOffset : 0) }
    /// n번 카메라의 파일과 싱크(카메라 시간 − 화면 시간)
    func cam(_ c: Clip, _ n: Int) -> (path: String, offset: Double)? { c.camPath(n).map { ($0, n == 0 ? faceOffset(c) : c.cams![n - 1].offset) } }

    /// 지금 영상들을 주어진 시간에서 나눈 조각들.
    func pieces(splitAt times: [Double] = []) -> [Piece] {
        var out: [Piece] = []
        for (c, a) in zip(track, clipStarts) {
            let b = a + c.length
            let pts = [a] + times.filter { $0 > a + 0.05 && $0 < b - 0.05 }.sorted() + [b]
            for i in 0..<(pts.count - 1) where pts[i + 1] - pts[i] > 0.001 {
                var n = c
                if i > 0 { n.id = Clip(path: "").id }
                n.start = c.start + pts[i] - a
                n.end = c.start + pts[i + 1] - a
                out.append(Piece(clip: n, base: pts[i], lo: pts[i], hi: pts[i + 1]))
            }
        }
        return out
    }

    /// 영상 순서를 바꾸고, 그 위에 있던 자막·자르기·효과 등을 영상과 함께 옮긴다.
    mutating func arrange(_ pieces: [Piece]) {
        var starts: [Double] = [], t = 0.0
        for p in pieces { starts.append(t); t += p.clip.length }
        var moved: [Proposal] = []
        for q in proposals {
            if q.kind == .sync { moved.append(q); continue }
            var parts: [(a: Double, b: Double, old: Double, oldEnd: Double)] = []
            for (p, ns) in zip(pieces, starts) {
                guard let base = p.base else { continue }
                let len = p.clip.length, lo = max(p.lo, base), hi = min(p.hi, base + len)
                if q.kind == .sound {
                    // 소리는 나누지 않는다. 시작한 곳을 따라 통째로 움직인다.
                    if q.start >= lo - 0.0005, q.start < hi - 0.0005 {
                        let a = ns + q.start - base
                        parts.append((a, min(t, a + q.end - q.start), q.start, q.end))
                    }
                    continue
                }
                let a = max(q.start, lo), b = min(q.end, hi)
                guard b - a > 0.02 else { continue }
                if let l = parts.last, abs(l.b - (ns + a - base)) < 0.001, abs(l.oldEnd - a) < 0.001 {
                    parts[parts.count - 1].b = ns + b - base
                    parts[parts.count - 1].oldEnd = b
                } else { parts.append((ns + a - base, ns + b - base, a, b)) }
            }
            for (i, r) in parts.enumerated() where r.b - r.a >= 0.05 {
                var n = q
                if i > 0 { n.id = Proposal(kind: q.kind).id }
                n.start = r.a; n.end = r.b
                if q.kind == .image, r.old - q.start > 0.001 { n.trim = (q.trim ?? 0) + r.old - q.start }
                moved.append(n)
            }
        }
        clips = pieces.map(\.clip)
        duration = t
        proposals = moved
    }

    /// t에 끼워 넣는다. 영상 한가운데면 그 영상을 나눈다.
    mutating func insert(_ new: [Clip], at t: Double) {
        var ps = pieces(splitAt: [t])
        // 경계에 아주 가까우면 가까운 쪽 경계에 넣는다.
        let i = ps.firstIndex { ($0.lo + $0.hi) / 2 > t } ?? ps.count
        ps.insert(contentsOf: new.map { Piece(clip: $0) }, at: i)
        arrange(ps)
    }
    mutating func removeRange(_ a: Double, _ b: Double) {
        arrange(pieces(splitAt: [a, b]).filter { !(($0.lo + $0.hi) / 2 > a && ($0.lo + $0.hi) / 2 < b) })
    }
    mutating func moveRange(_ a: Double, _ b: Double, to t: Double) {
        guard t <= a || t >= b else { return }
        let ps = pieces(splitAt: [a, b, t])
        func mid(_ p: Piece) -> Double { (p.lo + p.hi) / 2 }
        let picked = ps.filter { mid($0) > a && mid($0) < b }
        var rest = ps.filter { !(mid($0) > a && mid($0) < b) }
        rest.insert(contentsOf: picked, at: rest.firstIndex { mid($0) > t } ?? rest.count)
        arrange(rest)
    }
    func copyRange(_ a: Double, _ b: Double) -> Clipboard {
        // 구간만 남긴 사본을 만들어 그대로 담는다.
        var c = self
        c.arrange(pieces(splitAt: [a, b]).filter { ($0.lo + $0.hi) / 2 > a && ($0.lo + $0.hi) / 2 < b })
        return Clipboard(clips: c.track, items: c.proposals.filter { $0.kind != .sync }, length: c.duration)
    }
    mutating func paste(_ board: Clipboard, at t: Double) {
        var at = min(duration, max(0, t))
        if !board.clips.isEmpty {
            let ps = pieces(splitAt: [at])
            at = ps.first { ($0.lo + $0.hi) / 2 > at }?.lo ?? duration
            insert(board.clips.map { c in var n = c; n.id = Clip(path: "").id; return n }, at: at)
        }
        for q in board.items {
            var n = q
            n.id = Proposal(kind: q.kind).id
            n.start = min(duration, q.start + at); n.end = min(duration, q.end + at)
            if n.end - n.start >= 0.05 { proposals.append(n) }
        }
    }
    /// 파일 안에서 쓰는 구간을 바꾼다.
    mutating func trim(_ id: String, start: Double, end: Double) {
        var ps = pieces()
        guard let i = ps.firstIndex(where: { $0.clip.id == id }), let base = ps[i].base else { return }
        ps[i].base = base + start - ps[i].clip.start
        ps[i].clip.start = start
        ps[i].clip.end = end
        arrange(ps)
    }
}

struct Project: Codable, Equatable {
    var screenPath: String
    var facePath: String?
    var duration = 0.0
    var faceDuration = 0.0
    var settings = Settings()
    var proposals: [Proposal] = []
    var clips: [Clip]?           // 여러 영상을 이어 붙였을 때만 있다
    var title: String?           // 직접 붙인 이름
    var canvas: [Int]?           // 화면 크기 [가로, 세로]. 없으면 처음 연 영상을 따른다
    var quality: Int?            // 고른 해상도(짧은 쪽): 1080이나 2160. 없으면 위의 크기 그대로
    var background: String?      // 빈 화면의 색
    var words: [String: [Spoken]]?   // 대본: 파일마다 알아들은 낱말
    var duck: [[Double]]?        // 음악을 줄이는 곡선 [[결과 시간, 배율]]. 저장하지 않고 Rust가 그때그때 셈해서 준다

    /// 예전 버전이 저장한 파일도 읽는다.
    static func load(_ data: Data) -> Project? {
        guard var o = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else { return nil }
        let settings = Settings.lenient(o["settings"])
        o["settings"] = nil
        // 항목은 하나씩 읽는다. 하나가 깨졌다고(모르는 종류 등) 편집 전체를 버리지 않는다.
        let items = (o["proposals"] as? [Any] ?? []).compactMap { item -> Proposal? in
            guard let d = try? JSONSerialization.data(withJSONObject: item) else { return nil }
            return try? JSONDecoder().decode(Proposal.self, from: d)
        }
        let clips = (o["clips"] as? [Any] ?? []).compactMap { item -> Clip? in
            guard let d = try? JSONSerialization.data(withJSONObject: item) else { return nil }
            return try? JSONDecoder().decode(Clip.self, from: d)
        }
        let words = (o["words"] as? [String: Any])?.compactMapValues { v -> [Spoken]? in
            guard let d = try? JSONSerialization.data(withJSONObject: v) else { return nil }
            return try? JSONDecoder().decode([Spoken].self, from: d)
        }
        o["proposals"] = nil; o["clips"] = nil; o["words"] = nil
        struct Shell: Codable { var screenPath: String; var facePath: String?; var duration: Double; var faceDuration: Double; var title: String?; var canvas: [Int]?; var quality: Int?; var background: String? }
        guard let d = try? JSONSerialization.data(withJSONObject: o), let sh = try? JSONDecoder().decode(Shell.self, from: d) else { return nil }
        return Project(screenPath: sh.screenPath, facePath: sh.facePath, duration: clips.isEmpty ? sh.duration : clips.reduce(0) { $0 + $1.length },
                       faceDuration: sh.faceDuration, settings: settings, proposals: items, clips: clips.isEmpty ? nil : clips, title: sh.title,
                       canvas: sh.canvas.flatMap { $0.count == 2 && $0.allSatisfy { (64...8192).contains($0) } ? $0 : nil }, quality: sh.quality.flatMap { [1080, 2160].contains($0) ? $0 : nil }, background: sh.background, words: words,
                       duck: (o["duck"] as? [[Double]])?.filter { $0.count == 2 })
    }

    /// 타임라인 레이어(자막·제목·효과·이미지) 가운데 쓰이는 것.
    var layers: [Proposal] { proposals.filter { !$0.kind.reviewable && $0.kind != .speed && $0.active && $0.end > $0.start } }

    var syncOffset: Double {
        proposals.last { $0.kind == .sync && $0.active }?.offset ?? 0
    }

    var cuts: [(Double, Double)] {
        let raw = proposals.filter { $0.kind == .cut && $0.active }
            .map { (min(duration, max(0, $0.start)), min(duration, max(0, $0.end))) }.filter { $0.1 > $0.0 }.sorted { $0.0 < $1.0 }
        var out: [(Double, Double)] = []
        for c in raw {
            if let l = out.last, c.0 <= l.1 { out[out.count - 1].1 = max(l.1, c.1) } else { out.append(c) }
        }
        return out
    }

    /// 그 시간의 구성과 카메라. 둘은 같은 제안이 정한다. 그 영상에 없는 카메라면 얼굴 영상을, 얼굴 영상도 없으면 첫 카메라를 쓴다.
    func layout(at t: Double) -> (layout: Layout, cam: Int) {
        let track = track, i = clipIndex(at: t)
        guard i < track.count, let first = track[i].firstCam else { return (.screenOnly, 0) }
        var result = settings.defaultLayout, cam = 0
        // 자동 제안 위에 직접 지시가 덮어쓴다.
        for origin in ["auto", "manual"] {
            for p in proposals where p.kind == .layout && p.active && (p.origin == "manual") == (origin == "manual") {
                if t >= p.start && t < p.end, let l = p.layout { (result, cam) = (l, p.cam ?? 0) }
            }
        }
        return (result, track[i].camPath(cam) != nil ? cam : first)
    }

    /// 자르기와 화면 구성을 반영한 최종 조각들.
    func segments() -> [Segment] {
        var keeps: [(Double, Double)] = []
        var cursor = 0.0
        for c in cuts {
            if c.0 > cursor { keeps.append((cursor, c.0)) }
            cursor = max(cursor, c.1)
        }
        if cursor < duration { keeps.append((cursor, duration)) }

        let track = track, starts = clipStarts
        let paces = proposals.filter { $0.kind == .speed && $0.active }
        /// 그 시간의 빠르기. 겹치면 나중에 넣은 것을 따른다.
        func pace(_ t: Double) -> (speed: Double, mute: Bool) {
            guard let p = paces.last(where: { t >= $0.start && t < $0.end }) else { return (1, false) }
            return (min(8, max(0.25, p.scale ?? 1)), (p.volume ?? 1) <= 0)
        }
        let marks = proposals.filter { ($0.kind == .layout || $0.kind == .speed) && $0.active }.flatMap { [$0.start, $0.end] } + starts
        var out: [Segment] = []
        var outCursor = 0.0
        var run = 0
        for (n, k) in keeps.enumerated() {
            let first = out.count
            if n > 0 { run += 1 }
            let pts = ([k.0, k.1] + marks.filter { $0 > k.0 && $0 < k.1 }).sorted()
            for i in 0..<(pts.count - 1) {
                let a = pts[i], b = pts[i + 1]
                guard b - a >= 0.05 else { continue }
                let l = layout(at: (a + b) / 2), c = clipIndex(at: (a + b) / 2), v = pace((a + b) / 2)
                if let last = out.last, last.layout == l.layout, last.cam == l.cam, last.clip == c, last.speed == v.speed, last.mute == v.mute, abs(last.end - a) < 0.0005 {
                    out[out.count - 1].end = b
                } else {
                    var seg = Segment(start: a, end: b, layout: l.layout, outStart: outCursor, clip: c, run: run, speed: v.speed, mute: v.mute, cam: l.cam)
                    if out.count > first, let last = out.last, last.clip != c {
                        // 다른 영상으로 넘어가는 곳은 컷이다. 같은 파일을 나누기만 한 곳은 이어진 것으로 본다.
                        let x = track[last.clip], y = track[c]
                        if x.path != y.path || abs(x.end - y.start) > 0.002 {
                            run += 1
                            seg.run = run; seg.afterCut = true
                            out[out.count - 1].beforeCut = true
                        }
                    }
                    out.append(seg)
                }
                outCursor += (b - a) / v.speed
            }
            if out.count > first {
                if n > 0 { out[first].afterCut = true }
                if n < keeps.count - 1 { out[out.count - 1].beforeCut = true }
            }
        }
        return out
    }
}
