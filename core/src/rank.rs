//! 순위 쇼츠(TOP 5 같은 영상). 영상 여러 개와 순위를 받아, 이어 붙인 영상과 순위표·제목·효과음 레이어를 한꺼번에 놓는다.
//! 놓은 것은 모두 보통 레이어라서 하나씩 고칠 수 있다.
use crate::model::*;
use serde::{Deserialize, Serialize};

/// 순위표에 이름을 다 적을 수 있는 가장 많은 개수. 더 많으면 순위표 없이 지금 순위만 크게 보여 준다.
pub const ROWS: usize = 10;
/// 한 번에 넣을 수 있는 개수
pub const MOST: usize = 50;
/// 이 기능이 놓은 레이어의 표시. 다시 만들 때 이것만 갈아 끼운다.
pub const NOTE: &str = "순위 쇼츠";
/// 세로 1920에서 글자 크기 1의 높이(두 엔진이 같은 값을 쓴다)
const EM: f64 = 0.075;
/// 글꼴마다 줄 높이가 조금 다르다(맥 1.2, 윈도우 1.33). 그 사이로 셈한다.
const LINE: f64 = 1.27;

/// 순위에 든 영상 하나. start가 없으면 앱이 고른 자리에서, seconds가 없으면 모두에게 정한 길이만큼 쓴다.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Ranked { pub path: String, pub name: String, #[serde(skip_serializing_if = "Option::is_none")] pub start: Option<f64>, #[serde(skip_serializing_if = "Option::is_none")] pub seconds: Option<f64>, pub mute: bool }

/// items는 1위부터다.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Rank {
    pub title: String, pub items: Vec<Ranked>,
    /// 마지막 순위부터 보여 주고 1위를 끝에 보여 준다.
    pub countdown: bool,
    /// 영상 하나를 보여 주는 초
    pub seconds: f64,
    /// 순위표를 내내 띄워 두고, 나온 것부터 이름을 채운다.
    pub list: bool,
    /// 넘어갈 때마다 내는 무료 효과음의 이름. 빈 글자면 없다.
    pub sound: String,
    /// 깔아 둘 무료 배경음의 이름이나 파일 경로. 빈 글자면 없다.
    pub music: String,
    /// 영상마다 다른 소리 크기를 비슷하게 맞춘다.
    pub even: bool,
    pub fill: f64, pub accent: String,
    /// 큰 순위 글자를 "1위" 대신 "#1"로 적는다.
    pub english: bool,
}
impl Default for Rank {
    fn default() -> Self { Rank { title: String::new(), items: vec![], countdown: true, seconds: 8.0, list: true, sound: "whoosh".into(), music: String::new(), even: true, fill: 0.0, accent: "yellow".into(), english: false } }
}

/// 실제로 쓸 구간과 소리 크기. 1위부터.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part { pub start: f64, pub end: f64, pub volume: f64 }
/// 효과음 파일과 그 길이
#[derive(Clone, Debug, PartialEq)]
pub struct Tone { pub path: String, pub length: f64 }

/// 글자가 차지하는 너비(글자 크기의 몇 배인지). 한글은 거의 정사각형이고 영문은 그 반쯤이다.
fn width(s: &str) -> f64 { s.chars().map(|c| if c.is_ascii() { if c == ' ' { 0.3 } else { 0.62 } } else { 0.95 }).sum() }
/// 강조 표시(*)와 줄바꿈을 빼고, room보다 길면 줄인다.
fn clean(s: &str, room: f64) -> String {
    let s = s.replace('*', "").split_whitespace().collect::<Vec<_>>().join(" ");
    if width(&s) <= room { return s; }
    let (mut out, mut w) = (String::new(), 0.95);
    for c in s.chars() { w += width(&c.to_string()); if w > room { break; } out.push(c); }
    out.trim_end().to_string() + "…"
}
/// 글자 상자의 높이(화면에 대한 비율). 위아래 여백을 합쳐 글자 크기의 0.9배가 붙는다.
fn height(lines: f64, scale: f64) -> f64 { EM * scale * (lines * LINE + 0.9) }

