import Foundation

/// 인식한 낱말 하나. s~e는 그 파일 안의 시간(초).
struct Spoken: Codable, Equatable {
    var s: Double
    var e: Double
    var t: String
    var mid: Double { (s + e) / 2 }
}

/// 대본에 보이는 조각: 낱말이거나 말이 없는 쉼. 시간은 타임라인 초.
struct Token: Equatable {
    var start: Double
    var end: Double
    var text: String             // 쉼이면 빈 글자
    var cut = false
    var word = -1                // 낱말 번호 (쉼은 -1). MCP에서 이 번호로 가리킨다
    var clip = 0
    var path = ""
    var fileStart = 0.0          // 파일 안에서의 시작 (글자를 고칠 때 찾는 값)
    var isPause: Bool { word < 0 }
    var mid: Double { (start + end) / 2 }
}

extension Project {
    static let pauseMin = 0.7

    /// 타임라인 순서로 늘어놓은 낱말과 쉼.
    func tokens() -> [Token] {
        guard let words, !words.isEmpty else { return [] }
        var list: [Token] = []
        for (i, (c, a)) in zip(track, clipStarts).enumerated() {
            for w in words[c.path] ?? [] where w.mid >= c.start && w.mid < c.end {
                list.append(Token(start: a + max(w.s, c.start) - c.start, end: a + min(w.e, c.end) - c.start, text: w.t, word: list.count, clip: i, path: c.path, fileStart: w.s))
            }
        }
        guard !list.isEmpty else { return [] }
        var out: [Token] = [], cursor = 0.0
        for w in list {
            if w.start - cursor >= Self.pauseMin { out.append(Token(start: cursor, end: w.start, text: "")) }
            out.append(w)
            cursor = max(cursor, w.end)
        }
        if duration - cursor >= Self.pauseMin { out.append(Token(start: cursor, end: duration, text: "")) }
        // 자른 구간은 겹치지 않게 정렬되어 있어서 한 번만 훑으면 된다.
        let cuts = cuts
        var k = 0
        for i in out.indices {
            let m = out[i].mid
            while k < cuts.count, cuts[k].1 <= m { k += 1 }
            out[i].cut = k < cuts.count && cuts[k].0 <= m
        }
        return out
    }

    /// 고른 조각들을 이어진 덩어리로 묶는다.
    static func runs(_ picked: Set<Int>) -> [ClosedRange<Int>] {
        var out: [ClosedRange<Int>] = []
        for i in picked.sorted() {
            if let l = out.last, l.upperBound == i - 1 { out[out.count - 1] = l.lowerBound...i } else { out.append(i...i) }
        }
        return out
    }

    /// 덩어리를 지울 때 자를 구간. 낱말이 잘리거나 틱 소리가 나지 않게 앞뒤의 가장 조용한 곳을 고른다.
    /// quiet(가까운 시간, 아래 끝, 위 끝)는 그 사이에서 가장 조용한 시간을 돌려준다.
    func cutSpan(_ ts: [Token], _ r: ClosedRange<Int>, quiet: (Double, Double, Double) -> Double) -> (Double, Double) {
        let f = ts[r.lowerBound], l = ts[r.upperBound], cuts = cuts, starts = clipStarts
        let prev = r.lowerBound > 0 ? ts[r.lowerBound - 1] : nil, next = r.upperBound + 1 < ts.count ? ts[r.upperBound + 1] : nil
        var a: Double, b: Double
        if f.isPause { a = prev == nil ? f.start : f.start + 0.15 } else {
            let floor = max(starts[f.clip], prev.map { $0.isPause ? $0.start : $0.end } ?? 0)
            let gap = max(0, f.start - floor)
            a = max(floor + min(0.08, gap / 2), f.start - 0.25)
            a = quiet(a, max(starts[f.clip], floor - 0.03), min(f.start + 0.03, f.mid))
        }
        if l.isPause { b = next == nil ? l.end : l.end - 0.15 } else {
            let clipEnd = starts[l.clip] + track[l.clip].length
            let ceil = min(clipEnd, next.map { $0.isPause ? $0.end : $0.start } ?? duration)
            b = l.end + min(0.06, max(0, ceil - l.end) / 2)
            b = quiet(b, max(l.end - 0.03, l.mid), min(clipEnd, max(b, min(ceil + 0.03, l.end + 0.12))))
        }
        // 바로 옆이 이미 잘려 있으면 사이에 짧은 조각이 남지 않게 붙인다.
        if let prev, prev.cut, let c = cuts.last(where: { $0.1 <= a + 0.001 && $0.1 > prev.start }), a - c.1 < 0.6 { a = c.1 }
        if let next, next.cut, let c = cuts.first(where: { $0.0 >= b - 0.001 && $0.0 < next.end }), c.0 - b < 0.6 { b = c.0 }
        return (a, b)
    }

    /// 고른 조각을 지운다. 자른 덩어리 수를 돌려준다.
    mutating func cutTokens(_ ts: [Token], _ picked: Set<Int>, quiet: (Double, Double, Double) -> Double) -> Int {
        var n = 0
        for r in Self.runs(picked) where ts[r].contains(where: { !$0.cut }) {
            let (a, b) = cutSpan(ts, r, quiet: quiet)
            guard b - a >= 0.05 else { continue }
            let said = ts[r].filter { !$0.isPause }.map(\.text).joined(separator: " ")
            proposals.append(Proposal(kind: .cut, status: .accepted, origin: "manual", start: a, end: b,
                                      note: said.isEmpty ? "대본에서 쉼 지움" : "대본에서 지움: " + (said.count > 30 ? said.prefix(30) + "…" : said)))
            n += 1
        }
        return n
    }

