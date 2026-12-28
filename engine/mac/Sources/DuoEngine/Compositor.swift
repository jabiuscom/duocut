import AVFoundation
import CoreImage
import CoreImage.CIFilterBuiltins
import Vision
import CoreText

extension CMTime {
    /// 초를 1/600초 단위의 가장 가까운 때로 바꾼다.
    /// CMTime(seconds:)는 우수리를 버린다. 그러면 조각의 끝이 조금씩 짧아져, 조각이 많은 영상은 뒤로 갈수록 화면이 한 장씩 어긋나고 끝 장이 빠진다.
    static func near(_ s: Double) -> CMTime { s.isFinite ? CMTime(value: CMTimeValue((s * 600).rounded()), timescale: 600) : CMTime(seconds: s, preferredTimescale: 600) }
}

/// 얼굴 자리 말고 더 띄우는 작은 화면 하나. id가 없으면 그 영상 자신이고, from은 앞 조각에서의 자리와 크기다(있으면 거기서부터 움직인다). 윈도우 엔진(soft/plan.rs)의 Pane과 같다.
struct Pane {
    let window: Window, from: Window?
    let id: CMPersistentTrackID?, turn: CGImagePropertyOrientation, plain: Bool
}

/// 그림째로 넘어가는 동안 함께 그리는 앞 조각. 앞 조각의 소스들을 그 끝에서부터 length초 더 이어 놓은 트랙들과, 넘어가는 모습(cross, dip, slide)이다.
/// 앞 조각과 빠르기가 같으면 이 조각의 트랙에 같은 장면이 있어서 그것을 함께 쓴다.
struct Leaving {
    let seg: Segment, length: Double, effect: String
    let screenID: CMPersistentTrackID, faceID: CMPersistentTrackID?, mainID: CMPersistentTrackID?
    let faceTurn: CGImagePropertyOrientation, mainTurn: CGImagePropertyOrientation, facePlain: Bool
    let panes: [Pane]
}

/// 조각 하나를 어떻게 그릴지 담는다.
final class DuoInstruction: NSObject, AVVideoCompositionInstructionProtocol {
    let timeRange: CMTimeRange
    let enablePostProcessing = false
    let containsTweening = true
    let requiredSourceTrackIDs: [NSValue]?
    let passthroughTrackID = kCMPersistentTrackID_Invalid
    let seg: Segment
    let previous: Segment?       // 바로 앞 조각. 이어져 있고 보여 주는 소스가 같을 때만 넣어 작은 화면을 움직인다
    let from: Leaving?           // 앞 조각의 그림에서 이 조각의 그림으로 넘어가는 전환. 소스가 바뀌거나 바뀌는 모습을 골랐을 때만 있다
    let screenID: CMPersistentTrackID
    let faceID: CMPersistentTrackID?
    let mainID: CMPersistentTrackID?              // 화면을 꽉 채울 소스. 장면이 없는 동안에는 화면 트랙을 그린다
    let mainTurn: CGImagePropertyOrientation
    let facePlain: Bool                           // 얼굴 자리의 소스가 화면을 찍은 영상이다. 배경을 지우거나 뒤집지 않는다
    let panes: [Pane]                             // 더 띄우는 작은 화면들. 뒤의 것이 위에 놓인다
    let settings: Settings
    let layers: [Proposal]       // 이 조각과 겹치는 자막·제목·효과·이미지
    let highQuality: Bool
    let turn: CGImagePropertyOrientation          // 휴대폰 영상처럼 돌려서 봐야 하는 방향
    let faceTurn: CGImagePropertyOrientation      // 얼굴 영상의 방향
    let blank: String?                            // 빈 화면이면 그 색
    let overlays: [String: (track: CMPersistentTrackID, turn: CGImagePropertyOrientation)]   // 영상으로 된 레이어: 레이어 id → 트랙과 방향
    let sure: [CMPersistentTrackID: [(laid: CMTimeRange, sure: CMTimeRange)]]  // 트랙마다 장면을 놓은 구간들과, 그 안에서 장면이 꼭 있어야 하는 구간. 여기서 장면이 오지 않으면 해독기에 탈이 난 것이다

    init(range: CMTimeRange, seg: Segment, previous: Segment?, screenID: CMPersistentTrackID, faceID: CMPersistentTrackID?,
         mainID: CMPersistentTrackID? = nil, mainTurn: CGImagePropertyOrientation = .up, facePlain: Bool = false, panes: [Pane] = [],
         settings: Settings, layers: [Proposal], highQuality: Bool, overlays: [String: (track: CMPersistentTrackID, turn: CGImagePropertyOrientation)] = [:], turn: CGImagePropertyOrientation = .up,
         faceTurn: CGImagePropertyOrientation = .up, blank: String? = nil,
         sure: [CMPersistentTrackID: [(laid: CMTimeRange, sure: CMTimeRange)]] = [:], from: Leaving? = nil) {
        timeRange = range
        self.from = from
        self.panes = panes
        self.sure = sure
        self.blank = blank
        self.seg = seg
        self.previous = previous
        self.screenID = screenID
        self.faceID = faceID
        (self.mainID, self.mainTurn, self.facePlain) = (mainID, mainTurn, facePlain)
        self.settings = settings
        self.layers = layers
        self.highQuality = highQuality
        var ids = [NSNumber(value: screenID) as NSValue]
        if let f = faceID { ids.append(NSNumber(value: f)) }
        if let m = mainID { ids.append(NSNumber(value: m)) }
        self.overlays = overlays
        self.turn = turn
        self.faceTurn = faceTurn
        for id in Set(overlays.values.map(\.track)).sorted() { ids.append(NSNumber(value: id)) }
        for id in ([from?.screenID, from?.faceID, from?.mainID] + (panes + (from?.panes ?? [])).map(\.id)).compactMap({ $0 }) where !ids.contains(NSNumber(value: id)) { ids.append(NSNumber(value: id)) }
        requiredSourceTrackIDs = ids
    }
}

/// 얼굴을 어디에 얼마나 크게 놓을지. 구성이 바뀔 때 이 값들을 섞어 움직임을 만든다.
private struct FaceState {
    var x: CGFloat, y: CGFloat, h: CGFloat, alpha: CGFloat, bg: CGFloat
    func mixed(_ o: FaceState, _ p: CGFloat) -> FaceState {
        func m(_ a: CGFloat, _ b: CGFloat) -> CGFloat { a + (b - a) * p }
        return FaceState(x: m(x, o.x), y: m(y, o.y), h: m(h, o.h), alpha: m(alpha, o.alpha), bg: m(bg, o.bg))
    }
}

private func ease(_ x: Double) -> CGFloat {
    let t = CGFloat(min(1, max(0, x)))
    return t * t * (3 - 2 * t)
}

