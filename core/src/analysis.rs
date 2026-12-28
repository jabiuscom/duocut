//! 소리 크기와 화면 변화만 보고 하는 분석. 파일을 읽는 일은 엔진이 한다.
use crate::model::*;
use std::collections::HashMap;

pub const WINDOW: f64 = 0.03;
/// 소리가 아예 없는 자리(빈 화면, 그림, 소리 트랙이 없는 영상). 녹음된 고요함은 -140이다.
const NONE: f32 = -120.0;

pub struct Silence { pub ranges: Vec<(f64, f64)>, pub threshold: f64 }

/// 분석에 쓰는 소리의 초당 표본 수. 어느 운영체제든 이 값으로 읽어 온다.
pub const RATE: f64 = 16000.0;

/// 30ms마다의 소리 크기(dB).
pub fn envelope_db(x: &[f32]) -> Vec<f32> {
    x.chunks_exact((RATE * WINDOW) as usize).map(|c| {
        let rms = (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt();
        20.0 * (if rms.is_finite() { rms.max(1e-7) } else { 1e-7 }).log10()   // 깨진 소리는 무음으로 본다
    }).collect()
}

/// 여러 칸을 한꺼번에 더해 CPU의 묶음 계산을 쓰게 한다.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut s = [0f32; 16];
    let (x, y) = (a.chunks_exact(16), b.chunks_exact(16));
    let tail: f32 = x.remainder().iter().zip(y.remainder()).map(|(a, b)| a * b).sum();
    for (p, q) in x.zip(y) { for i in 0..16 { s[i] += p[i] * q[i]; } }
    s.iter().sum::<f32>() + tail
}

/// 두 소리가 가장 잘 겹치는 자리 (얼굴 시간 − 화면 시간, 일치도). ±3초 안에서 찾는다.
pub fn sync_offset(face: &[f32], screen: &[f32]) -> Option<(f64, f64)> {
    let half = |x: &[f32]| x.chunks_exact(2).map(|c| (c[0] + c[1]) / 2.0).collect::<Vec<f32>>();
    let (a, b, sr) = (half(face), half(screen), RATE / 2.0);
    let l = (3.0 * sr) as usize;
    let n = a.len().min(b.len()).min((90.0 * sr) as usize).checked_sub(2 * l).filter(|n| *n as f64 > 2.0 * sr)?;
    let base = &b[l..l + n];
    let (at, best) = (0..=2 * l).map(|i| (i, dot(&a[i..i + n], base))).max_by(|x, y| x.1.total_cmp(&y.1).then(y.0.cmp(&x.0)))?;
    let norm = (dot(&a[at..at + n], &a[at..at + n]) as f64 * dot(base, base) as f64).sqrt();
    (norm > 0.0 && norm.is_finite() && best.is_finite()).then(|| ((at as f64 - l as f64) / sr, best as f64 / norm))
}

/// 말소리가 없는 구간. 말소리 자체가 없으면 None.
pub fn silences(db: &[f32], st: &Settings, duration: f64) -> Option<Silence> {
    if db.len() <= 10 { return None; }
    // 제 소리가 없는 장면(빈 화면, 그림)은 견주는 데 넣지 않는다. 넣으면 기준이 바닥까지 내려가 진짜 쉬는 곳을 못 찾는다.
    let mut sorted: Vec<f32> = db.iter().copied().filter(|x| *x != NONE).collect();
    if sorted.is_empty() { return None; }
    sorted.sort_by(f32::total_cmp);
    let at = |q: f64| sorted[(sorted.len() as f64 * q) as usize] as f64;
    let (floor, high) = (at(0.15), at(0.95));
    let thr = match st.silence_threshold_db { Some(t) => t, None => { if high - floor < 8.0 { return None; } floor + ((high - floor) * 0.3).max(6.0) } };
    let mut speech: Vec<bool> = db.iter().map(|&x| x as f64 > thr).collect();
    let n = speech.len();
    // 0.1초보다 짧은 소리(딸깍 등)는 말로 치지 않는다.
    let mut i = 0;
    while i < n {
        if !speech[i] { i += 1; continue; }
        let mut j = i;
        while j < n && speech[j] { j += 1; }
        if j - i < 3 { speech[i..j].fill(false); }
        i = j;
    }
    let mut ranges = vec![];
    i = 0;
    while i < n {
        if speech[i] { i += 1; continue; }
        let mut j = i;
        while j < n && !speech[j] { j += 1; }
        let (a, b) = (i as f64 * WINDOW, if j == n { duration } else { j as f64 * WINDOW });
        if b - a >= st.silence_min {
            let s = if i == 0 { 0.0 } else { a + st.silence_pad };
            let e = if j == n { duration } else { b - st.silence_pad };
            if e - s >= 0.3 { ranges.push((s, e)); }
        }
        i = j;
    }
    Some(Silence { ranges, threshold: thr })
}