/// 소리 크기 목록(dB, step초 간격)에서 seconds초짜리 가장 떠들썩한 자리의 시작. 소리가 없으면 가운데를 준다.
/// 웃음이나 환호, 부딪히는 소리가 나는 곳이 대개 볼만한 곳이다.
pub fn loudest(db: &[f32], step: f64, length: f64, seconds: f64) -> f64 {
    let last = (length - seconds).max(0.0);
    let n = ((seconds / step) as usize).max(1);
    let v: Vec<f64> = db.iter().map(|&x| (x as f64).clamp(-60.0, 0.0) + 60.0).collect();
    if last <= 0.0 { return 0.0; }
    if v.len() <= n || v.iter().all(|&x| x < 5.0) { return last / 2.0; }
    let mut sum: f64 = v[..n].iter().sum();
    let mut best = (sum, 0);
    for i in n..v.len() { sum += v[i] - v[i - n]; if sum > best.0 + 1e-6 { best = (sum, i + 1 - n); } }
    (best.1 as f64 * step).min(last)
}
/// 그 구간의 소리를 보통 크기로 맞추는 배율. 조용한 데는 셈에서 뺀다.
pub fn even(db: &[f32], step: f64, start: f64, end: f64) -> f64 {
    let (a, b) = (((start / step) as usize).min(db.len()), ((end / step) as usize).min(db.len()));
    let loud: Vec<f64> = db[a..b.max(a)].iter().filter(|&&x| x > -50.0).map(|&x| 10f64.powf(x as f64 / 10.0)).collect();
    if loud.is_empty() { return 1.0; }
    let level = 10.0 * (loud.iter().sum::<f64>() / loud.len() as f64).log10();
    10f64.powf((-20.0 - level) / 20.0).clamp(0.25, 2.0)
}