/// 화면과 얼굴, 그 위의 레이어를 한 프레임으로 합친다. 미리보기와 내보내기가 같이 쓴다.
final class DuoCompositor: NSObject, AVVideoCompositing, @unchecked Sendable {
    /// 한 장면을 그릴 때마다 다 쓴 것을 바로 비운다. 그러지 않으면 일이 쉬지 않고 이어지는 내보내기에서
    /// 원본 장면(4K는 한 장에 몇십 MB)이 끝날 때까지 남아, 배경 지우기로 2분을 내보낼 때 수십 GB까지 쌓인다.
    private let queue = DispatchQueue(label: "duocut.render", autoreleaseFrequency: .workItem)
    private let ci = CIContext(options: [.cacheIntermediates: false])
    /// 영상 프레임을 읽는다. 보통 영상(BT.709·sRGB)은 값을 그대로 쓴다.
    /// 맥이 알아서 바꾸게 두면 읽을 때(감마 1.96)와 쓸 때의 기준이 달라서, 만든 영상이 원본보다 밝게 뜬다.
    /// 색 범위가 넓은 영상(HDR, P3)만 맥이 바꿔 주게 둔다.
    /// 넘어가는 동안에는 한 장면을 앞 그림과 새 그림이 함께 쓴다. 같은 장면으로 CIImage를 둘 만들면 Core Image가 한쪽의 색을 바꾸지 않고 섞어 어두운 곳이 밝게 뜬다. 그래서 한 장을 그리는 동안에는 같은 것을 쓴다.
    private var opened: [ObjectIdentifier: CIImage] = [:]
    private func src(_ pb: CVPixelBuffer) -> CIImage {
        if let i = opened[ObjectIdentifier(pb)] { return i }
        let i = read(pb)
        opened[ObjectIdentifier(pb)] = i
        return i
    }
    private func read(_ pb: CVPixelBuffer) -> CIImage {
        let tag = { (k: CFString) in CVBufferCopyAttachment(pb, k, nil) as? String }
        let wide = [kCVImageBufferColorPrimaries_ITU_R_2020, kCVImageBufferColorPrimaries_P3_D65, kCVImageBufferColorPrimaries_DCI_P3].contains { tag(kCVImageBufferColorPrimariesKey) == $0 as String }
            || [kCVImageBufferTransferFunction_ITU_R_2100_HLG, kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ].contains { tag(kCVImageBufferTransferFunctionKey) == $0 as String }
        let img = wide ? CIImage(cvPixelBuffer: pb) : CIImage(cvPixelBuffer: pb, options: [.colorSpace: colorSpace])
        // 점이 정사각형이 아닌 영상(DV, 1440×1080으로 적는 캠코더)도 맥은 적힌 크기 그대로 준다. 보일 너비로 펼치지 않으면 사람이 홀쭉해진다.
        guard let r = CVBufferCopyAttachment(pb, kCVImageBufferPixelAspectRatioKey, nil) as? [String: Double], let x = r[kCVImageBufferPixelAspectRatioHorizontalSpacingKey as String], let y = r[kCVImageBufferPixelAspectRatioVerticalSpacingKey as String], x > 0, y > 0, x != y else { return img }
        return img.transformed(by: CGAffineTransform(scaleX: x / y, y: 1))
    }
    /// 사람 찾기는 앞 장면들을 기억하므로 소스마다 따로 둔다.
    private var people: [Int: VNGeneratePersonSegmentationRequest] = [:]
    /// 읽을 때와 쓸 때 같은 기준을 쓴다. 그래야 영상의 색이 그대로 남고, 위에 얹는 글자·그림의 색도 바뀌지 않는다.
    private let colorSpace = CGColorSpace(name: CGColorSpace.sRGB)!
    private var textCache: [String: CIImage] = [:]
    /// 소스마다 마지막으로 찾은 사람 모양과, 그것을 찾은 때와 조각. 조각이 바뀌면 카메라가 다를 수 있어서 다시 찾는다
    private var masks: [Int: (mask: CVPixelBuffer, time: Double, part: CMTime)] = [:]
    /// 최근 프레임들을 그리는 데 걸린 시간(ms). 느린지 확인할 때 본다.
    nonisolated(unsafe) private static var recentValues: [Double] = []
    private static let recentLock = NSLock()
    static var recent: [Double] { recentLock.withLock { recentValues } }
    private static func record(_ ms: Double) {
        recentLock.withLock {
            recentValues.append(ms)
            if recentValues.count > 120 { recentValues.removeFirst(recentValues.count - 120) }
        }
    }
    private var imageCache: [String: CIImage] = [:]
    /// 있어야 하는데 해독기에서 오지 않은 장면의 수. 이 값이 0이 아니면 저장한 장면이나 내보낸 영상을 믿을 수 없다.
    var missed: Int { Self.recentLock.withLock { lost } }
    private var lost = 0
    /// 그런 장면이 이어지는데 채울 앞 장면도 없어 비운 것이 가장 길게는 몇 장이었는지. 길면 맥이 풀지 못하는 영상이다.
    var bare: Int { Self.recentLock.withLock { gap } }
    private var gap = 0, empty: [CMPersistentTrackID: Int] = [:]
    private var held: [CMPersistentTrackID: (frame: CVPixelBuffer, time: CMTime)] = [:]
    /// 이 트랙의 지금 장면. 와야 할 장면이 오지 않으면 적어 두고 바로 앞 장면을 다시 쓴다. 비워 두면 검은 장면이 번쩍인다.
    private func take(_ id: CMPersistentTrackID, _ r: AVAsynchronousVideoCompositionRequest, _ ins: DuoInstruction) -> CVPixelBuffer? {
        let now = r.compositionTime, here = ins.sure[id]?.first { $0.laid.containsTime(now) }
        // 얼굴과 레이어는 놓은 구간이 끝나면 사라진다. 내보낼 때 맥은 트랙이 다 끝난 뒤에도 마지막 장면을 계속 준다(미리보기에서는 주지 않는다).
        if here == nil, id != ins.screenID { return nil }
        if let pb = r.sourceFrame(byTrackID: id) { (held[id], empty[id]) = ((pb, now), 0); return pb }
        let sure = here?.sure.containsTime(now) == true
        if sure { Self.recentLock.withLock { lost += 1 } }
        // 화면은 꼭 있어야 하는 구간 밖에서도 비워 두지 않는다.
        guard sure || id == ins.screenID, let h = held[id], ins.timeRange.containsTime(h.time), abs((now - h.time).seconds) < 1 else {
            if sure { empty[id, default: 0] += 1; Self.recentLock.withLock { gap = max(gap, empty[id]!) } }
            return nil
        }
        return h.frame
    }
    /// 마지막으로 그린 장면에서 글자·그림·얼굴이 놓인 자리. 미리보기에서 끌어 옮길 때 쓴다. (가운데 x,y와 w,h, 화면에 대한 비율, y는 위에서부터)
    nonisolated(unsafe) private static var lastBoxes: (time: Double, boxes: [(String, String, CGRect)]) = (-1, [])
    static var boxes: (time: Double, boxes: [(String, String, CGRect)]) { recentLock.withLock { lastBoxes } }

    var sourcePixelBufferAttributes: [String: any Sendable]? {
        [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA,
         kCVPixelBufferMetalCompatibilityKey as String: true]
    }
    var requiredPixelBufferAttributesForRenderContext: [String: any Sendable] {
        [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA,
         kCVPixelBufferMetalCompatibilityKey as String: true]
    }

    func renderContextChanged(_ newRenderContext: AVVideoCompositionRenderContext) {}
    func cancelAllPendingVideoCompositionRequests() {}

    func startRequest(_ request: AVAsynchronousVideoCompositionRequest) {
        queue.async {
            let t0 = CFAbsoluteTimeGetCurrent()
            defer {
                Self.record((CFAbsoluteTimeGetCurrent() - t0) * 1000)
            }
            if let pb = self.render(request) {
                request.finish(withComposedVideoFrame: pb)
            } else {
                request.finish(with: DuoError("프레임을 만들지 못했습니다"))
            }
        }
    }