/// 음성 인식에 넣을 말한 구간들 (20초 이하).
pub fn speech_regions(db: &[f32], st: &Settings, duration: f64) -> Vec<(f64, f64)> {
    let tight = Settings { silence_min: 0.6, silence_pad: 0.1, ..st.clone() };
    let mut gaps = silences(db, &tight, duration).map_or(vec![], |s| s.ranges);
    gaps.push((duration, duration));
    let (mut out, mut cursor) = (vec![], 0.0);
    for g in gaps {
        let mut a = cursor;
        while g.0 - a > 0.3 { let b = f64::min(g.0, a + 20.0); out.push((a, b)); a = b; }
        cursor = g.1;
    }
    out
}

/// 가장 조용한 시간을 찾는다. 소리를 모르면 준 시간을 그대로 쓴다.
pub fn quiet(db: &[f32], t: f64, lo: f64, hi: f64) -> f64 {
    let (a, b) = (lo.max(t - 0.06), hi.min(t + 0.06));
    if b <= a { return t.max(lo).min(lo.max(hi)); }
    let first = (a / WINDOW).ceil().max(0.0) as usize;
    let last = first.max(((b / WINDOW) as usize).saturating_sub(1));
    if last >= db.len() || (last + 1) as f64 * WINDOW > b + 0.001 { return t; }
    let mid = |i: usize| (i as f64 + 0.5) * WINDOW;
    let i = (first..=last).min_by(|&x, &y| db[x].total_cmp(&db[y]).then((mid(x) - t).abs().total_cmp(&(mid(y) - t).abs()))).unwrap();
    if db[i] <= -119.0 { return t; }
    mid(i).max(a).min(b)
}

/// 화면이 얼마나 바뀌는지 (0 = 그대로).
#[derive(Clone, Debug, Default, serde::Deserialize, serde::Serialize)]
pub struct Activity { pub step: f64, pub values: Vec<f32> }

/// 파일마다 읽어 둔 분석 재료.
#[derive(Default, Clone)]
pub struct Files { pub db: HashMap<String, Vec<Vec<f32>>>, pub activity: HashMap<String, Activity> }

impl Files {
    /// 타임라인 순서로 이은 소리 크기(dB, 30ms 간격). n은 0 = 말소리, 1 = 컴퓨터 소리.
    pub fn timeline_db(&self, p: &Project, n: usize) -> Vec<f32> {
        let mut out = vec![NONE; (p.duration / WINDOW) as usize];
        for (c, a) in p.track().iter().zip(p.clip_starts()) {
            // 담아 둔 순서는 파일의 트랙 순서다. 말소리가 2번 트랙이면 둘을 바꿔 읽는다.
            let Some(f) = self.db.get(&c.path).and_then(|f| f.get(n ^ p.settings.voice_track(f.len()))) else { continue };
            let (lo, hi) = ((a / WINDOW).ceil() as usize, out.len().min(((a + c.length()) / WINDOW) as usize));
            for i in lo..hi {
                let j = (i as f64 * WINDOW - a + c.start) / WINDOW + 0.001;
                if j >= 0.0 { if let Some(&v) = f.get(j as usize) { out[i] = v; } }
            }
        }
        out
    }
    pub fn timeline_activity(&self, p: &Project) -> Activity {
        let (track, starts) = (p.track(), p.clip_starts());
        let step = track.iter().filter_map(|c| self.activity.get(&c.path)).map(|a| a.step).min_by(f64::total_cmp).unwrap_or(1.0);
        let n = ((p.duration / step).ceil() as usize).max(1);
        let values = (0..n).map(|i| {
            let t = (i as f64 + 0.5) * step;
            let k = starts.iter().rposition(|&a| a <= t.min(p.duration - 0.01) + 0.0005).unwrap_or(0);
            let Some(a) = track.get(k).and_then(|c| self.activity.get(&c.path)).filter(|a| !a.values.is_empty()) else { return 0.0 };
            a.values[(((t - starts[k] + track[k].start) / a.step).max(0.0) as usize).min(a.values.len() - 1)]
        }).collect();
        Activity { step, values }
    }
}