    /// 고른 조각을 되살린다. 그 조각만 들어 있던 자르기는 통째로 풀고, 더 넓은 자르기는 그 부분만 도려낸다.
    mutating func restoreTokens(_ ts: [Token], _ picked: Set<Int>) {
        for r in Self.runs(picked) where ts[r].contains(where: \.cut) {
            let f = ts[r.lowerBound], l = ts[r.upperBound]
            let before = r.lowerBound > 0 ? ts[r.lowerBound - 1].end : 0, after = r.upperBound + 1 < ts.count ? ts[r.upperBound + 1].start : duration
            let a = f.isPause ? f.start : max(f.start - 0.08, min(f.start, before)), b = l.isPause ? l.end : min(l.end + 0.08, max(l.end, after))
            var out: [Proposal] = []
            for q in proposals {
                guard q.kind == .cut, q.active, q.end > a, q.start < b else { out.append(q); continue }
                let inside = ts.indices.filter { ts[$0].mid >= q.start && ts[$0].mid < q.end }
                if !inside.isEmpty, inside.allSatisfy(picked.contains) {
                    if q.origin == "auto" { var x = q; x.status = .rejected; out.append(x) }
                    continue
                }
                var left = q, right = q
                left.end = a; right.start = b
                right.id = Proposal(kind: .cut).id
                if q.note.hasPrefix("대본에서 지움") { left.note = "대본에서 지움"; right.note = left.note }
                let keepLeft = left.end - left.start >= 0.1
                if keepLeft { out.append(left) } else { right.id = q.id }
                if right.end - right.start >= 0.1 { out.append(right) }
            }
            proposals = out
        }
    }

    /// 자막에서 대본으로 지운 말을 뺀 레이어들. 자막 자체는 고치지 않으므로 되살리면 글자도 돌아온다.
    var spokenLayers: [Proposal] {
        let list = layers
        guard words != nil, list.contains(where: { $0.kind == .caption && $0.origin == "auto" }) else { return list }
        let ts = tokens().filter { !$0.isPause }
        guard ts.contains(where: \.cut) else { return list }
        return list.compactMap { q in
            guard q.kind == .caption, q.origin == "auto", let text = q.text else { return q }
            let mine = Self.within(ts, q)
            guard mine.contains(where: \.cut) else { return q }
            var parts = CaptionText.parse(text), drop: Set<Int> = []
            for (w, p) in Self.match(mine, parts) where mine[w].cut { drop.insert(p) }
            guard !drop.isEmpty else { return q }
            let last = drop.contains(parts.count - 1)
            parts = parts.enumerated().filter { !drop.contains($0.offset) }.map(\.element)
            guard !parts.isEmpty else { return nil }
            var x = q, left = Self.join(parts)
            while last, let c = left.last, c == "." || c == "," { left.removeLast() }   // 끝의 말이 빠져서 남은 쉼표는 뗀다
            x.text = left
            return x
        }
    }

    /// 자막 시간 안에서 말한 낱말들.
    private static func within(_ ts: [Token], _ q: Proposal) -> ArraySlice<Token> {
        var lo = 0, hi = ts.count   // 시간 순서라 앞쪽은 이분 탐색으로 건너뛴다
        while lo < hi { let m = (lo + hi) / 2; if ts[m].mid < q.start { lo = m + 1 } else { hi = m } }
        var end = lo
        while end < ts.count, ts[end].mid < q.end { end += 1 }
        return ts[lo..<end]
    }
    static func bare(_ s: String) -> String { s.lowercased().filter { $0.isLetter || $0.isNumber } }
    /// 낱말과 자막 글자를 짝짓는다. 같은 글자끼리 차례를 지켜 가장 많이 짝짓고, 그 사이에 남은 수가 서로 같으면 고친 글자로 보고 순서대로 짝짓는다.
    private static func match(_ ts: ArraySlice<Token>, _ parts: [CaptionText.Word]) -> [(Int, Int)] {
        let a = ts.map { bare($0.text) }, b = parts.map { bare($0.text) }, n = a.count, m = b.count, lo = ts.startIndex
        var most = [[Int]](repeating: [Int](repeating: 0, count: m + 1), count: n + 1)   // 뒤쪽만 볼 때 짝지을 수 있는 가장 많은 수
        for i in (0..<n).reversed() { for j in (0..<m).reversed() { most[i][j] = a[i] == b[j] ? most[i + 1][j + 1] + 1 : max(most[i + 1][j], most[i][j + 1]) } }
        var out: [(Int, Int)] = [], i = 0, j = 0, from = (0, 0)
        while true {
            let end = i == n || j == m
            if end { (i, j) = (n, m) }
            if end || a[i] == b[j] {
                if i - from.0 == j - from.1 { for k in 0..<(i - from.0) { out.append((lo + from.0 + k, from.1 + k)) } }
                if end { return out }
                out.append((lo + i, j)); i += 1; j += 1; from = (i, j)
            } else if most[i + 1][j] >= most[i][j + 1] { i += 1 } else { j += 1 }
        }
    }
    private static func join(_ parts: [CaptionText.Word]) -> String {
        parts.map { ($0.emph ? "*\($0.text)*" : $0.text) + ($0.sep.isEmpty ? " " : $0.sep) }.joined().trimmingCharacters(in: .whitespacesAndNewlines)
    }
}