    private func render(_ r: AVAsynchronousVideoCompositionRequest) -> CVPixelBuffer? {
        guard let ins = r.videoCompositionInstruction as? DuoInstruction,
              let out = r.renderContext.newPixelBuffer() else { return nil }
        defer { opened.removeAll() }
        let W = r.renderContext.size.width, H = r.renderContext.size.height
        let frame = CGRect(x: 0, y: 0, width: W, height: H)
        let st = ins.settings
        let local = (r.compositionTime - ins.timeRange.start).seconds   // 이 조각 안에서 흐른 시간
        let t = ins.seg.start + local * ins.seg.speed                           // 원본 기준 시간
        let live = ins.layers.filter { t >= $0.start && t < $0.end }
        var boxes: [(String, String, CGRect)] = []
        func mark(_ id: String, _ kind: String, _ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat) {
            boxes.append((id, kind, CGRect(x: (x + w / 2) / W, y: 1 - (y + h / 2) / H, width: w / W, height: h / H)))
        }
        /// 레이어가 나타나고 사라질 때 0→1→0으로 움직이는 값. d는 따로 정하지 않았을 때의 초.
        func ramp(_ l: Proposal, _ d: Double) -> CGFloat { let d = l.fade ?? d; return d > 0 ? ease(min((t - l.start) / d, (l.end - t) / d)) : 1 }

        /// 말하는 흐름을 따르는 스타일에서, 지금까지 말한 단어 수.
        func spoken(_ l: Proposal, _ look: CaptionStyle) -> Int {
            guard look.timed, l.end > l.start else { return -1 }
            return CaptionText.spoken(CaptionText.parse(l.text ?? ""), (t - l.start) / (l.end - l.start))
        }

        // 1~2. 화면과 얼굴까지 그린 그림(효과와 레이어를 얹기 전)과, 작은 화면들이 놓인 자리(이름과 종류). own이 아니면 넘어가는 동안 함께 그리는 앞 조각이다.
        typealias Seat = (id: String, kind: String, at: CGRect)
        func base(_ seg: Segment, _ previous: Segment?, _ screenID: CMPersistentTrackID, _ faceID: CMPersistentTrackID?, _ mainID: CMPersistentTrackID?,
                  _ faceTurn: CGImagePropertyOrientation, _ mainTurn: CGImagePropertyOrientation, _ facePlain: Bool, _ panes: [Pane], own: Bool) -> (CIImage, [Seat]) {
            // 1. 화면 (확대 효과는 화면에만 건다)
            // 빈 화면은 색을 바로 칠한다. 작은 영상을 늘리면 색이 달라지고 세로 화면에서 테두리가 생긴다.
            // 화면을 채울 소스를 골랐으면 그것을 화면처럼 그린다. 그 파일에 장면이 없는 동안에는 영상 자신을 그린다.
            var screen = mainID.flatMap { take($0, r, ins) }.map { frameIn(src($0).oriented(mainTurn), W, H, CGFloat(st.fill)) }
                ?? ins.blank.flatMap { Blank.color($0, colorSpace) }.map { CIImage(color: $0).cropped(to: frame) } ?? take(screenID, r, ins).map { frameIn(src($0).oriented(ins.turn), W, H, CGFloat(st.fill)) } ?? CIImage(color: .black).cropped(to: frame)
            for l in live where l.kind == .effect && l.effect == .zoom {
                screen = scaled(screen, 1 + (CGFloat(l.scale ?? 1.3) - 1) * ramp(l, 0.4), frame)
            }
            var result = screen, seats: [Seat] = []

            // 2. 얼굴
            if let fid = faceID, let fpb = take(fid, r, ins) {
                let raw = src(fpb).oriented(faceTurn)
                let aspect = raw.extent.width / raw.extent.height
                // 화면을 찍은 영상은 배경을 지우지도 뒤집지도 않는다.
                let cut = st.removeBackground && !facePlain
                func state(_ g: Segment) -> FaceState {
                    // 자리는 화면 비율로 정해 두고(끌어 옮긴 값, 그 구간이 정한 값 포함) 여기서 픽셀로 바꾼다. 그림 좌표는 아래가 0이다.
                    let b = st.pipBox(g.inset, faceAspect: Double(aspect), frameAspect: Double(W / H), cut: cut)
                    let h = H * CGFloat(b.h), w = h * aspect
                    let pip = FaceState(x: W * CGFloat(b.x) - w / 2, y: H * CGFloat(1 - b.y) - h / 2, h: h, alpha: 1, bg: 0)
                    switch g.layout {
                    case .pip: return pip
                    case .screenOnly: return FaceState(x: pip.x, y: pip.y, h: pip.h, alpha: 0, bg: 0)
                    case .faceFull: return FaceState(x: (W - H * aspect) / 2, y: 0, h: H, alpha: 1, bg: cut ? 1 : 0)
                    }
                }
                var s = state(seg)
                // 바뀌는 시간은 이 구간이 정한 값이 먼저고, 없으면 전체 설정이다.
                let turn = seg.fade ?? st.layoutTransition
                if let prev = previous, turn > 0.01, local < turn {
                    s = state(prev).mixed(s, ease(local / turn))
                }
                if s.bg > 0.01 {
                    // 화면을 흐리고 어둡게 깔고 그 위에 사람만 올린다.
                    // 흐림은 작게 줄여서 하고 다시 키운다. 결과는 거의 같고 훨씬 빠르다.
                    let k: CGFloat = 0.25
                    let blur = CIFilter.gaussianBlur()
                    blur.inputImage = result.transformed(by: CGAffineTransform(scaleX: k, y: k)).clampedToExtent()
                    blur.radius = Float(H / 20 * s.bg * k)
                    let dim = CIFilter.colorControls()
                    dim.inputImage = blur.outputImage?.transformed(by: CGAffineTransform(scaleX: 1 / k, y: 1 / k))
                    dim.saturation = Float(1 - 0.2 * s.bg)
                    // 어둡게 할 때는 빼지 않고 곱한다. 빼면 어두운 곳이 0 밑으로 잘려 얼룩덜룩해진다.
                    let m = CGFloat(1 - 0.35 * s.bg)
                    let dark = (dim.outputImage ?? result).applyingFilter("CIColorMatrix", parameters: [
                        "inputRVector": CIVector(x: m, y: 0, z: 0, w: 0), "inputGVector": CIVector(x: 0, y: m, z: 0, w: 0), "inputBVector": CIVector(x: 0, y: 0, z: m, w: 0)])
                    result = dark.cropped(to: frame)
                }
                if s.alpha > 0.01 {
                    // 넘어가는 동안의 앞 조각은 사람 모양을 따로 찾는다. 기억해 둔 것은 이 조각의 얼굴 것이다.
                    var face = cut ? cutout(fpb, raw, faceTurn, of: seg.cam, high: ins.highQuality, at: r.compositionTime.seconds, part: own ? ins.timeRange.start : nil) : raw
                    if st.faceFlip, !facePlain { face = face.transformed(by: CGAffineTransform(scaleX: -1, y: 1).translatedBy(x: -raw.extent.width - 2 * raw.extent.minX, y: 0)) }
                    result = faded(place(face, height: s.h, x: s.x, y: s.y), s.alpha).composited(over: result)
                    if seg.layout == .pip { seats.append(("", "face", CGRect(x: s.x, y: s.y, width: s.h * aspect, height: s.h))) }
                }
            }
            // 더 띄우는 작은 화면들. 얼굴 자리의 것과 같은 모양으로, 차례대로 위에 얹는다. 영상 자신이면 화면 트랙의 지금 장면을 그린다.
            for q in panes {
                var raw: CIImage, person: CVPixelBuffer?
                if let id = q.id { guard let pb = take(id, r, ins) else { continue }; raw = src(pb).oriented(q.turn); if st.removeBackground, !q.plain { person = pb } }
                else if let c = ins.blank.flatMap({ Blank.color($0, colorSpace) }) { raw = CIImage(color: c).cropped(to: frame) }
                else { guard let pb = take(screenID, r, ins) else { continue }; raw = src(pb).oriented(ins.turn) }
                let aspect = raw.extent.width / raw.extent.height, wide = raw.extent
                func state(_ g: Window) -> FaceState {
                    let b = st.pipBox(g, faceAspect: Double(aspect), frameAspect: Double(W / H), cut: person != nil), h = H * CGFloat(b.h)
                    return FaceState(x: W * CGFloat(b.x) - h * aspect / 2, y: H * CGFloat(1 - b.y) - h / 2, h: h, alpha: 1, bg: 0)
                }
                var s = state(q.window)
                let turn = seg.fade ?? st.layoutTransition
                if let g = q.from, turn > 0.01, local < turn { s = state(g).mixed(s, ease(local / turn)) }
                if let person { raw = cutout(person, raw, q.turn, of: q.window.src ?? -1, high: ins.highQuality, at: r.compositionTime.seconds, part: own ? ins.timeRange.start : nil) }
                if st.faceFlip, q.id != nil, !q.plain { raw = raw.transformed(by: CGAffineTransform(scaleX: -1, y: 1).translatedBy(x: -wide.width - 2 * wide.minX, y: 0)) }
                result = place(raw, height: s.h, x: s.x, y: s.y).composited(over: result)
                seats.append((q.window.src.map(String.init) ?? "own", "window", CGRect(x: s.x, y: s.y, width: s.h * aspect, height: s.h)))
            }
            return (result.cropped(to: frame), seats)
        }
        func mine() -> (CIImage, [Seat]) { base(ins.seg, ins.previous, ins.screenID, ins.faceID, ins.mainID, ins.faceTurn, ins.mainTurn, ins.facePlain, ins.panes, own: true) }
        let black = CIImage(color: .black).cropped(to: frame)
        var result: CIImage, seats: [Seat] = []
        if let f = ins.from, local < f.length {
            // 그림째로 넘어가는 동안: 앞 조각의 그림도 그려서 섞는다. 윈도우 엔진(soft/paint.rs)과 같은 식이다.
            func old() -> CIImage { base(f.seg, nil, f.screenID, f.faceID, f.mainID, f.faceTurn, f.mainTurn, f.facePlain, f.panes, own: false).0 }
            let k = local / f.length
            switch f.effect {
            case "dip":   // 검게 닫았다가 연다. 앞 절반에는 앞 조각만, 뒤 절반에는 이 조각만 보인다
                if k < 0.5 { result = faded(old(), 1 - ease(k * 2)).composited(over: black) } else { let b = mine(); (result, seats) = (faded(b.0, ease(k * 2 - 1)).composited(over: black), b.1) }
            case "slide":   // 새 그림이 오른쪽에서 밀고 들어온다
                let dx = (W * ease(k)).rounded(), b = mine()
                result = b.0.transformed(by: CGAffineTransform(translationX: W - dx, y: 0)).composited(over: old().transformed(by: CGAffineTransform(translationX: -dx, y: 0))).composited(over: black).cropped(to: frame)
                seats = b.1.map { ($0.id, $0.kind, $0.at.offsetBy(dx: W - dx, dy: 0)) }
            default:
                let b = mine()
                (result, seats) = (faded(b.0, ease(k)).composited(over: old()), b.1)
            }
        } else { (result, seats) = mine() }
        for m in seats { mark(m.id, m.kind, m.at.minX, m.at.minY, m.at.width, m.at.height) }

        // 3. 컷마다 살짝 확대해 튀는 느낌을 줄인다
        if st.cutStyle == "punch", ins.seg.run % 2 == 1 { result = scaled(result.cropped(to: frame), 1.06, frame) }

        // 4. 색 효과
        for l in live where l.kind == .effect {
            let a = ramp(l, 0.25)
            var fx: CIImage?
            switch l.effect {
            case .mono:
                // 빛의 양의 밝기(ITU-R BT.709)만 남긴다. Core Image는 빛의 양으로 계산하므로 비율을 그대로 쓰면 된다. 윈도우 엔진(soft/image.rs)과 같은 식이다.
                let luma = CIVector(x: 0.2126, y: 0.7152, z: 0.0722, w: 0)
                fx = result.applyingFilter("CIColorMatrix", parameters: ["inputRVector": luma, "inputGVector": luma, "inputBVector": luma])
            case .vivid:
                let f = CIFilter.colorControls()
                f.inputImage = result; f.saturation = 1.35; f.contrast = 1.08
                fx = f.outputImage
            case .warm:
                let f = CIFilter.temperatureAndTint()
                f.inputImage = result; f.neutral = CIVector(x: 6500, y: 0); f.targetNeutral = CIVector(x: 4600, y: 0)
                fx = f.outputImage
            case .blur:
                let f = CIFilter.gaussianBlur()
                f.inputImage = result.clampedToExtent(); f.radius = Float(H / 50)
                fx = f.outputImage?.cropped(to: frame)
            case .zoom, .none: break
            }
            if let fx { result = faded(fx.cropped(to: frame), a).composited(over: result) }
        }

        // 5. 이미지
        for l in live where l.kind == .image {
            let img: CIImage
            if let over = ins.overlays[l.id] {
                guard let pb = take(over.track, r, ins) else { continue }   // 영상 레이어: 지금 프레임
                img = src(pb).oriented(over.turn)
            } else {
                guard let path = l.path, !MediaFile.isVideo(path), let still = image(path) else { continue }
                img = still
            }
            let h = H * CGFloat(l.scale ?? 0.15), w = h * img.extent.width / img.extent.height
            let o = spot(l, .topRight, w, h, W, H)
            result = faded(place(img, height: h, x: o.x, y: o.y), ramp(l, 0.2)).composited(over: result)
            mark(l.id, "image", o.x, o.y, w, h)
        }

        // 6. 글자 (제목, 자막 순)
        for l in live where l.kind == .text {
            let look = CaptionStyle(rawValue: l.style ?? "") ?? .plain
            guard let text = l.text, let img = textImage(text, size: H * 0.075 * CGFloat(l.scale ?? 1), maxWidth: W * 0.84, style: look, accent: st.captionAccent, spoken: spoken(l, look), side: (l.place ?? .center).side) else { continue }
            let o = spot(l, .center, img.extent.width, img.extent.height, W, H)
            result = faded(img.transformed(by: CGAffineTransform(translationX: o.x, y: o.y)), ramp(l, 0.25)).composited(over: result)
            mark(l.id, "text", o.x, o.y, img.extent.width, img.extent.height)
        }
        // 같은 때 나오는 자막이 여럿이면 겹치지 않게 차례로 쌓는다(끌어 놓은 자막은 제자리).
        var stackTop: CGFloat = 0, stackBottom: CGFloat = 0
        for l in live where l.kind == .caption {
            let look = CaptionStyle(rawValue: l.style ?? "") ?? st.captionLook
            guard let text = l.text, !text.isEmpty,
                  let img = textImage(text, size: min(H, W * 1.1) * 0.042 * CGFloat(st.captionSize * (l.scale ?? 1)), maxWidth: W * 0.72, style: look, accent: st.captionAccent, spoken: spoken(l, look), side: (l.place ?? st.captionPlace).side) else { continue }
            var o = spot(l, st.captionPlace, img.extent.width, img.extent.height, W, H)
            if l.y == nil {
                let gap = img.extent.height + H * 0.008
                switch l.place ?? st.captionPlace {
                case .top, .topLeft, .topRight: o.y -= stackTop; stackTop += gap
                case .bottom, .bottomLeft, .bottomRight: o.y += stackBottom; stackBottom += gap
                case .center: break
                }
            }
            result = img.transformed(by: CGAffineTransform(translationX: o.x, y: o.y)).composited(over: result)
            mark(l.id, "caption", o.x, o.y, img.extent.width, img.extent.height)
        }
        if !ins.highQuality { Self.recentLock.withLock { Self.lastBoxes = (t, boxes) } }

        // 7. 컷 앞뒤로 잠깐 어두워지는 전환
        if st.cutStyle == "fade" {
            var a: CGFloat = 1
            if ins.seg.afterCut { a = min(a, ease(local / 0.15)) }
            if ins.seg.beforeCut { a = min(a, ease((ins.seg.outLength - local) / 0.15)) }
            if a < 0.999 { result = faded(result.cropped(to: frame), a).composited(over: CIImage(color: .black).cropped(to: frame)) }
        }

        ci.render(result.cropped(to: frame), to: out, bounds: frame, colorSpace: colorSpace)
        return out
    }

