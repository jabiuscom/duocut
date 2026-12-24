import AVFoundation

/// 파일에 적힌 것과 실제로 들어 있는 것은 다를 수 있다. 녹화가 끊기거나(정전, 앱이 꺼짐) 복사가 덜 된 파일은 적힌 길이보다 짧다.
/// 맥은 그런 파일의 없는 곳을 읽다가 오류를 내거나 영영 기다린다(내보내기가 끝나지 않는다). 그래서 있는 곳까지만 쓴다.
enum Real {
    typealias Found = (length: CMTime, ends: [CMPersistentTrackID: CMTime])
    /// 이미 잰 파일(이름·크기·바뀐 때). 편집할 때마다 같은 파일을 새로 여는데, 두 시간짜리 녹화는 재는 데 7ms쯤 든다.
    nonisolated(unsafe) private static var known: [String: Found] = [:]
    private static let lock = NSLock()

    /// 파일의 실제 길이와, 도중에 끊긴 트랙마다 어디까지 들어 있는지. 온전한 트랙은 ends에 없고, 쓸 것이 없는 트랙은 0이다.
    static func measure(_ asset: AVURLAsset) async throws -> Found {
        var s = stat()
        let key = stat(asset.url.path, &s) == 0 ? "\(asset.url.path)|\(s.st_size)|\(s.st_mtimespec.tv_sec).\(s.st_mtimespec.tv_nsec)" : ""
        if let old = lock.withLock({ known[key] }) { return old }
        let said = try await asset.load(.duration), tracks = try await asset.load(.tracks)
        var ends: [CMPersistentTrackID: CMTime] = [:], last = CMTime.zero
        for t in tracks where t.mediaType == .video || t.mediaType == .audio {
            let all = try await t.load(.timeRange).end, end = await end(t)
            ends[t.trackID] = end
            last = CMTimeMaximum(last, end ?? all)
        }
        let length = ends.isEmpty ? said : CMTimeMinimum(said, last)
        // 맥이 풀지 못하는 소리 트랙(DTS, 예전 맥에서는 아이폰의 공간 음향)은 빈 것으로 친다. 하나라도 섞이면 내보내기가 통째로 그친다. 그런 것뿐이면 두어서, 읽는 쪽이 까닭을 알리게 한다.
        let sounds = tracks.filter { $0.mediaType == .audio }
        var deaf: [AVAssetTrack] = []
        for t in sounds where (try? await t.load(.isDecodable)) == false { deaf.append(t) }
        if deaf.count < sounds.count { for t in deaf { ends[t.trackID] = .zero } }
        let found = (length: length, ends: ends)
        if !key.isEmpty { lock.withLock { known[key] = found } }
        return found
    }

    /// 이 트랙이 들어 있는 곳까지의 시간. 온전하거나 알 수 없는 형식(mp3 등)이면 nil. 긴 녹화도 몇 ms면 된다.
    static func end(_ t: AVAssetTrack) async -> CMTime? {
        guard let c = t.makeSampleCursorAtLastSampleInDecodeOrder(), let home = c.currentChunkStorageURL else { return nil }
        var s = stat()   // URL의 fileSizeKey는 링크로 넣은 파일에서 링크 자체의 크기를 준다
        guard stat(home.path, &s) == 0 else { return nil }
        // 다른 파일의 장면을 가리키기만 하는 영상도 있다. 그런 곳은 크기를 견줄 수 없으므로 있는 것으로 친다.
        func there() -> Bool { let r = c.currentSampleStorageRange; return r.offset + r.length <= s.st_size || c.currentChunkStorageURL != home }
        if there() { return nil }
        // 끝에서부터 건너뛰는 폭을 두 배씩 넓혀 있는 것을 찾고, 그 사이를 반씩 좁힌다. at·bad·good은 끝에서 몇 번째인지.
        var at: Int64 = 0, bad: Int64 = 0, good: Int64 = 1
        func go(_ n: Int64) { at -= c.stepInDecodeOrder(byCount: at - n) }
        go(good)
        while !there() {
            if at < good { return .zero }   // 맨 앞의 것도 없다
            bad = at; good *= 2
            go(good)
        }
        good = at
        while good - bad > 1 {
            go((good + bad) / 2)
            if there() { good = at } else { bad = at }
        }
        go(bad)
        // 담긴 차례와 보이는 차례는 조금 다르다(B프레임). 없는 것 가운데 가장 먼저 보일 것의 앞까지만 온전하다.
        var gone = c.presentationTimeStamp
        for _ in 0..<32 where c.stepInDecodeOrder(byCount: 1) == 1 { gone = CMTimeMinimum(gone, c.presentationTimeStamp) }
        return await parts(t).filter { $0.source.end > gone }.map { $0.target.start + CMTimeMaximum(.zero, gone - $0.source.start) }.min()
    }

    /// 장면이 들어 있는 구간. 소리보다 늦게 시작하거나 먼저 끝나는 영상이 많다. 그릴 때 쓰는 1/600초 단위로, 안쪽으로 맞춘다.
    static func cover(_ t: AVAssetTrack, end: CMTime?) async -> CMTimeRange {
        let p = await parts(t)
        guard let a = p.first, let b = p.last else { return .zero }
        // 끊겨도 남도록 조각조각 적은 녹화는 첫 장면이 조금 뒤에 있어도 그렇다고 적혀 있지 않다. 첫 장면의 시간을 직접 본다.
        let first = t.makeSampleCursorAtFirstSampleInDecodeOrder()?.presentationTimeStamp ?? a.source.start
        let from = (a.target.start + CMTimeMaximum(.zero, first - a.source.start)).convertScale(600, method: .roundTowardPositiveInfinity)
        let to = CMTimeMinimum(b.target.end, end ?? .positiveInfinity).convertScale(600, method: .roundTowardNegativeInfinity)
        return from < to ? CMTimeRange(start: from, end: to) : .zero
    }

    private static func parts(_ t: AVAssetTrack) async -> [CMTimeMapping] { ((try? await t.load(.segments)) ?? []).filter { !$0.isEmpty }.map(\.timeMapping) }
}