impl Project {
    /// 순위 쇼츠로 채운다. 이 기능이 놓지 않은 레이어(직접 넣은 글자나 나레이션)는 그 시간에 그대로 둔다.
    /// tones는 (넘어갈 때마다 낼 소리, 1위에서 낼 소리).
    pub fn put_rank(&mut self, r: &Rank, parts: &[Part], tones: Option<(Tone, Tone)>, music: Option<String>) {
        let n = r.items.len().min(parts.len());
        let order: Vec<usize> = if r.countdown { (0..n).rev().collect() } else { (0..n).collect() };
        self.clips = Some(order.iter().map(|&i| Clip { id: new_id(), path: r.items[i].path.clone(), face: None, start: parts[i].start, end: parts[i].end, offset: None, volume: Some(if r.items[i].mute { 0.0 } else { parts[i].volume }), voice: None, cams: vec![] }).collect());
        self.duration = self.track().iter().map(Clip::length).sum();
        let all = self.duration;
        self.proposals.retain_mut(|q| { q.end = q.end.min(all); q.note != NOTE && !matches!(q.kind, Kind::Cut | Kind::Layout | Kind::Speed) && q.start < q.end - 0.05 });
        let starts = self.clip_starts();
        let mut text = |a: f64, b: f64, t: String, scale: f64, y: f64, place: Place, fade: f64| {
            let mut q = Proposal::manual(Kind::Text, a, b).note(NOTE);
            (q.text, q.scale, q.y, q.place, q.style, q.fade) = (Some(t), Some(scale), Some(y), Some(place), Some("outline".into()), Some(fade));
            self.proposals.push(q);
        };
        // 위에서부터 제목, 순위표, 영상, 지금 순위. 아래쪽 5분의 1은 쇼츠와 릴스의 글과 단추가 덮으므로 비워 둔다.
        let (title, mut top) = (clean(&r.title, 24.0), 0.045);
        // 줄이지 않아도 되면 *강조*를 살린다.
        let shown = if title.ends_with('…') { title.clone() } else { r.title.split_whitespace().collect::<Vec<_>>().join(" ") };
        if !title.is_empty() {
            let h = height((width(&title) / 11.5).ceil(), 0.5);
            text(0.0, all, shown, 0.5, top + h / 2.0, Place::Top, 0.0);
            top += h - EM * 0.5 * 0.5;
        }
        let (list, size) = (r.list && n <= ROWS, match n { 0..=5 => 0.38, 6 | 7 => 0.33, _ => 0.28 });
        let room = 907.0 / (1920.0 * EM * size) - 2.0;
        for (k, &i) in order.iter().enumerate() {
            let (a, b) = (starts[k], starts.get(k + 1).copied().unwrap_or(all));
            if list {
                let out = |x: usize| order[..=k].contains(&x);
                let rows: Vec<String> = (0..n).map(|x| { let t = if out(x) { format!("{}. {}", x + 1, clean(&r.items[x].name, room)) } else { format!("{}.", x + 1) }; if x == i { format!("*{}*", t.trim()) } else { t.trim().into() } }).collect();
                text(a, b, rows.join("\n"), size, top + height(n as f64, size) / 2.0, Place::TopLeft, 0.0);
            }
            let name = clean(&r.items[i].name, 17.0);
            text(a, if list { b.min(a + 2.5) } else { b }, format!("*{}*{}{name}", if r.english { format!("#{}", i + 1) } else { format!("{}위", i + 1) }, if name.is_empty() { "" } else { "\n" }), 0.65, 0.73, Place::Bottom, 0.15);
        }
        if let Some((each, first)) = tones {
            for (k, &i) in order.iter().enumerate() {
                let t = if i == 0 { &first } else { &each };
                let mut q = Proposal::manual(Kind::Sound, starts[k], (starts[k] + t.length).min(all)).note(NOTE);
                (q.path, q.volume) = (Some(t.path.clone()), Some(0.7));
                self.proposals.push(q);
            }
        }
        self.settings.fill = r.fill.clamp(0.0, 1.0);
        self.settings.caption_accent = r.accent.clone();
        self.settings.music_path = music;
        self.rank = Some(r.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn five() -> (Rank, Vec<Part>) {
        let items = (1..=5).map(|i| Ranked { path: format!("/a/{i}.mp4"), name: format!("이름{i}"), mute: i == 2, ..Default::default() }).collect();
        (Rank { title: "가장 *빠른* 동물 TOP 5".into(), items, ..Default::default() }, (0..5).map(|i| Part { start: i as f64, end: i as f64 + 4.0, volume: 1.5 }).collect())
    }
    fn at(p: &Project, t: f64, place: Place) -> Vec<String> { p.proposals.iter().filter(|q| q.kind == Kind::Text && q.place == Some(place) && q.start <= t && t < q.end).map(|q| q.text.clone().unwrap()).collect() }

    #[test]
    fn 꼴찌부터_보여_주며_순위표를_채운다() {
        let (r, parts) = five();
        let mut p = Project::new("project-a", None, 0.0, 0.0);
        let t = |n: &str| Tone { path: n.into(), length: 0.8 };
        p.put_rank(&r, &parts, Some((t("휙"), t("성공"))), Some("/a/m.wav".into()));
        assert_eq!(p.duration, 20.0);
        assert_eq!(p.track().iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["/a/5.mp4", "/a/4.mp4", "/a/3.mp4", "/a/2.mp4", "/a/1.mp4"]);
        assert_eq!(p.track().iter().map(|c| c.volume.unwrap()).collect::<Vec<_>>(), [1.5, 1.5, 1.5, 0.0, 1.5]);
        assert_eq!(at(&p, 1.0, Place::TopLeft), ["1.\n2.\n3.\n4.\n*5. 이름5*"]);
        assert_eq!(at(&p, 9.0, Place::TopLeft), ["1.\n2.\n*3. 이름3*\n4. 이름4\n5. 이름5"]);
        assert_eq!(at(&p, 17.0, Place::Bottom), ["*1위*\n이름1"]);
        assert!(at(&p, 19.0, Place::Bottom).is_empty(), "순위표가 있으면 큰 글자는 잠깐만 보인다");
        assert_eq!(at(&p, 19.9, Place::Top), ["가장 *빠른* 동물 TOP 5"]);
        let s: Vec<_> = p.proposals.iter().filter(|q| q.kind == Kind::Sound).map(|q| (q.start, q.path.clone().unwrap())).collect();
        assert_eq!((s.len(), s[4].clone(), s[0].1.as_str()), (5, (16.0, "성공".into()), "휙"));
        // 제목, 순위표, 영상(가로 영상은 가운데 34~66%), 큰 글자가 서로 겹치지 않는다.
        let y = |place| { let q = p.proposals.iter().find(|q| q.place == Some(place)).unwrap(); let n = q.text.as_ref().unwrap().lines().count() as f64; let h = height(n, q.scale.unwrap()); (q.y.unwrap() - h / 2.0, q.y.unwrap() + h / 2.0) };
        assert!(y(Place::Top).1 < y(Place::TopLeft).0 + 0.03 && y(Place::TopLeft).1 < 0.37 && y(Place::Bottom).0 > 0.63 && y(Place::Bottom).1 < 0.83, "{:?} {:?} {:?}", y(Place::Top), y(Place::TopLeft), y(Place::Bottom));
        assert_eq!(Project::load(&serde_json::to_vec(&p).unwrap()), Some(p));
    }
    #[test]
    fn 다시_만들면_직접_넣은_것은_남는다() {
        let (mut r, parts) = five();
        let mut p = Project::new("project-a", None, 0.0, 0.0);
        p.put_rank(&r, &parts, None, None);
        let (own, n) = (Proposal::manual(Kind::Text, 1.0, 3.0), p.proposals.len());
        p.proposals.push(own.clone());
        p.proposals.push(Proposal::manual(Kind::Text, 15.0, 18.0));
        r.items.pop(); (r.countdown, r.list) = (false, false);
        p.put_rank(&r, &parts, None, None);
        assert_eq!((p.duration, p.track()[0].path.as_str()), (16.0, "/a/1.mp4"));
        assert_eq!(p.proposals.iter().filter(|q| q.note != NOTE).map(|q| (q.start, q.end)).collect::<Vec<_>>(), [(1.0, 3.0), (15.0, 16.0)]);
        assert!(p.proposals.iter().any(|q| q.id == own.id) && p.proposals.len() < n);
        assert_eq!(at(&p, 3.9, Place::Bottom), ["*1위*\n이름1"], "순위표가 없으면 내내 보인다");
    }
    #[test]
    fn 떠들썩한_곳과_소리_크기() {
        let mut db = vec![-45f32; 1000];
        db[600..700].fill(-10.0);
        let t = loudest(&db, 0.03, 30.0, 3.0);
        assert!((t - 18.0).abs() < 0.1, "{t}");
        assert_eq!((loudest(&[], 0.03, 30.0, 10.0), loudest(&db, 0.03, 2.0, 3.0), loudest(&vec![-90.0; 1000], 0.03, 30.0, 10.0)), (10.0, 0.0, 10.0));
        assert!(loudest(&db, 0.03, 19.0, 3.0) <= 16.0, "끝을 넘기지 않는다");
        assert!((even(&db, 0.03, 18.0, 21.0) - 10f64.powf(-0.5)).abs() < 0.01 && even(&db, 0.03, 0.0, 3.0) == 2.0 && even(&[], 0.03, 0.0, 3.0) == 1.0 && even(&db, 0.03, 90.0, 99.0) == 1.0);
    }
    #[test]
    fn 긴_이름은_줄인다() {
        assert_eq!(clean(" 가*나*\n다 ", 20.0), "가나 다");
        let s = clean(&"가".repeat(40), 10.0);
        assert!(s.ends_with('…') && width(&s) <= 10.0 && s.chars().count() >= 9, "{s}");
    }
}