    /// 맥 내장 인물 분리로 배경을 투명하게 만든다. n은 소스 번호고, part는 지금 조각이다(없으면 기억해 둔 사람 모양을 쓰지도 바꾸지도 않는다).
    private func cutout(_ pb: CVPixelBuffer, _ image: CIImage, _ turn: CGImagePropertyOrientation, of n: Int, high: Bool, at time: Double, part: CMTime?) -> CIImage {
        func find() -> CVPixelBuffer? {
            let person = people[n] ?? VNGeneratePersonSegmentationRequest()
            people[n] = person
            person.qualityLevel = .accurate   // 미리보기도 정밀하게 (대신 아래처럼 몇 프레임씩 다시 쓴다)
            person.outputPixelFormat = kCVPixelFormatType_OneComponent8
            try? VNImageRequestHandler(cvPixelBuffer: pb, orientation: turn, options: [:]).perform([person])   // 누운 사람은 잘 찾지 못한다. 방향을 알려 주면 바로 선 결과를 준다
            return person.results?.first?.pixelBuffer
        }
        // 미리보기에서는 사람 찾기를 두 프레임에 한 번만 한다(가장 느린 부분). 내보낼 때는 매 프레임 한다.
        var found: CVPixelBuffer?
        if let part {
            if !high, let l = masks[n], l.part == part, time > l.time, time - l.time < 0.07 { found = l.mask }
            else { found = find(); masks[n] = found.map { ($0, time, part) } }
        } else { found = find() }
        guard let m = found else { return image }
        var mask = CIImage(cvPixelBuffer: m)
        mask = mask.transformed(by: CGAffineTransform(scaleX: image.extent.width / mask.extent.width,
                                                      y: image.extent.height / mask.extent.height))
        // 1) 살짝 흐려 계단 모양을 없애고 2) 대비를 올려 안쪽은 완전히 불투명하게, 가장자리만 부드럽게 남긴다.
        //    기준을 가운데보다 조금 높게 잡아 윤곽을 한두 픽셀 안으로 당긴다(뒤 배경이 테두리처럼 묻어나는 것을 줄인다).
        let unit = image.extent.height / 1080
        mask = mask.clampedToExtent().applyingGaussianBlur(sigma: 1.6 * unit).cropped(to: image.extent)
        mask = mask.applyingFilter("CIColorMatrix", parameters: [
            "inputRVector": CIVector(x: 2.4, y: 0, z: 0, w: 0), "inputGVector": CIVector(x: 0, y: 2.4, z: 0, w: 0),
            "inputBVector": CIVector(x: 0, y: 0, z: 2.4, w: 0), "inputBiasVector": CIVector(x: -0.8, y: -0.8, z: -0.8, w: 0),
        ]).applyingFilter("CIColorClamp")
        let f = CIFilter.blendWithMask()
        f.inputImage = image
        f.backgroundImage = CIImage.empty()
        f.maskImage = mask
        let person = (f.outputImage ?? image).cropped(to: image.extent)
        // 사람 뒤에 옅은 그림자를 깔아 화면 위에 떠 보이지 않게 한다.
        let soft = mask.clampedToExtent().applyingGaussianBlur(sigma: 14 * unit).cropped(to: image.extent)
        let sh = CIFilter.blendWithMask()
        sh.inputImage = CIImage(color: CIColor(red: 0, green: 0, blue: 0, alpha: 0.32)).cropped(to: image.extent)
        sh.backgroundImage = CIImage.empty()
        sh.maskImage = soft
        let shadow = (sh.outputImage ?? CIImage.empty()).transformed(by: CGAffineTransform(translationX: 0, y: -5 * unit))
        return person.composited(over: shadow).cropped(to: image.extent)
    }

    /// 비율이 비슷하면 꽉 채우고, 많이 다르면(세로 영상 등) 전체가 보이게 넣고 빈 곳은 흐린 화면으로 채운다.
    private func frameIn(_ img: CIImage, _ W: CGFloat, _ H: CGFloat, _ much: CGFloat) -> CIImage {
        let ratio = (img.extent.width / img.extent.height) / (W / H)
        if ratio > 0.88 && ratio < 1.14 || much > 0.999 { return fill(img, W, H) }
        let k: CGFloat = 0.1
        let back = fill(img.transformed(by: CGAffineTransform(scaleX: k, y: k)), W * k, H * k).clampedToExtent().applyingGaussianBlur(sigma: H / 40 * k)
            .transformed(by: CGAffineTransform(scaleX: 1 / k, y: 1 / k)).cropped(to: CGRect(x: 0, y: 0, width: W, height: H))
            .applyingFilter("CIColorMatrix", parameters: ["inputRVector": CIVector(x: 0.6, y: 0, z: 0, w: 0), "inputGVector": CIVector(x: 0, y: 0.6, z: 0, w: 0), "inputBVector": CIVector(x: 0, y: 0, z: 0.6, w: 0)])
        let a = W / img.extent.width, b = H / img.extent.height, s = min(a, b) * pow(max(a, b) / min(a, b), max(0, much))
        let h = img.extent.height * s, w = img.extent.width * s
        return place(img, height: h, x: (W - w) / 2, y: (H - h) / 2).composited(over: back).cropped(to: CGRect(x: 0, y: 0, width: W, height: H))
    }

    private func fill(_ img: CIImage, _ W: CGFloat, _ H: CGFloat) -> CIImage {
        let s = max(W / img.extent.width, H / img.extent.height)
        let t = img.transformed(by: CGAffineTransform(scaleX: s, y: s))
        return t.transformed(by: CGAffineTransform(translationX: (W - t.extent.width) / 2 - t.extent.minX,
                                                   y: (H - t.extent.height) / 2 - t.extent.minY))
            .cropped(to: CGRect(x: 0, y: 0, width: W, height: H))
    }

    private func place(_ img: CIImage, height: CGFloat, x: CGFloat, y: CGFloat) -> CIImage {
        let s = height / img.extent.height
        let t = img.transformed(by: CGAffineTransform(scaleX: s, y: s))
        return t.transformed(by: CGAffineTransform(translationX: x - t.extent.minX, y: y - t.extent.minY))
    }

    /// 가운데를 기준으로 키운다.
    private func scaled(_ img: CIImage, _ k: CGFloat, _ frame: CGRect) -> CIImage {
        guard abs(k - 1) > 0.0005 else { return img }
        let t = CGAffineTransform(translationX: frame.midX, y: frame.midY).scaledBy(x: k, y: k).translatedBy(x: -frame.midX, y: -frame.midY)
        return img.transformed(by: t).cropped(to: frame)
    }

    private func faded(_ img: CIImage, _ a: CGFloat) -> CIImage {
        a >= 0.999 ? img : img.applyingFilter("CIColorMatrix", parameters: ["inputAVector": CIVector(x: 0, y: 0, z: 0, w: max(0, a))])
    }

    /// 자리 이름을 왼쪽 아래 기준 좌표로 바꾼다.
    /// 직접 끌어 놓은 위치가 있으면 그곳(가운데 기준), 없으면 정해 둔 자리. 가로나 세로 하나만 정했으면 나머지는 정해 둔 자리대로 둔다.
    private func spot(_ l: Proposal, _ fallback: Place, _ w: CGFloat, _ h: CGFloat, _ W: CGFloat, _ H: CGFloat) -> CGPoint {
        var o = origin(l.place ?? fallback, w, h, W, H)
        // 화면보다 크면 빈 곳이 생기지 않는 데까지, 작으면 화면을 벗어나지 않는 데까지 옮긴다.
        func fit(_ v: CGFloat, _ room: CGFloat) -> CGFloat { max(min(0, room), min(max(0, room), v)).rounded() }
        if let x = l.x { o.x = fit(W * x - w / 2, W - w) }
        if let y = l.y { o.y = fit(H * (1 - y) - h / 2, H - h) }
        return o
    }

    private func origin(_ p: Place, _ w: CGFloat, _ h: CGFloat, _ W: CGFloat, _ H: CGFloat) -> CGPoint {
        let mx = W * 0.035, my = H * 0.06
        let x: CGFloat, y: CGFloat
        switch p {
        case .topLeft, .bottomLeft: x = mx
        case .topRight, .bottomRight: x = W - w - mx
        default: x = (W - w) / 2
        }
        switch p {
        case .top, .topLeft, .topRight: y = H - h - my
        case .bottom, .bottomLeft, .bottomRight: y = my
        case .center: y = (H - h) / 2
        }
        return CGPoint(x: x.rounded(), y: y.rounded())
    }

    private func image(_ path: String) -> CIImage? {
        if let c = imageCache[path] { return c }
        guard let img = CIImage(contentsOf: URL(fileURLWithPath: path), options: [.applyOrientationProperty: true]) else { return nil }
        imageCache[path] = img
        return img
    }