const KEEP: &str = "말 없이 화면만 움직이는 구간";

/// 자동 제안 가운데 ours인 것을 새로 만든 것으로 바꾼다. 사용자가 이미 받아들이거나 거른 자리에 같은 제안이 또 나오면 그 판단을 이어받는다.
/// 대기 중인 자르기도 결과에 들어가므로, 이어받지 않으면 다시 만들 때마다 걸러 낸 자르기가 되살아난다.
fn renew(p: &mut Project, ours: impl Fn(&Proposal) -> bool, new: Vec<Proposal>) {
    let (was, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut p.proposals).into_iter().partition(|q| q.origin == "auto" && ours(q));
    p.proposals = rest;
    // 설정을 바꾸면 끝이 조금씩 달라진다. 새 것의 절반 넘게 덮고 있으면 같은 자리로 본다.
    let judged = |q: &Proposal| was.iter().find(|w| w.status != Status::Pending && (w.kind, w.layout) == (q.kind, q.layout) && w.end.min(q.end) - w.start.max(q.start) > (q.end - q.start) / 2.0).map(|w| w.status);
    p.proposals.extend(new.into_iter().map(|q| Proposal { status: judged(&q).unwrap_or(q.status), ..q }));
}

pub fn put_sync(p: &mut Project, r: Option<(f64, f64)>) -> String {
    let Some((offset, sure)) = r.filter(|r| r.1 >= 0.3) else { return "싱크: 두 영상의 소리가 충분히 겹치지 않아 맞추지 못했습니다".into() };
    let ms = (offset * 1000.0).round() as i64;
    let text = if ms == 0 { "두 영상이 이미 맞습니다".to_string() } else { format!("얼굴 영상을 {}ms {}", ms.abs(), if ms > 0 { "앞당김" } else { "늦춤" }) };
    p.proposals.retain(|q| !(q.kind == Kind::Sync && q.origin == "auto"));
    let mut q = Proposal::new(Kind::Sync, 0.0, 0.0).note(format!("{text} (일치도 {}%)", (sure * 100.0) as i64));
    q.offset = Some(offset);
    p.proposals.push(q);
    format!("싱크: {text}")
}