    /// 글자를 그림으로 만든다. 같은 글자는 한 번만 그린다.
    private func textImage(_ raw: String, size baseSize: CGFloat, maxWidth: CGFloat, style: CaptionStyle, accent: String, spoken: Int, side: Int) -> CIImage? {
        let key = "\(raw)|\(Int(baseSize))|\(Int(maxWidth))|\(style.rawValue)|\(accent)|\(spoken)|\(side)"
        if let c = textCache[key] { return c }
        if textCache.count > 400 { textCache.removeAll() }
        var words = CaptionText.parse(raw)
        guard !words.isEmpty else { return nil }
        var size = baseSize
        var current = spoken - 1                      // 지금 말하는 단어
        if style == .pop {
            // 지금 말하는 단어 하나만 크게 보여 준다.
            let w = words[min(words.count - 1, max(0, current))]
            words = [CaptionText.Word(text: w.text, emph: w.emph, sep: "")]
            current = -1
            size *= 1.7
        }
        func cg(_ r: Double, _ g: Double, _ b: Double, _ a: Double = 1) -> CGColor { CGColor(red: r, green: g, blue: b, alpha: a) }
        let a = CaptionText.rgb(accent), hi = cg(a.r, a.g, a.b), white = cg(1, 1, 1)
        func color(_ i: Int, _ w: CaptionText.Word) -> CGColor {
            switch style {
            case .karaoke: return i < spoken || w.emph ? hi : white
            case .word: return i == current || w.emph ? hi : white
            case .color: return w.emph ? white : hi
            case .bar: return w.emph ? cg(0.86, 0.12, 0.2) : cg(0.08, 0.08, 0.1)
            default: return w.emph ? hi : white
            }
        }
        let font = CTFontCreateUIFontForLanguage(.emphasizedSystem, size, "ko" as CFString) ?? CTFontCreateWithName("AppleSDGothicNeo-Bold" as CFString, size, nil)
        var align: CTTextAlignment = side < 0 ? .left : side > 0 ? .right : .center
        let para = withUnsafePointer(to: &align) { p in
            CTParagraphStyleCreate([CTParagraphStyleSetting(spec: .alignment, valueSize: MemoryLayout<CTTextAlignment>.size, value: p)], 1)
        }
        let fontKey = NSAttributedString.Key(kCTFontAttributeName as String), colorKey = NSAttributedString.Key(kCTForegroundColorAttributeName as String)
        let paraKey = NSAttributedString.Key(kCTParagraphStyleAttributeName as String)
        let fill = NSMutableAttributedString(), edge = NSMutableAttributedString()
        /// 한글은 글자마다 줄이 바뀔 수 있어 "충분해/요"처럼 끊긴다. 짧은 단어는 보이지 않는 이음표로 묶는다.
        func whole(_ s: String) -> String {
            s.split(separator: " ", omittingEmptySubsequences: false).map { $0.count > 1 && $0.count <= 10 ? $0.map(String.init).joined(separator: "\u{2060}") : String($0) }.joined(separator: " ")
        }
        for (i, w) in words.enumerated() {
            fill.append(NSAttributedString(string: whole(w.text) + w.sep, attributes: [fontKey: font, colorKey: color(i, w), paraKey: para]))
            // 외곽선용: 같은 글자를 굵은 검은 선으로만 그린다 (글자 안쪽을 먹지 않게 따로 그려 밑에 깐다).
            edge.append(NSAttributedString(string: whole(w.text) + w.sep, attributes: [
                fontKey: font, paraKey: para, colorKey: cg(0, 0, 0),
                NSAttributedString.Key(kCTStrokeWidthAttributeName as String): 16,
                NSAttributedString.Key(kCTStrokeColorAttributeName as String): cg(0, 0, 0),
            ]))
        }
        let setter = CTFramesetterCreateWithAttributedString(fill)
        let fit = CTFramesetterSuggestFrameSizeWithConstraints(setter, CFRange(), nil, CGSize(width: maxWidth, height: .greatestFiniteMagnitude), nil)
        let boxed = style == .box || style == .bar
        let padX = size * (boxed ? 0.55 : 0.5), padY = size * (boxed ? 0.3 : 0.45)
        let tw = ceil(fit.width) + 2, th = ceil(fit.height) + 2
        let w = Int(tw + padX * 2), h = Int(th + padY * 2)
        guard w > 0, h > 0, w < 8000, h < 8000,
              let ctx = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0,
                                  space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        let path = CGPath(rect: CGRect(x: padX, y: padY, width: tw, height: th), transform: nil)
        func draw(_ s: NSAttributedString) { CTFrameDraw(CTFramesetterCreateFrame(CTFramesetterCreateWithAttributedString(s), CFRange(), path, nil), ctx) }
        func noShadow() { ctx.setShadow(offset: .zero, blur: 0, color: nil) }
        switch style {
        case .box, .bar:
            ctx.setFillColor(style == .box ? cg(0, 0, 0, 0.6) : cg(1, 1, 1, 0.95))
            ctx.addPath(CGPath(roundedRect: CGRect(x: 0, y: 0, width: w, height: h), cornerWidth: size * 0.3, cornerHeight: size * 0.3, transform: nil))
            ctx.fillPath()
            draw(fill)
        case .plain:
            ctx.setShadow(offset: CGSize(width: 0, height: -size * 0.04), blur: size * 0.14, color: cg(0, 0, 0, 0.85))
            draw(fill)
        case .neon:
            ctx.setShadow(offset: .zero, blur: size * 0.32, color: hi)
            draw(fill); draw(fill)
            noShadow()
            draw(fill)
        case .outline, .color, .karaoke, .word, .pop:
            ctx.setLineJoin(.round)
            ctx.setShadow(offset: CGSize(width: 0, height: -size * 0.05), blur: size * 0.1, color: cg(0, 0, 0, 0.6))
            draw(edge)
            noShadow()
            draw(fill)
        }
        guard let image = ctx.makeImage() else { return nil }
        let img = CIImage(cgImage: image)
        textCache[key] = img
        return img
    }
}

struct Built {
    let composition: AVMutableComposition
    let video: AVMutableVideoComposition
    let audioMix: AVMutableAudioMix
    let segments: [Segment]
    let key: String            // 어떤 파일의 어디를 어디에 놓았는지. 같으면 영상을 갈아 끼울 필요가 없다
    let waiting: [Pace]        // 아직 만들지 않은 빠르기 바꾼 소리. 그동안은 높낮이까지 바뀐 소리가 난다
    let sources: [AVURLAsset]  // 트랙은 원본 파일을 붙잡지 않으므로 여기서 살려 둔다
}