pub fn put_silence(p: &mut Project, db: &[f32], act: &Activity) -> String {
    let st = p.settings.clone();
    let Some(sil) = silences(db, &st, p.duration) else { return "무음: 말소리를 찾지 못해 자르지 않았습니다".into() };
    let (mut cuts, mut kept): (Vec<(f64, f64)>, Vec<(f64, f64)>) = (vec![], vec![]);
    // 제 소리가 없는 장면은 말을 쉰 것이 아니다. 자르지 않는다.
    let (mut ranges, least) = (sil.ranges, (st.silence_min - 2.0 * st.silence_pad - 0.001).max(0.3));
    for (a, c) in p.clip_starts().into_iter().zip(p.track()) {
        let b = a + c.length();
        if db.iter().take((b / WINDOW) as usize).skip((a / WINDOW).ceil() as usize).any(|x| *x != NONE) { continue; }
        ranges = ranges.into_iter().flat_map(|(s, e)| [(s, e.min(a)), (s.max(b), e)]).filter(|r| r.1 - r.0 >= least).collect();
    }
    if st.keep_active_silence && !act.values.is_empty() {
        for r in ranges {
            let mut runs: Vec<(f64, f64, bool)> = vec![];
            let mut t = r.0;
            while t < r.1 - 0.001 {
                let i = ((t / act.step) as usize).min(act.values.len() - 1);
                let next = if i >= act.values.len() - 1 { r.1 } else { r.1.min((i + 1) as f64 * act.step) };
                let moving = act.values[i] > 0.01;
                match runs.last_mut() { Some(l) if l.2 == moving => l.1 = next, _ => runs.push((t, next, moving)) }
                t = next.max(t + 0.001);
            }
            // 아주 짧은 움직임(2초 미만)은 멈춘 것으로 본다.
            let mut merged: Vec<(f64, f64, bool)> = vec![];
            for u in runs {
                let moving = u.2 && u.1 - u.0 >= 2.0;
                match merged.last_mut() { Some(l) if l.2 == moving => l.1 = u.1, _ => merged.push((u.0, u.1, moving)) }
            }
            // 통째로 멈춰 있는 쉼은 최소 길이를 이미 넘겼다(양옆의 여유를 뗀 뒤라 다시 재면 짧게 나온다). 움직임이 갈라 놓은 조각만 다시 잰다.
            let whole = merged.len() == 1;
            for m in merged { if m.2 { kept.push((m.0, m.1)) } else if whole || m.1 - m.0 >= st.silence_min { cuts.push((m.0, m.1)) } }
        }
    } else { cuts = ranges; }
    let face = p.has_face();
    let mut new: Vec<Proposal> = cuts.iter().map(|c| Proposal::new(Kind::Cut, c.0, c.1).note(format!("말이 없는 {:.1}초", c.1 - c.0))).collect();
    if face { new.extend(kept.iter().map(|c| { let mut q = Proposal::new(Kind::Layout, c.0, c.1).note(KEEP); q.layout = Some(Layout::ScreenOnly); q })); }
    renew(p, |q| q.kind == Kind::Cut || (q.kind == Kind::Layout && q.note == KEEP), new);
    let sum = |v: &[(f64, f64)]| v.iter().fold(0.0, |s, c| s + c.1 - c.0);
    let mut out = format!("무음: {}곳, 총 {:.1}초 자르기 제안", cuts.len(), sum(&cuts));
    if !kept.is_empty() { out += &format!(" · 말 없이 화면만 움직이는 {}곳({:.1}초)은 남김", kept.len(), sum(&kept)); }
    out
}