enum Builder {
    /// 앞 조각(before)에서 seg로 넘어가는 모습과 걸리는 초. 없으면 바로 바뀌거나, 작은 화면만 움직인다. 윈도우 엔진(soft/plan.rs의 turn)과 같은 규칙이다.
    /// 같은 영상 안에서 이어진 조각 사이에만 있고, 시간은 두 조각 중 짧은 것의 절반까지다. 모습을 고르지 않았으면 보여 주는 소스가 바뀔 때만 겹치며 넘어간다.
    static func turn(_ before: Segment, _ seg: Segment, _ st: Settings) -> (effect: String, length: Double)? {
        guard !seg.afterCut, before.clip == seg.clip else { return nil }
        let d = min(seg.fade ?? st.layoutTransition, before.outLength / 2, seg.outLength / 2)
        var effect = "cross"
        if let e = seg.transition { if e == "cut" { return nil }; effect = e } else if before.sameSources(seg) { return nil }
        return d > 0.01 ? (effect, d) : nil
    }
    /// 얼굴 자리의 것을 뺀 나머지 작은 화면들. 없는 값은 채워져 있다(Segment.windowsAt).
    static func others(_ s: Segment, _ st: Settings) -> [Window] { let l = s.windowsAt(st); return s.layout == .pip ? Array(l.dropFirst()) : l }
    /// 프로젝트의 편집 내용을 재생/내보내기용 합성으로 만든다.
    /// quick이면 빠르기를 바꾼 소리를 만드느라 기다리지 않는다(waiting에 적어 준다).
    static func build(_ p: Project, maxHeight: CGFloat?, highQuality: Bool, quick: Bool = false) async throws -> Built {
        let track = p.track, starts = p.clipStarts
        guard !track.isEmpty else { throw DuoError("아직 넣은 것이 없습니다") }
        var sources: [AVURLAsset] = []
        var key = ""
        struct Media { var video: AVAssetTrack?; var audio: [(track: AVAssetTrack, end: CMTime)]; var duration: Double; var turn: CGImagePropertyOrientation; var size: CGSize; var cover: CMTimeRange }
        var media: [String: Media] = [:]
        func load(_ name: String) async throws -> Media {
            if let m = media[name] { return m }
            let path = try await Blank.file(name)
            guard FileManager.default.fileExists(atPath: path) else { throw DuoError("파일을 찾을 수 없습니다: \((path as NSString).lastPathComponent)") }
            let asset = AVURLAsset(url: URL(fileURLWithPath: path))
            sources.append(asset)
            let v = try await asset.loadTracks(withMediaType: .video).first
            var size = try await v?.load(.naturalSize) ?? .zero
            var turn = CGImagePropertyOrientation.up
            if let m = try await v?.load(.preferredTransform) {
                let flip = m.a * m.d < m.b * m.c   // 거울처럼 뒤집어 보라는 표시(휴대폰의 앞 카메라). 돌림으로만 읽으면 거꾸로 선다
                switch Int((atan2(m.b, m.a) * 180 / .pi).rounded()) {
                case 90: turn = flip ? .leftMirrored : .right; size = CGSize(width: size.height, height: size.width)
                case -90, 270: turn = flip ? .rightMirrored : .left; size = CGSize(width: size.height, height: size.width)
                case 180, -180: turn = flip ? .upMirrored : .down
                default: turn = flip ? .downMirrored : .up
                }
            }
            let real = try await Real.measure(asset), audio = try await asset.loadTracks(withMediaType: .audio).map { (track: $0, end: real.ends[$0.trackID] ?? .positiveInfinity) }
            var cover = CMTimeRange.zero
            if let v { cover = await Real.cover(v, end: real.ends[v.trackID]) }
            let m = Media(video: cover.duration > .zero ? v : nil, audio: audio, duration: seconds(real.length), turn: turn, size: size, cover: cover)
            key += "\(name)|\(m.duration)|\(cover.end.seconds)\n"   // 복사가 마저 끝난 파일처럼 길이가 달라졌으면 새로 갈아 끼운다
            media[name] = m
            return m
        }
        for c in track {
            let m = try await load(c.path)
            guard m.video != nil else { throw DuoError("\(m.size == .zero ? "영상이 아닌" : "끊기거나 덜 복사되어 장면이 없는") 파일입니다: \(c.name)") }
            for f in [c.face].compactMap({ $0 }) + (c.cams ?? []).map(\.path) { _ = try await load(f) }
        }
        // 화면 크기는 처음 연 녹화를 따른다. 그것이 타임라인에 없으면 빈 화면이 아닌 첫 영상을 따른다. 빈 화면 파일의 크기(64×64)를 따르면 안 된다.
        let shown = track.filter { Blank.hex($0.path) == nil }, lead = shown.first { $0.path == p.screenPath } ?? shown.first
        let own = p.canvas.map { CGSize(width: $0[0], height: $0[1]) } ?? lead.map { media[$0.path]!.size } ?? CGSize(width: 1920, height: 1080)
        // 해상도를 골랐으면 비율은 그대로 두고 짧은 쪽을 맞춘다. 윈도우 엔진(soft/plan.rs의 sharp)과 같은 식이다.
        let fine = p.quality.map { CGFloat($0) / max(1, min(own.width, own.height)) } ?? 1, natural = CGSize(width: own.width * fine, height: own.height * fine)
        let audioCount = track.map { media[$0.path]!.audio.count }.max() ?? 0

        let comp = AVMutableComposition()
        guard let cS = comp.addMutableTrack(withMediaType: .video, preferredTrackID: 1) else { throw DuoError("트랙을 만들지 못했습니다") }
        let cF = !p.hasFace ? nil : comp.addMutableTrack(withMediaType: .video, preferredTrackID: 2)
        let cA = (0..<audioCount).compactMap { comp.addMutableTrack(withMediaType: .audio, preferredTrackID: CMPersistentTrackID(10 + $0)) }

        func time(_ s: Double) -> CMTime { moment(s) }
        /// 원본의 range를 at에 놓았을 때 그 구간과, 장면이 꼭 있어야 하는 구간. 소리보다 영상이 짧은 파일이 있어 실제로 장면이 든 곳만 치고, 양 끝은 조금 뺀다.
        /// fit은 결과에서의 길이다. 빠르기를 바꾼 조각은 range와 길이가 다르다.
        func sure(_ range: CMTimeRange, _ cover: CMTimeRange, at: CMTime, fit: CMTime) -> (laid: CMTimeRange, sure: CMTimeRange) {
            let have = range.intersection(cover), edge = time(0.1), laid = CMTimeRange(start: at, duration: fit)
            guard have.duration > .zero, range.duration > .zero else { return (laid, .zero) }
            let k = fit == range.duration ? 1 : fit.seconds / range.duration.seconds
            let from = k == 1 ? have.start - range.start : time((have.start - range.start).seconds * k), length = k == 1 ? have.duration : time(have.duration.seconds * k)
            guard length > edge + edge else { return (laid, .zero) }
            return (laid, CMTimeRange(start: at + from + edge, duration: length - edge - edge))
        }
        /// 장면을 range만큼 놓는다. 빠르기를 바꾼 조각이면 fit만큼으로 줄이거나 늘린다. 장면이 없는 곳(소리보다 먼저 끝나거나 늦게 시작하는 영상, 끊긴 파일)은 가장 가까운 장면을 늘려 채운다. 비워 두면 이어 붙인 자리마다 검게 번쩍인다.
        func lay(_ range: CMTimeRange, _ m: Media, on t: AVMutableCompositionTrack, at: CMTime, fit: CMTime? = nil) throws {
            let one = CMTime(value: 1, timescale: 600)
            var have = range.intersection(m.cover)
            if have.duration < one { have = CMTimeRange(start: CMTimeMinimum(CMTimeMaximum(range.start, m.cover.start), m.cover.end - one), duration: one) }
            try t.insertTimeRange(have, of: m.video!, at: at)
            let late = CMTimeMinimum(CMTimeMaximum(.zero, have.start - range.start), range.duration - one), early = range.duration - have.duration - late
            if early > .zero { t.scaleTimeRange(CMTimeRange(start: at + have.duration - one, duration: one), toDuration: one + early) }
            if late > .zero { t.scaleTimeRange(CMTimeRange(start: at, duration: one), toDuration: one + late) }
            if let fit, fit != range.duration { t.scaleTimeRange(CMTimeRange(start: at, duration: range.duration), toDuration: fit) }
        }
        /// 트랙을 at까지 비워 둔다. 빈 트랙의 끝은 숫자가 아니다.
        func pad(_ t: AVMutableCompositionTrack, to at: CMTime) { let free = t.timeRange.end.isNumeric ? t.timeRange.end : .zero; if free < at { t.insertEmptyTimeRange(CMTimeRange(start: free, end: at)) } }
        // 그림째로 넘어가는 동안 앞 조각의 소스를 더 이어 놓는 트랙들(6 화면, 7 얼굴, 8 채운 소스, 84부터 작은 화면들)과, 더 띄우는 작은 화면들의 트랙(80부터). 쓸 때만 만든다.
        var spare: [CMPersistentTrackID: AVMutableCompositionTrack] = [:]
        func extra(_ id: CMPersistentTrackID) -> AVMutableCompositionTrack? {
            if spare[id] == nil { spare[id] = comp.addMutableTrack(withMediaType: .video, preferredTrackID: id) }
            return spare[id]
        }
        /// 이 구간 내내 같은 크기로 낸다. 시작할 때의 크기만 적으면(setVolume) 맥은 다음에 적은 곳까지 서서히 바꿔 가서, 이웃한 영상의 크기까지 달라진다.
        func level(_ q: AVMutableAudioMixInputParameters, _ v: Double, _ range: CMTimeRange) { q.setVolumeRamp(fromStartVolume: Float(v), toEndVolume: Float(v), timeRange: range) }
        let segs = p.segments()
        guard !segs.isEmpty else { throw DuoError("남는 구간이 없습니다. 자르기 제안을 줄여 주세요.") }
        // 화면을 채울 소스를 놓는 트랙. 그런 구간이 있을 때만 만든다.
        let cM = segs.contains { $0.main != nil } ? comp.addMutableTrack(withMediaType: .video, preferredTrackID: 5) : nil
        let layers = p.spokenLayers
        // 영상으로 된 레이어를 놓을 트랙(소리는 넣지 않는다). 겹치지 않는 레이어끼리 트랙 하나를 나눠 쓴다.
        // 그래서 레이어는 몇 개든 나오고, 같은 때에는 여덟 개까지 나온다(트랙마다 해독기가 하나씩 든다).
        var rows: [(comp: AVMutableCompositionTrack, end: Double)] = []
        var clips: [(layer: Proposal, media: Media, comp: AVMutableCompositionTrack)] = []
        for l in layers.filter({ $0.kind == .image }).sorted(by: { $0.start < $1.start }) {
            guard let path = l.path, MediaFile.isVideo(path), let m = try? await load(path), m.video != nil, m.duration > 0.1 else { continue }
            var row = rows.firstIndex { $0.end <= l.start + 0.001 }
            if row == nil, rows.count < 8, let t = comp.addMutableTrack(withMediaType: .video, preferredTrackID: CMPersistentTrackID(40 + rows.count)) {
                rows.append((t, 0))
                row = rows.count - 1
            }
            guard let row else { continue }
            rows[row].end = l.end
            clips.append((l, m, rows[row].comp))
        }
        var cursor = CMTime.zero
        var instructions: [DuoInstruction] = []
        // 인트로·아웃트로: 편집한 영상의 앞뒤에 그대로 붙인다. 자막·효과·얼굴은 얹지 않는다.
        var plain = p.settings
        plain.cutStyle = "none"
        var endTrack: AVMutableCompositionTrack?, endAudio: AVMutableCompositionTrack?
        func attach(_ path: String?) async {
            guard let path, MediaFile.isVideo(path), let m = try? await load(path), m.video != nil, m.duration > 0.1 else { return }
            if endTrack == nil { endTrack = comp.addMutableTrack(withMediaType: .video, preferredTrackID: 3) }
            guard let vt = endTrack else { return }
            let range = CMTimeRange(start: .zero, duration: time(m.duration))
            if vt.timeRange.end < cursor { vt.insertEmptyTimeRange(CMTimeRange(start: vt.timeRange.end, end: cursor)) }
            guard (try? lay(range, m, on: vt, at: cursor)) != nil else { return }
            if let a = m.audio.first, a.end > .zero {
                if endAudio == nil { endAudio = comp.addMutableTrack(withMediaType: .audio, preferredTrackID: 4) }
                if let at = endAudio {
                    if at.timeRange.end < cursor { at.insertEmptyTimeRange(CMTimeRange(start: at.timeRange.end, end: cursor)) }
                    try? at.insertTimeRange(CMTimeRange(start: .zero, end: CMTimeMinimum(range.end, a.end)), of: a.track, at: cursor)
                }
            }
            key += "\(path)|\(cursor.seconds)\n"
            let seg = Segment(start: -100_000, end: -100_000 + range.duration.seconds, layout: .screenOnly, outStart: cursor.seconds)
            instructions.append(DuoInstruction(range: CMTimeRange(start: cursor, duration: range.duration), seg: seg, previous: nil, screenID: vt.trackID, faceID: nil,
                                               settings: plain, layers: [], highQuality: highQuality, turn: m.turn))
            cursor = cursor + range.duration
        }
        await attach(p.settings.introPath)
        var placed: [Segment] = [], waiting: [Pace] = []
        var volumes: [(range: CMTimeRange, volume: Double, tracks: Int)] = []
        for (i, s) in segs.enumerated() {
            // 타임라인 시간을 그 영상 파일 안의 시간으로 바꾼다.
            // 얼굴 자리에는 이 조각이 고른 카메라를 놓는다. 카메라가 바뀌는 곳은 조각이 나뉘어 있어서 얼굴 트랙 하나를 번갈아 쓴다.
            let c = track[s.clip], m = media[c.path]!, shift = c.start - starts[s.clip], shown = p.cam(c, s.cam), off = shown?.offset ?? 0
            let range = CMTimeRange(start: time(s.start + shift), end: time(s.end + shift)), fit = s.speed == 1 ? range.duration : CMTimeMaximum(CMTime(value: 1, timescale: 600), time(s.outLength))   // fit: 결과에서의 길이
            // 앞에 인트로가 있으면 그만큼 비워 두고 넣는다.
            if cS.timeRange.end < cursor { cS.insertEmptyTimeRange(CMTimeRange(start: cS.timeRange.end, end: cursor)) }
            try lay(range, m, on: cS, at: cursor, fit: fit)
            key += "\(c.path)|\(range.start.value)|\(range.duration.value)|\(cursor.seconds)|\(shown?.path ?? "")|\(off)|\(s.speed)\n"
            if let m = s.main.flatMap({ p.cam(c, $0) }) { key += "main \(m.path)|\(m.offset)\n" }
            let wins = others(s, p.settings)
            for x in wins.compactMap({ $0.src.flatMap { p.cam(c, $0) } }) { key += "window \(x.path)|\(x.offset)\n" }
            // 다듬은 목소리가 있으면 말소리 트랙 자리에 그것을 놓는다. 읽지 못하면 원래 소리를 낸다.
            var sounds = m.audio, spoken: Int?
            if let v = c.voice, v.track == p.settings.voiceTrack(sounds.count), v.track < sounds.count, v.there, let x = try? await load(v.path), let a = x.audio.first { sounds[v.track] = a; spoken = v.track; key += "voice \(v.path)\n" }
            for (i, t) in cA.enumerated() where i < sounds.count && sounds[i].end > range.start {
                if t.timeRange.end < cursor { t.insertEmptyTimeRange(CMTimeRange(start: t.timeRange.end, end: cursor)) }
                let part = CMTimeRange(start: range.start, end: CMTimeMinimum(range.end, sounds[i].end))
                if s.speed == 1 { try? t.insertTimeRange(part, of: sounds[i].track, at: cursor); continue }
                if s.mute || part.duration <= .zero { continue }
                let long = part.end == range.end ? fit : CMTimeMinimum(fit, time(part.duration.seconds / s.speed))
                let pace = Pace(track: sounds[i].track, path: i == spoken ? c.voice!.path : c.path, index: i == spoken ? 0 : i, part: part, fit: long, speed: s.speed)
                var made = pace.ready
                if made == nil { if quick { waiting.append(pace) } else { made = try? await pace.make() } }
                if let made, let x = try? await load(made), let a = x.audio.first {
                    try? t.insertTimeRange(CMTimeRange(start: .zero, duration: CMTimeMinimum(long, a.end)), of: a.track, at: cursor)
                } else if (try? t.insertTimeRange(part, of: sounds[i].track, at: cursor)) != nil {
                    t.scaleTimeRange(CMTimeRange(start: cursor, duration: part.duration), toDuration: long)
                }
            }
            // 크기가 바뀌는 데 0.02초쯤 걸린다. 첫 영상의 크기는 맨 앞에서부터 정해 두어, 인트로 바로 뒤에서 꺼 둔 소리가 새지 않게 한다.
            volumes.append((CMTimeRange(start: i == 0 ? .zero : cursor, end: cursor + fit), s.mute ? 0 : c.volume ?? 1, m.audio.count))
            var expect = [cS.trackID: [sure(range, m.cover, at: cursor, fit: fit)]]
            var seg = s
            seg.outStart = cursor.seconds
            // 얼굴은 구성과 상관없이 늘 넣어 둔다(구성이 바뀔 때 움직임을 그리려면 필요하다).
            // 얼굴 영상이 조금 짧거나 늦게 시작해도, 겹치는 부분만큼은 넣는다. 화면을 채울 소스도 같은 규칙으로 제 트랙에 놓는다.
            let s0 = s.start + shift, s1 = s.end + shift
            /// n번 소스를 이 조각만큼(파일의 s0~s1, 화면 조각은 range를 fit 길이로 놓았다) 트랙에 놓는다. 겹치는 장면이 없으면 놓지 않는다.
            func source(_ n: Int, on track: AVMutableCompositionTrack?, _ s0: Double, _ s1: Double, _ speed: Double, _ range: CMTimeRange, _ fit: CMTime) throws -> Media? {
                guard let x = p.cam(c, n), let face = media[x.path], face.video != nil, let track else { return nil }
                let off = x.offset, fa = max(0, s0 + off), fb = min(face.duration, s1 + off)
                guard fb - fa > 0.05 else { return nil }
                // 화면 조각과 길이를 프레임 단위까지 똑같이 맞춘다. 어긋나면 뒤 조각이 밀려 재생이 멈춘다.
                let lead = time(fa - (s0 + off))
                // 얼굴 녹화가 조금(0.5초까지) 먼저 끝났으면 조각 끝까지 마지막 장면으로 채운다. 그러지 않으면 마지막 몇 장에서 얼굴이 깜빡 사라진다.
                let length = s1 + off <= face.duration + 0.5 ? range.duration - lead : CMTimeMinimum(range.duration - lead, time(fb - fa))
                if track.timeRange.end < cursor { track.insertEmptyTimeRange(CMTimeRange(start: track.timeRange.end, end: cursor)) }
                let part = CMTimeRange(start: time(fa), duration: length)
                // 빠르기를 바꾼 조각에서 화면 조각과 같은 데서 끝나면 결과에서도 똑같은 데서 끝낸다.
                let from = speed == 1 ? lead : time(lead.seconds / speed), long = speed == 1 ? length : lead + length == range.duration ? fit - from : CMTimeMinimum(fit - from, time(length.seconds / speed))
                guard long > .zero else { return nil }
                try lay(part, face, on: track, at: cursor + from, fit: long)
                expect[track.trackID, default: []].append(sure(part, face.cover, at: cursor + from, fit: long))
                return face
            }
            let face = try source(s.cam, on: cF, s0, s1, s.speed, range, fit), filled = try s.main.flatMap { try source($0, on: cM, s0, s1, s.speed, range, fit) }
            let faceID = face == nil ? nil : cF?.trackID
            if face == nil { seg.layout = .screenOnly }
            if filled == nil { seg.main = nil }
            // 더 띄우는 작은 화면들. 그림이 없는 것은 빼고, 채울 소스에 그림이 없어 영상 자신이 대신 채우면 영상 자신을 작게 또 얹지 않는다. 얼굴 트랙에 이미 놓인 소스는 그것을 함께 쓴다.
            var panes: [Pane] = []
            for w in wins {
                guard let n = w.src else { if seg.main != nil || seg.layout == .faceFull { panes.append(Pane(window: w, from: nil, id: nil, turn: .up, plain: true)) }; continue }
                if n == s.cam { if let face, let cF { panes.append(Pane(window: w, from: nil, id: cF.trackID, turn: face.turn, plain: c.screenLike(n))) }; continue }
                guard p.cam(c, n) != nil, let t = extra(80 + CMPersistentTrackID(panes.count)) else { continue }
                pad(t, to: cursor)
                if let x = try source(n, on: t, s0, s1, s.speed, range, fit) { panes.append(Pane(window: w, from: nil, id: t.trackID, turn: x.turn, plain: c.screenLike(n))) }
            }
            var overlays: [String: (track: CMPersistentTrackID, turn: CGImagePropertyOrientation)] = [:]
            for c in clips {
                // 이 조각과 겹치는 만큼만, 영상 레이어의 같은 시점을 넣는다. 파일이 끝난 뒤는 넣지 않는다(레이어가 사라진다).
                let a = max(s.start, c.layer.start), b = min(s.end, c.layer.end, c.layer.start + c.media.duration - (c.layer.trim ?? 0))
                guard b - a > 0.05 else { continue }
                // 조각 끝까지 이어지는 레이어는 조각과 똑같은 곳에서 끝낸다. 길이를 따로 반올림하면 이음매 앞에 1/600초가 비고, 하필 그 순간인 장면에서 레이어가 한 장 깜빡 사라진다.
                let from = time((a - s.start) / s.speed), to = b < s.end ? time((b - s.start) / s.speed) : fit
                func whole(_ t: CMTime) -> CMTime { s.speed == 1 ? t : time(t.seconds * s.speed) }   // 결과에서의 길이 → 파일에서의 길이
                var at = cursor + from, part = CMTimeRange(start: time(a - c.layer.start + (c.layer.trim ?? 0)), duration: whole(to - from)), long = to - from
                let free = c.comp.timeRange.end.isNumeric ? c.comp.timeRange.end : .zero
                if free < at { c.comp.insertEmptyTimeRange(CMTimeRange(start: free, end: at)) }
                if free > at { (at, part, long) = (free, CMTimeRange(start: part.start + whole(free - at), duration: whole(long - (free - at))), long - (free - at)) }   // 앞 레이어와 반올림만큼 겹쳤다
                guard (try? lay(part, c.media, on: c.comp, at: at, fit: long)) != nil else { continue }
                overlays[c.layer.id] = (c.comp.trackID, c.media.turn)
                expect[c.comp.trackID, default: []].append(sure(part, c.media.cover, at: at, fit: long))
                key += "\(c.layer.path ?? "")|\(c.comp.trackID)|\(a - c.layer.start + (c.layer.trim ?? 0))|\(b - a)|\(at.seconds)\n"
            }
            // 보여 주는 소스가 같고 구성이나 작은 화면의 자리만 다를 때 작은 화면을 움직여 부드럽게 바꾼다(바뀌는 모습을 고르지 않았을 때).
            let before = i > 0 && !s.afterCut ? placed[i - 1] : nil
            let previous = before.flatMap { seg.transition == nil && $0.sameSources(seg) && ($0.layout != seg.layout || !$0.sameInset(seg) || $0.windows != seg.windows) ? $0 : nil }
            if previous != nil { let was = others(segs[i - 1], p.settings); panes = panes.map { q in Pane(window: q.window, from: was.first { $0.src == q.window.src }, id: q.id, turn: q.turn, plain: q.plain) } }
            // 그림째로 넘어가는 곳: 앞 조각의 소스들을 그 끝(이 조각이 시작하는 자리)에서부터 제 빠르기로 더 이어 놓는다. 윈도우 엔진(soft/plan.rs)과 같은 규칙이다.
            // 빠르기 때문에 나뉜 한 구간 안에서는 넘어가지 않는다.
            var from: Leaving?
            if let x = before, !segs[i - 1].sameLook(s), let how = turn(x, seg, p.settings) {
                let e1 = s0 + how.length * x.speed, part = CMTimeRange(start: time(s0), end: time(e1)), long = x.speed == 1 ? part.duration : CMTimeMaximum(CMTime(value: 1, timescale: 600), time(how.length))
                key += "turn \(how.effect)|\(how.length)\n"
                // 빠르기가 같으면 이 조각의 트랙에 놓인 것이 곧 앞 조각이 이어 갈 장면이다. 다르면 따로 놓는다.
                let same = x.speed == s.speed
                var screenID = cS.trackID
                if !same, let t = extra(6) {
                    pad(t, to: cursor)
                    if (try? lay(part, m, on: t, at: cursor, fit: long)) != nil { expect[t.trackID, default: []].append(sure(part, m.cover, at: cursor, fit: long)); screenID = t.trackID }
                }
                func old(_ n: Int, _ id: CMPersistentTrackID) throws -> (id: CMPersistentTrackID, turn: CGImagePropertyOrientation)? {
                    if same, n == s.cam, let face, let cF { return (cF.trackID, face.turn) }
                    if same, s.main == n, let filled, let cM { return (cM.trackID, filled.turn) }
                    if same, let q = panes.first(where: { $0.window.src == n }), let id = q.id { return (id, q.turn) }
                    guard p.cam(c, n) != nil, let t = extra(id) else { return nil }
                    pad(t, to: cursor)
                    return try source(n, on: t, s0, e1, x.speed, part, long).map { (t.trackID, $0.turn) }
                }
                let of = x.layout == .screenOnly ? nil : try old(x.cam, 7), om = try x.main.flatMap { try old($0, 8) }
                var ow: [Pane] = []
                for (k, w) in others(segs[i - 1], p.settings).enumerated() {
                    guard let n = w.src else { if x.main != nil || x.layout == .faceFull { ow.append(Pane(window: w, from: nil, id: nil, turn: .up, plain: true)) }; continue }
                    if let q = try old(n, 84 + CMPersistentTrackID(k)) { ow.append(Pane(window: w, from: nil, id: q.id, turn: q.turn, plain: c.screenLike(n))) }
                }
                from = Leaving(seg: x, length: how.length, effect: how.effect, screenID: screenID, faceID: of?.id, mainID: om?.id, faceTurn: of?.turn ?? .up, mainTurn: om?.turn ?? .up, facePlain: c.screenLike(x.cam), panes: ow)
            }
            instructions.append(DuoInstruction(range: CMTimeRange(start: cursor, duration: fit), seg: seg,
                                               previous: previous, screenID: cS.trackID, faceID: faceID,
                                               mainID: filled == nil ? nil : cM?.trackID, mainTurn: filled?.turn ?? .up, facePlain: c.screenLike(s.cam), panes: panes,
                                               settings: p.settings, layers: layers.filter { $0.end > s.start && $0.start < s.end },
                                               highQuality: highQuality, overlays: overlays, turn: m.turn, faceTurn: face?.turn ?? .up, blank: Blank.hex(track[seg.clip].path), sure: expect, from: from))
            placed.append(seg)
            cursor = cursor + fit
        }

        await attach(p.settings.outroPath)
        // 아무것도 놓지 못한 트랙은 남겨 두지 않는다.
        for t in spare.values where t.segments.allSatisfy(\.isEmpty) { comp.removeTrack(t) }

        // 소리: 원본 트랙들은 그대로 섞고, 배경 음악은 작게 깔아 끝에서 줄인다.
        // 아무것도 놓지 못한 소리 트랙(끊긴 녹화에서 소리가 든 앞부분을 잘라 낸 때)이 남아 있으면 맥은 까닭 없이 내보내기를 그친다("Operation Stopped").
        let mix = AVMutableAudioMix(), bare = cA.filter { $0.segments.allSatisfy(\.isEmpty) }
        bare.forEach(comp.removeTrack)
        var params = cA.enumerated().filter { !bare.contains($1) }.map { i, t in
            let q = AVMutableAudioMixInputParameters(track: t)
            q.audioTimePitchAlgorithm = .varispeed   // 소리를 아직 만들지 않은 곳에만 걸린다. 다른 것은 시간이 밀린다(Pace.swift)
            // 말소리 트랙과 나머지(컴퓨터 소리)는 크기를 따로 정한다. 거기에 영상마다 정한 크기를 곱한다.
            for v in volumes { level(q, (i == p.settings.voiceTrack(v.tracks) ? p.settings.micVolume : p.settings.systemVolume) * v.volume, v.range) }
            return q
        }
        // 소리 레이어(음성·효과음): 시작한 자리에서 끊지 않고 끝까지 낸다. 겹치면 다른 트랙에 놓는다.
        var lanes: [(track: AVMutableCompositionTrack, param: AVMutableAudioMixInputParameters)] = []
        for q in layers.filter({ $0.kind == .sound }).sorted(by: { $0.start < $1.start }) {
            guard let path = q.voice.flatMap({ $0.there ? $0.path : nil }) ?? q.path, let seg = placed.first(where: { $0.end > q.start && $0.start < q.end }),
                  let m = try? await load(path), let a = m.audio.first else { continue }
            let at = time(seg.outStart + max(0, q.start - seg.start) / seg.speed)
            let len = CMTimeMinimum(CMTimeMinimum(time(min(m.duration, q.end - q.start)), a.end), cursor - at)
            guard len.seconds > 0.02 else { continue }
            var i = lanes.firstIndex { $0.track.timeRange.end <= at }
            if i == nil, lanes.count < 16, let t = comp.addMutableTrack(withMediaType: .audio, preferredTrackID: CMPersistentTrackID(60 + lanes.count)) {
                lanes.append((t, AVMutableAudioMixInputParameters(track: t)))
                i = lanes.count - 1
            }
            guard let i else { continue }
            let t = lanes[i].track, free = t.timeRange.end.isNumeric ? t.timeRange.end : .zero   // 앞의 소리가 끝난 자리. 빈 트랙의 끝은 숫자가 아니다
            if t.timeRange.end < at { t.insertEmptyTimeRange(CMTimeRange(start: t.timeRange.end, end: at)) }
            guard (try? t.insertTimeRange(CMTimeRange(start: .zero, duration: len), of: a.track, at: at)) != nil else { continue }
            level(lanes[i].param, q.volume ?? 1, CMTimeRange(start: free, end: at + len))
            key += "\(path)|\(at.seconds)|\(len.seconds)\n"
        }
        params += lanes.map(\.param)
        if let mp = p.settings.musicPath, FileManager.default.fileExists(atPath: mp) {
            let mAsset = AVURLAsset(url: URL(fileURLWithPath: mp))
            if let mT = try? await mAsset.loadTracks(withMediaType: .audio).first, let real = try? await Real.measure(mAsset), case let mDur = real.ends[mT.trackID] ?? real.length, mDur.seconds > 0.5,
               let cM = comp.addMutableTrack(withMediaType: .audio, preferredTrackID: 30) {
                sources.append(mAsset)
                key += "music \(mp)|\(mDur.seconds)\n"
                var at = CMTime.zero
                while at < cursor {   // 영상보다 짧은 음악은 되풀이한다
                    let len = CMTimeMinimum(mDur, cursor - at)
                    try cM.insertTimeRange(CMTimeRange(start: .zero, duration: len), of: mT, at: at)
                    at = at + len
                }
                let mp = AVMutableAudioMixInputParameters(track: cM)
                let v = p.settings.musicVolume, tail = CMTimeMinimum(time(2), cursor), out = cursor - tail
                if let duck = p.duck, !duck.isEmpty {
                    // 말하는 동안 줄이는 곡선. 구간이 겹치면 맥이 앱을 죽이므로, 꺾이는 점을 차례로 이어 한 줄로 놓는다.
                    let from = placed.first?.outStart ?? 0
                    let curve = duck.map { (at: time($0[0] + from), v: $0[1]) }
                    func low(_ t: CMTime) -> Double {
                        guard let i = curve.lastIndex(where: { $0.at <= t }) else { return curve[0].v }
                        guard i + 1 < curve.count, curve[i + 1].at > curve[i].at else { return curve[i].v }
                        return curve[i].v + (curve[i + 1].v - curve[i].v) * ((t - curve[i].at).seconds / (curve[i + 1].at - curve[i].at).seconds)
                    }
                    func loud(_ t: CMTime) -> Float { Float(v * low(t) * (t <= out ? 1 : max(0, (cursor - t).seconds / tail.seconds))) }
                    let points = ([.zero, out, cursor] + curve.map(\.at).filter { $0 > .zero && $0 < cursor }).sorted()
                    for (a, b) in zip(points, points.dropFirst()) where b > a { mp.setVolumeRamp(fromStartVolume: loud(a), toEndVolume: loud(b), timeRange: CMTimeRange(start: a, end: b)) }
                } else {
                    mp.setVolume(Float(v), at: .zero)
                    mp.setVolumeRamp(fromStartVolume: Float(v), toEndVolume: 0, timeRange: CMTimeRange(start: out, duration: tail))
                }
                params.append(mp)
            }
        }
        mix.inputParameters = params

        // 짧은 쪽을 기준으로 줄인다(세로 영상도 또렷하게). 크기를 정해 주지 않으면(내보낼 때) 4K까지만 낸다.
        // 그보다 크면 맥의 H.264가 말없이 줄이거나 초당 장수를 반으로 떨어뜨린다. 윈도우 엔진(soft/plan.rs)과 같은 식이다.
        let k = min(1, maxHeight.map { $0 / min(natural.width, natural.height) } ?? min(3840 / max(natural.width, natural.height), (8_294_400 / (natural.width * natural.height)).squareRoot()))
        let video = AVMutableVideoComposition()
        video.customVideoCompositorClass = DuoCompositor.self
        video.frameDuration = CMTime(value: 1, timescale: 30)
        video.renderSize = CGSize(width: (natural.width * k / 2).rounded() * 2, height: (natural.height * k / 2).rounded() * 2)
        video.instructions = instructions
        return Built(composition: comp, video: video, audioMix: mix, segments: placed, key: key, waiting: waiting, sources: sources)
    }
}