pub fn put_layout(p: &mut Project, db: &[f32], act: &Activity) -> String {
    if !p.has_face() { return "화면 구성: 얼굴 영상이 없습니다".into(); }
    let Some(sil) = silences(db, &p.settings, p.duration) else { return "화면 구성: 말소리를 찾지 못해 제안하지 않았습니다".into() };
    let speech = |a: f64, b: f64| {
        let (i, j) = ((a / WINDOW) as usize, db.len().min((b / WINDOW) as usize));
        if j <= i { 0.0 } else { db[i..j].iter().filter(|&&x| x as f64 > sil.threshold).count() as f64 / (j - i) as f64 }
    };
    let mut spans: Vec<(f64, f64, Layout, &str)> = vec![];
    let mut find = |test: &dyn Fn(f32) -> bool, min: f64, face: bool| {
        let v = &act.values;
        let mut i = 1; // 첫 값은 비교 대상이 없다
        while i < v.len() {
            if !test(v[i]) { i += 1; continue; }
            let mut j = i;
            while j < v.len() && test(v[j]) { j += 1; }
            let (a, b) = (i as f64 * act.step, j as f64 * act.step);
            if b - a >= min {
                if !face { spans.push((a, b, Layout::ScreenOnly, "화면이 크게 바뀌는 구간")) } else if speech(a, b) > 0.3 { spans.push((a, b, Layout::FaceFull, "화면이 멈춰 있고 말하는 구간")) }
            }
            i = j;
        }
    };
    find(&|x| x < 0.004, 8.0, true);
    find(&|x| x > 0.05, 6.0, false);
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    renew(p, |q| q.kind == Kind::Layout && q.note != KEEP, spans.iter().map(|s| { let mut q = Proposal::new(Kind::Layout, s.0, s.1).note(s.3); q.layout = Some(s.2); q }).collect());
    if spans.is_empty() { format!("화면 구성: 바꿀 구간을 찾지 못해 기본({})으로 둡니다", p.settings.default_layout.label()) } else { format!("화면 구성: {}곳 제안", spans.len()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 어긋난_만큼_찾는다() {
        let mut r = 1u32;
        let x: Vec<f32> = (0..(RATE * 20.0) as usize).map(|_| { r = r.wrapping_mul(1664525).wrapping_add(1013904223); (r >> 16) as f32 / 65536.0 - 0.5 }).collect();
        let late = [vec![0.0; 6400], x.clone()].concat();   // 얼굴이 0.4초 늦게 시작한 것처럼
        let (o, c) = sync_offset(&late, &x).unwrap();
        assert!((o - 0.4).abs() < 0.001 && c > 0.95, "{o} {c}");
        assert!(sync_offset(&late, &vec![0.0; x.len()]).is_none());
        assert!(sync_offset(&vec![f32::NAN; late.len()], &x).is_none());
    }
    #[test]
    fn 깨진_소리는_무음으로_본다() {
        let n = (RATE * WINDOW) as usize;
        let db = envelope_db(&[vec![0.5; n], vec![f32::NAN; n], vec![f32::INFINITY; n], vec![0.0; n]].concat());
        assert!(db.len() == 4 && db.iter().zip([-6.0206, -140.0, -140.0, -140.0]).all(|(a, b)| (a - b).abs() < 0.001), "{db:?}");
    }
    /// 말소리가 2번 트랙인 녹화. 트랙이 하나뿐인 영상은 그대로 말소리다.
    #[test]
    fn 말소리_트랙을_바꿔_읽는다() {
        let mut p = Project::new("둘", None, 0.0, 0.0);
        let clip = |path: &str| Clip { id: path.into(), path: path.into(), face: None, start: 0.0, end: 0.3, offset: None, volume: None, voice: None, cams: vec![] };
        p.clips = Some(vec![clip("둘"), clip("하나"), clip("없음")]);
        p.duration = 0.9;
        let files = Files { db: [("둘".to_string(), vec![vec![-1.0; 20], vec![-2.0; 20]]), ("하나".into(), vec![vec![-3.0; 20]]), ("없음".into(), vec![])].into(), ..Default::default() };
        let at = |p: &Project, n| { let v = files.timeline_db(p, n); (v[4], v[14], v[24]) };
        assert_eq!((at(&p, 0), at(&p, 1)), ((-1.0, -3.0, -120.0), (-2.0, -120.0, -120.0)));
        p.settings.swap_audio = true;
        assert_eq!((at(&p, 0), at(&p, 1)), ((-2.0, -3.0, -120.0), (-1.0, -120.0, -120.0)));
        assert_eq!([0, 1, 2, 5].map(|n| p.settings.voice_track(n)), [0, 0, 1, 1]);
    }
    /// 말 사이에 이만큼씩 쉰 녹화. '화면이 움직이면 남기기'는 화면이 멈춰 있는 쉼에는 아무 영향이 없어야 한다.
    #[test]
    fn 최소_길이는_켜고_끔에_상관없이_같다() {
        let (mut p, mut db) = (Project::new("쉼", None, 0.0, 0.0), vec![]);
        for rest in [1.2, 1.35, 1.5, 2.0, 6.0] { db.extend(vec![-20.0f32; (3.0 / WINDOW) as usize]); db.extend(vec![-70.0f32; (rest / WINDOW) as usize]); }
        db.extend(vec![-20.0f32; (3.0 / WINDOW) as usize]);
        p.duration = db.len() as f64 * WINDOW;
        let cuts = |p: &mut Project, moving: &dyn Fn(f64) -> f32| {
            let act = Activity { step: 0.5, values: (0..(p.duration / 0.5) as usize).map(|i| moving(i as f64 * 0.5) as _).collect() };
            let said = put_silence(p, &db, &act);
            (p.proposals.iter().filter(|q| q.kind == Kind::Cut).map(|q| ((q.start * 10.0).round() / 10.0, (q.end * 10.0).round() / 10.0)).collect::<Vec<_>>(), said)
        };
        let still = cuts(&mut p, &|_| 0.0).0;
        assert_eq!(still.len(), 5, "{still:?}");
        p.settings.keep_active_silence = false;
        assert_eq!(cuts(&mut p, &|_| 0.0).0, still);
        // 6초 쉼의 한가운데에서 화면이 움직이면 그곳은 남기고, 양옆의 짧은 조각도 자르지 않는다
        p.settings.keep_active_silence = true;
        let last = still[4];
        let (some, said) = cuts(&mut p, &|t| if t >= last.0 + 0.6 && t < last.1 - 0.6 { 1.0 } else { 0.0 });
        assert!(some.len() == 4 && said.contains("남김"), "{some:?} {said}");
    }
}
