//! 편집 내용을 "결과 영상의 몇 초에 어떤 파일의 어디를 보여 주고 들려줄지"로 푼다.
//! 맥 엔진의 Builder.build와 같은 규칙이다.
use super::media::{blank_hex, is_video, name, Media};
use crate::{Probe, Res};
use duocut_core::{Inset, Kind, Layout, Project, Proposal, Segment, Settings, BLANK_LENGTH};
use std::{collections::HashMap, path::Path};

/// 결과 영상의 한 조각(그림).
#[derive(Clone, Debug)]
pub struct Shot {
    pub out: f64,
    /// 결과에서의 길이. 파일에서는 seg.speed를 곱한 만큼 지나간다
    pub len: f64,
    /// 화면 파일과, 조각이 시작할 때 그 파일 안의 시간
    pub path: String,
    pub at: f64,
    /// 구성은 얼굴을 쓸 수 없으면 "화면만"으로 바뀐 값이다
    pub seg: Segment,
    /// 바로 앞 조각(이어져 있고, 보여 주는 소스는 같은데 구성이나 작은 화면들의 자리가 다를 때만). 작은 화면을 움직여 부드럽게 바꿀 때 쓴다
    pub previous: Option<Segment>,
    /// 앞 조각의 그림에서 이 조각의 그림으로 넘어가는 전환(소스가 바뀌거나 바뀌는 모습을 골랐을 때). 그동안 앞 조각의 그림도 계속 흐른다
    pub from: Option<Box<Leaving>>,
    pub face: Option<Face>,
    /// 화면을 꽉 채울 소스. 그림이 없는 동안(lo~hi 밖)에는 화면 파일을 그린다
    pub main: Option<Face>,
    /// 얼굴 자리 말고 더 띄울 작은 화면들. 뒤의 것이 위에 놓인다
    pub panes: Vec<Pane>,
    pub blank: Option<String>,
    /// 인트로·아웃트로: 자막·효과·얼굴을 얹지 않는다
    pub plain: bool,
}
/// 더 띄우는 작은 화면 하나. face가 없으면 그 영상 자신이고, from은 앞 조각에서의 자리와 크기다(있으면 거기서부터 움직인다).
#[derive(Clone, Debug)]
pub struct Pane { pub src: Option<usize>, pub face: Option<Face>, pub inset: Inset, pub from: Option<Inset> }
/// 얼굴 자리의 것을 뺀 나머지 작은 화면들. 없는 값은 채워져 있다(Segment::windows_at).
fn others(s: &Segment, st: &Settings) -> Vec<duocut_core::Window> { let mut l = s.windows_at(st); if s.layout == Layout::Pip { l.remove(0); } l }
/// 넘어가는 동안 함께 그리는 앞 조각. shot은 앞 조각을 그 끝에서부터 len초 더 이어 간 것이고(시간은 이 조각과 같이 흐른다), effect는 넘어가는 모습(cross, dip, slide), last는 화면 파일에서 장면이 있는 마지막 시간이다.
#[derive(Clone, Debug)]
pub struct Leaving { pub shot: Shot, pub len: f64, pub effect: String, pub last: f64 }
/// 앞 조각(before)에서 seg로 넘어가는 모습과 걸리는 초. 없으면 바로 바뀌거나, 작은 화면만 움직인다(previous). 맥 엔진(Builder.turn)과 같은 규칙이다.
/// 같은 영상 안에서 이어진 조각 사이에만 있고, 시간은 두 조각 중 짧은 것의 절반까지다. 모습을 고르지 않았으면 보여 주는 소스가 바뀔 때만 겹치며 넘어간다.
pub fn turn(before: &Segment, seg: &Segment, st: &Settings) -> Option<(String, f64)> {
    if seg.after_cut || before.clip != seg.clip { return None; }
    let d = seg.fade.unwrap_or(st.layout_transition).min(before.out_len() / 2.0).min(seg.out_len() / 2.0);
    let effect = match seg.transition.as_deref() { Some("cut") => return None, Some(e) => e, None if !before.same_sources(seg) => "cross", None => return None };
    (d > 0.01).then(|| (effect.to_string(), d))
}
/// 얼굴 파일(이나 화면을 채울 소스). at은 조각이 시작할 때의 파일 시간이고, lo~hi 안에서만 그림이 있다. plain: 화면을 찍은 영상이라 배경을 지우거나 뒤집지 않는다.
#[derive(Clone, Debug)]
pub struct Face { pub path: String, pub at: f64, pub lo: f64, pub hi: f64, pub plain: bool }

/// 결과 영상에 섞이는 소리 한 줄기.
#[derive(Clone, Debug, PartialEq)]
pub struct Tone {
    pub path: String,
    pub track: usize,
    pub out: f64,
    pub len: f64,
    /// 시작할 때 파일 안의 시간
    pub at: f64,
    /// 빠르기. 1이 아니면 높낮이는 두고 빠르기만 바꾼다
    pub speed: f64,
    pub volume: f64,
    /// 파일이 끝나면 처음부터 되풀이한다(배경 음악). 값은 파일 길이
    pub repeat: Option<f64>,
    /// 끝에서 이만큼(초) 동안 줄어든다
    pub fade: f64,
    /// 음악을 줄이는 곡선: (결과 시간, 배율)의 꺾이는 점들. 비어 있으면 그대로
    pub duck: Vec<(f64, f64)>,
}

/// 영상으로 된 레이어: (레이어, 파일 길이)
#[derive(Clone, Debug)]
pub struct Moving { pub layer: Proposal, pub length: f64 }

#[derive(Clone, Debug)]
pub struct Plan {
    pub shots: Vec<Shot>,
    pub tones: Vec<Tone>,
    pub size: (usize, usize),
    pub length: f64,
    pub settings: Settings,
    /// 자막·제목·효과·이미지·소리 레이어
    pub layers: Vec<Proposal>,
    pub moving: Vec<Moving>,
    /// 결과 시간(out_start)이 인트로만큼 밀린 조각들
    pub segments: Vec<Segment>,
    /// 같은 파일을 같은 자리에 놓았는지 견줄 때 쓴다
    pub key: String,
}

fn exists(path: &str) -> bool { Path::new(path).is_file() }
/// 고른 해상도(짧은 쪽의 길이)로 바꾼 크기. 비율은 그대로고, 작은 것은 키운다. 맥 엔진(Compositor.swift)과 같은 식이다.
pub fn sharp((w, h): (f64, f64), quality: Option<i64>) -> (f64, f64) { let k = quality.map_or(1.0, |q| q as f64 / w.min(h).max(1.0)); (w * k, h * k) }
/// 결과 영상의 크기. natural은 정해 둔 모양이나 따르는 영상의 크기고, max_height는 미리보기에서 정하는 짧은 쪽의 한도다.
/// 한도가 없으면(내보내기) 4K까지만 낸다. 더 크면 맥의 압축기는 말없이 줄이거나 초당 장수를 반으로 낮추고, 윈도우의 압축기는 대개 받지 않는다.
pub fn frame_size((w, h): (f64, f64), max_height: Option<f64>) -> (usize, usize) {
    let k = match max_height {
        Some(mh) => mh / w.min(h),   // 짧은 쪽을 기준으로 줄인다
        None => (3840.0 / w.max(h)).min((8_294_400.0 / (w * h)).sqrt()),
    }.min(1.0);
    // 영상 압축은 짝수 크기만 받는다.
    let even = |v: f64| ((v * k / 2.0).round() as usize * 2).max(2);
    (even(w), even(h))
}

impl Plan {
    pub fn new(p: &Project, media: &dyn Media, max_height: Option<f64>) -> Res<Plan> {
        let (track, starts) = (p.track(), p.clip_starts());
        if track.is_empty() { return Err("아직 넣은 것이 없습니다".into()); }
        let mut seen: HashMap<String, Probe> = HashMap::new();
        let mut info = |path: &str| -> Res<Probe> {
            if let Some(i) = seen.get(path) { return Ok(i.clone()); }
            // 빈 화면은 색만 칠하므로 파일을 열지 않는다.
            let i = if blank_hex(path).is_some() { Probe { duration: BLANK_LENGTH, width: 64.0, height: 64.0, audio: 0 } } else {
                if !exists(path) { return Err(format!("파일을 찾을 수 없습니다: {}", name(path))); }
                media.probe(path).map(Probe::sane)?
            };
            seen.insert(path.into(), i.clone());
            Ok(i)
        };
        for c in &track {
            if info(&c.path)?.width < 1.0 { return Err(format!("영상이 아닌 파일입니다: {}", name(&c.path))); }
            for f in c.face.iter().chain(c.cams.iter().map(|k| &k.path)) { info(f)?; }
        }
        // 모양을 정하지 않았으면 처음 연 녹화의 크기를 따른다.
        let natural = match &p.canvas {
            Some(c) if c.len() == 2 => (c[0] as f64, c[1] as f64),
            _ => match crate::leading(p) { Some(f) => { let i = info(&f)?; (i.width, i.height) } None => (1920.0, 1080.0) },
        };
        let segs = p.segments();
        if segs.is_empty() { return Err("남는 구간이 없습니다. 자르기 제안을 줄여 주세요.".into()); }
        let layers = p.spoken_layers();
        // 영상으로 된 레이어는 몇 개든 쓰되 같은 때에는 여덟 개까지 나온다(맥과 같다). rows는 줄마다 마지막 레이어가 끝나는 때다.
        let (mut moving, mut rows): (Vec<Moving>, Vec<f64>) = (vec![], vec![]);
        let mut images: Vec<&Proposal> = layers.iter().filter(|l| l.kind == Kind::Image).collect();
        images.sort_by(|a, b| a.start.total_cmp(&b.start));
        for l in images {
            let Some(path) = &l.path else { continue };
            if !is_video(path) || !exists(path) { continue; }
            let Ok(i) = info(path) else { continue };
            if i.width < 1.0 || i.duration <= 0.1 { continue; }
            match rows.iter().position(|&end| end <= l.start + 0.001) {
                Some(r) => rows[r] = l.end,
                None if rows.len() < 8 => rows.push(l.end),
                None => continue,
            }
            moving.push(Moving { layer: l.clone(), length: i.duration });
        }
        let (mut shots, mut tones, mut placed): (Vec<Shot>, Vec<Tone>, Vec<Segment>) = (vec![], vec![], vec![]);
        let mut cursor = 0.0f64;
        let mut key = String::new();
        // 인트로·아웃트로: 편집한 영상의 앞뒤에 그대로 붙인다.
        let attach = |path: &Option<String>, cursor: &mut f64, shots: &mut Vec<Shot>, tones: &mut Vec<Tone>, key: &mut String, info: &mut dyn FnMut(&str) -> Res<Probe>| {
            let Some(path) = path else { return };
            if !is_video(path) || !exists(path) { return; }
            let Ok(i) = info(path) else { return };
            if i.width < 1.0 || i.duration <= 0.1 { return; }
            let seg = Segment { start: -100_000.0, end: -100_000.0 + i.duration, layout: Layout::ScreenOnly, out_start: *cursor, after_cut: false, before_cut: false, clip: 0, run: 0, speed: 1.0, mute: false, cam: 0, main: None, inset: Default::default(), fade: None, transition: None, windows: vec![] };
            shots.push(Shot { out: *cursor, len: i.duration, path: path.clone(), at: 0.0, seg, previous: None, from: None, face: None, main: None, panes: vec![], blank: None, plain: true });
            if i.audio > 0 { tones.push(Tone { path: path.clone(), track: 0, out: *cursor, len: i.duration, at: 0.0, speed: 1.0, volume: 1.0, repeat: None, fade: 0.0, duck: vec![] }); }
            *key += &format!("{path}|{cursor}\n");
            *cursor += i.duration;
        };
        attach(&p.settings.intro_path, &mut cursor, &mut shots, &mut tones, &mut key, &mut info);
        for (i, s) in segs.iter().enumerate() {
            // 타임라인 시간을 그 영상 파일 안의 시간으로 바꾼다.
            let c = &track[s.clip];
            // 얼굴 자리에는 이 조각이 고른 카메라를 놓는다.
            let shown = p.cam(c, s.cam);
            let (m, shift, off, len) = (info(&c.path)?, c.start - starts[s.clip], shown.map_or(0.0, |x| x.1), s.out_len());
            let (s0, s1) = (s.start + shift, s.end + shift);
            key += &format!("{}|{s0}|{len}|{cursor}|{}|{off}|{}|{}\n", c.path, shown.map_or("", |x| x.0), s.speed, s.mute);
            if let Some((f, o)) = s.main.and_then(|n| p.cam(c, n)) { key += &format!("main {f}|{o}\n"); }
            let wins = others(s, &p.settings);
            for (f, o) in wins.iter().filter_map(|w| p.cam(c, w.src?)) { key += &format!("window {f}|{o}\n"); }
            // 다듬은 목소리가 있으면 말소리 트랙 대신 그것을 낸다. 읽지 못하면 원래 소리를 낸다.
            let spoken = c.voice.as_ref().filter(|v| v.track == p.settings.voice_track(m.audio) && exists(&v.path)).filter(|v| info(&v.path).is_ok_and(|i| i.audio > 0));
            if let Some(v) = spoken { key += &format!("voice {}\n", v.path); }
            for t in 0..if s.mute { 0 } else { m.audio } {
                // 말소리 트랙과 나머지(컴퓨터 소리)는 크기를 따로 정한다.
                let base = if t == p.settings.voice_track(m.audio) { p.settings.mic_volume } else { p.settings.system_volume };
                let (path, track) = match spoken { Some(v) if v.track == t => (v.path.clone(), 0), _ => (c.path.clone(), t) };
                tones.push(Tone { path, track, out: cursor, len, at: s0, speed: s.speed, volume: base * c.volume.unwrap_or(1.0), repeat: None, fade: 0.0, duck: vec![] });
            }
            let mut seg = s.clone();
            seg.out_start = cursor;
            // 얼굴 영상이 조금 짧거나 늦게 시작해도, 겹치는 부분만큼은 쓴다. 얼굴 녹화가 조금(0.5초까지) 먼저 끝났으면 조각 끝까지 마지막 장면을 둔다. 그러지 않으면 마지막 몇 장에서 얼굴이 깜빡 사라진다.
            // 화면을 채울 소스도 같은 규칙으로 놓는다.
            let mut lay = |n: usize, s0: f64, s1: f64| -> Option<Face> {
                let (f, off) = p.cam(c, n)?;
                let fi = info(f).ok()?;
                let (fa, fb) = ((s0 + off).max(0.0), fi.duration.min(s1 + off));
                (fi.width >= 1.0 && fb - fa > 0.05).then(|| Face { path: f.into(), at: s0 + off, lo: fa, hi: if s1 + off <= fi.duration + 0.5 { s1 + off } else { fb }, plain: c.screen_like(n) })
            };
            let (face, main) = (shown.and_then(|_| lay(s.cam, s0, s1)), s.main.and_then(|n| lay(n, s0, s1)));
            if face.is_none() { seg.layout = Layout::ScreenOnly; }
            if main.is_none() { seg.main = None; }
            // 더 띄우는 작은 화면들. 그림이 없는 것은 빼고, 채울 소스에 그림이 없어 영상 자신이 대신 채우면 영상 자신을 작게 또 얹지 않는다.
            let mut panes: Vec<Pane> = wins.iter().filter_map(|w| Some(Pane { src: w.src, face: match w.src { Some(n) => Some(lay(n, s0, s1)?), None if seg.main.is_none() && seg.layout != Layout::FaceFull => return None, None => None }, inset: w.inset(), from: None })).collect();
            let before = if i > 0 && !s.after_cut { placed.last() } else { None };
            let previous = before.filter(|x| seg.transition.is_none() && x.same_sources(&seg) && (x.layout != seg.layout || x.inset != seg.inset || x.windows != seg.windows)).cloned();
            if previous.is_some() { let was = others(&segs[i - 1], &p.settings); for q in &mut panes { q.from = was.iter().find(|w| w.src == q.src).map(|w| w.inset()); } }
            // 그림째로 넘어가는 곳: 앞 조각을 그 끝(이 조각이 시작하는 자리)에서부터 제 빠르기로 더 이어 간다. 얼굴과 채운 소스도 같은 규칙으로 놓는다.
            // 빠르기 때문에 나뉜 한 구간 안에서는 넘어가지 않는다. 앞 조각과 빠르기와 소스가 같으면 이 조각이 놓은 것을 그대로 쓴다(맥 엔진은 같은 트랙을 함께 쓴다).
            let from = before.filter(|_| !segs[i - 1].same_look(s)).and_then(|x| Some((x, turn(x, &seg, &p.settings)?))).map(|(x, (effect, d))| {
                let s1 = s0 + d * x.speed;
                key += &format!("turn {effect}|{d}\n");
                let same = x.speed == s.speed;
                let of = if x.layout == Layout::ScreenOnly { None } else { face.clone().filter(|_| same && x.cam == s.cam).or_else(|| lay(x.cam, s0, s1)) };
                let om = x.main.and_then(|n| main.clone().filter(|_| same && s.main == Some(n)).or_else(|| lay(n, s0, s1)));
                let ow = others(&segs[i - 1], &p.settings).iter().filter_map(|w| Some(Pane { src: w.src, face: match w.src { Some(n) => Some(panes.iter().find(|q| same && q.src == w.src).and_then(|q| q.face.clone()).or_else(|| lay(n, s0, s1))?), None if x.main.is_none() && x.layout != Layout::FaceFull => return None, None => None }, inset: w.inset(), from: None })).collect();
                let shot = Shot { out: cursor, len: d, path: c.path.clone(), at: s0, seg: x.clone(), previous: None, from: None, face: of, main: om, panes: ow, blank: blank_hex(&c.path), plain: false };
                Box::new(Leaving { shot, len: d, effect, last: (m.duration - 0.001).max(0.0) })
            });
            shots.push(Shot { out: cursor, len, path: c.path.clone(), at: s0, seg: seg.clone(), previous, from, face, main, panes, blank: blank_hex(&c.path), plain: false });
            placed.push(seg);
            cursor += len;
        }
        attach(&p.settings.outro_path, &mut cursor, &mut shots, &mut tones, &mut key, &mut info);

        // 소리 레이어(음성·효과음): 시작한 자리에서 끊지 않고 끝까지 낸다.
        let mut sounds: Vec<&Proposal> = layers.iter().filter(|l| l.kind == Kind::Sound).collect();
        sounds.sort_by(|a, b| a.start.total_cmp(&b.start));
        for q in sounds {
            let (Some(path), Some(seg)) = (q.sound(), placed.iter().find(|s| s.end > q.start && s.start < q.end)) else { continue };
            let Ok(m) = info(path) else { continue };
            if m.audio == 0 { continue; }
            let at = seg.out_start + (q.start - seg.start).max(0.0) / seg.speed;
            let len = m.duration.min(q.end - q.start).min(cursor - at);
            if len <= 0.02 { continue; }
            tones.push(Tone { path: path.clone(), track: 0, out: at, len, at: 0.0, speed: 1.0, volume: q.volume.unwrap_or(1.0), repeat: None, fade: 0.0, duck: vec![] });
            key += &format!("{path}|{at}|{len}\n");
        }
        // 배경 음악: 작게 깔고, 영상보다 짧으면 되풀이하고, 끝 2초에서 줄인다.
        if let Some(mp) = p.settings.music_path.as_ref().filter(|m| exists(m)) {
            if let Ok(m) = info(mp) {
                if m.audio > 0 && m.duration > 0.5 {
                    let from = placed.first().map_or(0.0, |s| s.out_start);
                    let duck = p.duck_curve().into_iter().map(|(t, k)| (t + from, k)).collect();
                    tones.push(Tone { path: mp.clone(), track: 0, out: 0.0, len: cursor, at: 0.0, speed: 1.0, volume: p.settings.music_volume, repeat: Some(m.duration), fade: cursor.min(2.0), duck });
                    key += &format!("music {mp}\n");
                }
            }
        }
        Ok(Plan { shots, tones, size: frame_size(sharp(natural, p.quality), max_height), length: cursor, settings: p.settings.clone(), layers, moving, segments: placed, key })
    }

    /// 결과 시간에 보이는 조각과, 그 안에서 흐른 결과 시간.
    pub fn shot(&self, out: f64) -> Option<(&Shot, f64)> {
        let i = self.shots.iter().rposition(|s| s.out <= out + 1e-9).unwrap_or(0);
        let s = self.shots.get(i)?;
        Some((s, (out - s.out).clamp(0.0, (s.len - 1e-4).max(0.0))))
    }
    /// 타임라인 시간 → 결과 시간(인트로만큼 밀린 값).
    pub fn output(&self, t: f64) -> f64 {
        for s in &self.segments {
            if t < s.start { return s.out_start; }
            if t < s.end { return s.out_start + (t - s.start) / s.speed; }
        }
        self.segments.last().map_or(0.0, Segment::out_end)
    }
    /// 결과 시간 → 타임라인 시간.
    pub fn source(&self, out: f64) -> f64 {
        for s in &self.segments { if out < s.out_end() { return s.start + (out - s.out_start).max(0.0) * s.speed; } }
        self.segments.last().map_or(0.0, |s| s.end)
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::soft::fake::Fake;
    use duocut_core::{Clip, Effect, Status};

    fn cut(a: f64, b: f64) -> Proposal { Proposal::manual(Kind::Cut, a, b) }

    #[test]
    fn 자른_곳을_건너뛴다() {
        let fake = Fake::new().file("s.mp4", 20.0, (1920, 1080), 2).file("f.mp4", 20.0, (1280, 720), 0);
        let mut p = Project::new(&fake.path("s.mp4"), Some(&fake.path("f.mp4")), 20.0, 20.0);
        p.proposals = vec![cut(0.0, 3.0), cut(10.0, 12.0), Proposal { offset: Some(0.5), ..Proposal::manual(Kind::Sync, 0.0, 0.0) }];
        let plan = Plan::new(&p, &fake, None).unwrap();
        assert_eq!(plan.size, (1920, 1080));
        assert!((plan.length - 15.0).abs() < 1e-9);
        assert_eq!(plan.shots.len(), 2);
        let (a, b) = (&plan.shots[0], &plan.shots[1]);
        assert_eq!((a.out, a.len, a.at), (0.0, 7.0, 3.0));
        assert_eq!((b.out, b.len, b.at), (7.0, 8.0, 12.0));
        assert_eq!(a.seg.layout, Layout::Pip);
        let f = a.face.as_ref().unwrap();
        assert_eq!((f.at, f.lo, f.hi), (3.5, 3.5, 10.5));
        // 이 조각은 얼굴 파일(20초)을 20.5초까지 찾는다. 이만큼 모자란 것은 마지막 장면으로 채우고, 더 모자라면 있는 곳까지만 쓴다.
        let hi = |offset: f64| { let mut q = p.clone(); q.proposals[2].offset = Some(offset); Plan::new(&q, &fake, None).unwrap().shots[1].face.as_ref().unwrap().hi };
        assert_eq!((hi(0.0), hi(0.5), hi(0.6)), (20.0, 20.5, 20.0));
        assert!(b.previous.is_none() && b.seg.after_cut && a.seg.before_cut);
        // 소리: 조각마다 마이크와 컴퓨터 소리.
        assert_eq!(plan.tones.len(), 4);
        assert_eq!(plan.tones[1], Tone { path: fake.path("s.mp4"), track: 1, out: 0.0, len: 7.0, at: 3.0, speed: 1.0, volume: 1.0, repeat: None, fade: 0.0, duck: vec![] });
        // 시간 바꾸기.
        assert_eq!(plan.output(5.0), 2.0);
        assert_eq!(plan.output(11.0), 7.0);
        assert_eq!(plan.source(7.5), 12.5);
        assert_eq!(plan.shot(7.5).map(|(s, l)| (s.out, l)), Some((7.0, 0.5)));
        assert_eq!(plan.shot(99.0).map(|(s, l)| (s.out, (l * 1000.0).round())), Some((7.0, 8000.0)));
        assert_eq!(plan.shot(-1.0).map(|(s, l)| (s.out, l)), Some((0.0, 0.0)));
    }

    #[test]
    fn 영상_레이어는_몇_개든_나오고_같은_때에는_여덟_개까지_나온다() {
        let fake = Fake::new().file("s.mp4", 40.0, (1920, 1080), 1).file("m.mp4", 40.0, (1280, 720), 0);
        let mut p = Project::new(&fake.path("s.mp4"), None, 40.0, 0.0);
        let layer = |a: f64, b: f64| Proposal { path: Some(fake.path("m.mp4")), ..Proposal::manual(Kind::Image, a, b) };
        let count = |p: &Project| Plan::new(p, &fake, None).unwrap().moving.len();
        // 잇달아 놓은 스무 개. 넣은 차례는 시간과 상관없다.
        p.proposals = (0..20).rev().map(|i| layer(i as f64, i as f64 + 1.0)).collect();
        assert_eq!(count(&p), 20);
        p.proposals = (0..10).map(|i| layer(i as f64 * 0.1, 5.0)).collect();
        assert_eq!(count(&p), 8);
        p.proposals.push(layer(5.0, 6.0));   // 여덟 개가 끝난 자리에는 다시 놓인다
        assert_eq!(count(&p), 9);
    }

    #[test]
    fn 구성이_바뀌면_앞의_구성을_기억한다() {
        let fake = Fake::new().file("s.mp4", 10.0, (1920, 1080), 1).file("f.mp4", 3.0, (1280, 720), 0);
        let mut p = Project::new(&fake.path("s.mp4"), Some(&fake.path("f.mp4")), 10.0, 3.0);
        p.proposals = vec![Proposal { layout: Some(Layout::FaceFull), ..Proposal::manual(Kind::Layout, 1.0, 2.0) }];
        let plan = Plan::new(&p, &fake, Some(540.0)).unwrap();
        assert_eq!(plan.size, (960, 540));
        let l: Vec<(Layout, Option<Layout>)> = plan.shots.iter().map(|s| (s.seg.layout, s.previous.as_ref().map(|x| x.layout))).collect();
        assert_eq!(l, vec![(Layout::Pip, None), (Layout::FaceFull, Some(Layout::Pip)), (Layout::Pip, Some(Layout::FaceFull))]);
        // 얼굴 영상은 3초에서 끝난다: 마지막 조각(2~10초)은 3초까지만 얼굴이 있다.
        let f = plan.shots[2].face.as_ref().unwrap();
        assert_eq!((f.lo, f.hi), (2.0, 3.0));
        // 얼굴이 전혀 겹치지 않는 조각은 화면만 쓴다.
        p.proposals.push(cut(0.0, 3.0));
        let plan = Plan::new(&p, &fake, None).unwrap();
        assert_eq!(plan.shots.len(), 1);
        assert!(plan.shots[0].face.is_none());
        assert_eq!(plan.shots[0].seg.layout, Layout::ScreenOnly);
    }

    #[test]
    fn 고른_카메라를_얼굴_자리에_놓는다() {
        let fake = Fake::new().file("s.mp4", 10.0, (1920, 1080), 1).file("f.mp4", 10.0, (1280, 720), 0).file("c1.mp4", 10.0, (640, 360), 0).file("c2.mp4", 5.0, (640, 480), 0);
        let mut p = Project::new(&fake.path("s.mp4"), Some(&fake.path("f.mp4")), 10.0, 10.0);
        let cam = |f: &str, offset: f64| duocut_core::Cam::new(fake.path(f), offset, None);
        p.clips = Some(vec![Clip { cams: vec![cam("c1.mp4", 0.5), cam("c2.mp4", -1.0)], ..p.track().remove(0) }]);
        p.set_layout(2.0, 4.0, Layout::Pip, Some(1));
        p.set_layout(4.0, 9.0, Layout::FaceFull, Some(2));
        let plan = Plan::new(&p, &fake, None).unwrap();
        let shown: Vec<_> = plan.shots.iter().map(|s| (s.at, s.seg.layout, s.seg.cam, s.previous.as_ref().map(|x| x.layout), s.face.as_ref().map(|f| (f.path.clone(), f.at, f.lo, f.hi)))).collect();
        assert_eq!(shown, [
            (0.0, Layout::Pip, 0, None, Some((fake.path("f.mp4"), 0.0, 0.0, 2.0))),
            (2.0, Layout::Pip, 1, None, Some((fake.path("c1.mp4"), 2.5, 2.5, 4.5))),   // 카메라가 바뀌는 곳은 작은 화면이 움직이지 않고 그림째로 넘어간다(아래의 from)
            (4.0, Layout::FaceFull, 2, None, Some((fake.path("c2.mp4"), 3.0, 3.0, 5.0))),   // 5초짜리 카메라: 있는 데까지만 나온다
            (9.0, Layout::Pip, 0, None, Some((fake.path("f.mp4"), 9.0, 9.0, 10.0)))]);
        assert_eq!(plan.shots.iter().map(|s| s.from.as_ref().map(|f| (f.effect.as_str(), f.len, f.shot.seg.cam))).collect::<Vec<_>>(), [None, Some(("cross", 0.35, 0)), Some(("cross", 0.35, 1)), Some(("cross", 0.35, 2))]);
        // 같은 카메라로 구성만 바꾸면 부드럽게 바뀐다.
        let mut q = p.clone();
        q.set_layout(2.0, 4.0, Layout::FaceFull, Some(1));
        q.set_layout(4.0, 9.0, Layout::Pip, Some(1));
        assert_eq!(Plan::new(&q, &fake, None).unwrap().shots.iter().map(|s| s.previous.as_ref().map(|x| x.layout)).collect::<Vec<_>>(), [None, None, Some(Layout::FaceFull), None]);
        // 카메라 파일이 그 시간을 덮지 못하면 얼굴이 없을 때처럼 화면만 나온다.
        p.set_layout(7.0, 9.0, Layout::Pip, Some(2));
        let plan = Plan::new(&p, &fake, None).unwrap();
        assert_eq!(plan.shots.iter().map(|s| (s.at, s.seg.layout, s.face.is_some())).collect::<Vec<_>>(), [(0.0, Layout::Pip, true), (2.0, Layout::Pip, true), (4.0, Layout::FaceFull, true), (7.0, Layout::ScreenOnly, false), (9.0, Layout::Pip, true)]);
        assert_ne!(plan.key, { p.clips.as_mut().unwrap()[0].cams[0].offset = 0.0; Plan::new(&p, &fake, None).unwrap().key });
        // 없는 카메라 파일은 없는 얼굴 영상처럼 알린다.
        p.clips.as_mut().unwrap()[0].cams[1].path = "/없는/카메라.mp4".into();
        assert!(Plan::new(&p, &fake, None).unwrap_err().starts_with("파일을 찾을 수 없습니다"));
    }

    #[test]
    fn 이어_붙인_영상과_인트로와_소리() {
        let fake = Fake::new().file("a.mp4", 10.0, (1920, 1080), 1).file("b.mp4", 8.0, (1280, 720), 2).file("intro.mp4", 2.0, (640, 360), 1)
            .file("outro.mp4", 1.5, (640, 360), 0).file("bgm.wav", 4.0, (0, 0), 1).file("ding.wav", 0.5, (0, 0), 1).file("over.mp4", 3.0, (320, 180), 1).file("pic.png", 0.0, (100, 100), 0);
        let mut p = Project::new(&fake.path("a.mp4"), None, 9.0, 0.0);
        p.clips = Some(vec![
            Clip { id: "1".into(), path: fake.path("a.mp4"), face: None, start: 2.0, end: 6.0, offset: None, volume: Some(0.5), voice: None, cams: vec![] },
            Clip { id: "2".into(), path: fake.path("b.mp4"), face: None, start: 1.0, end: 6.0, offset: None, volume: None, voice: None, cams: vec![] },
        ]);
        p.settings.intro_path = Some(fake.path("intro.mp4"));
        p.settings.outro_path = Some(fake.path("outro.mp4"));
        p.settings.music_path = Some(fake.path("bgm.wav"));
        p.settings.system_volume = 0.3;
        let sound = |a: f64, b: f64| Proposal { path: Some(fake.path("ding.wav")), volume: Some(0.8), ..Proposal::manual(Kind::Sound, a, b) };
        p.proposals = vec![
            sound(5.0, 5.4), sound(8.9, 12.0),
            Proposal { path: Some(fake.path("over.mp4")), ..Proposal::manual(Kind::Image, 1.0, 9.0) },
            Proposal { path: Some(fake.path("pic.png")), ..Proposal::manual(Kind::Image, 1.0, 9.0) },
            Proposal { effect: Some(Effect::Mono), status: Status::Rejected, ..Proposal::manual(Kind::Effect, 0.0, 9.0) },
        ];
        let plan = Plan::new(&p, &fake, None).unwrap();
        assert!((plan.length - (2.0 + 9.0 + 1.5)).abs() < 1e-9);
        let s: Vec<(f64, f64, f64, bool)> = plan.shots.iter().map(|s| (s.out, s.len, s.at, s.plain)).collect();
        assert_eq!(s, vec![(0.0, 2.0, 0.0, true), (2.0, 4.0, 2.0, false), (6.0, 5.0, 1.0, false), (11.0, 1.5, 0.0, true)]);
        assert_eq!(plan.size, (1920, 1080), "처음 연 영상의 크기");
        assert_eq!(plan.moving.len(), 1, "영상 레이어만");
        assert_eq!(plan.layers.len(), 4, "거절한 것은 빠진다");
        let t = |path: &str, track: usize| -> Vec<&Tone> { plan.tones.iter().filter(|t| t.path == fake.path(path) && t.track == track).collect() };
        assert_eq!(t("intro.mp4", 0).len(), 1);
        assert!(t("outro.mp4", 0).is_empty(), "소리 없는 아웃트로");
        assert_eq!(t("a.mp4", 0)[0].volume, 0.5);
        assert_eq!((t("b.mp4", 0)[0].volume, t("b.mp4", 1)[0].volume), (1.0, 0.3));
        // 효과음: 인트로만큼 밀려서, 파일 길이까지만.
        let d = t("ding.wav", 0);
        assert!(d[0].out == 7.0 && (d[0].len - 0.4).abs() < 1e-9 && d[0].volume == 0.8);
        assert!((d[1].out - 10.9).abs() < 1e-9 && (d[1].len - 0.5).abs() < 1e-9);
        // 음악: 전체에 깔고 되풀이하며 끝 2초에서 줄어든다.
        let m = t("bgm.wav", 0)[0];
        assert_eq!((m.out, m.len, m.repeat, m.fade, m.volume), (0.0, 12.5, Some(4.0), 2.0, 0.15));
        assert_eq!(plan.output(0.0), 2.0);
        assert_eq!(plan.source(2.5), 0.5);
        // 같은 편집은 같은 열쇠, 자리가 바뀌면 다른 열쇠.
        assert_eq!(plan.key, Plan::new(&p, &fake, Some(360.0)).unwrap().key);
        p.proposals.push(cut(0.0, 1.0));
        assert_ne!(plan.key, Plan::new(&p, &fake, None).unwrap().key);
    }

    #[test]
    fn 빈_화면과_잘못된_것() {
        let fake = Fake::new().file("a.mp4", 10.0, (1920, 1080), 1).file("snd.wav", 3.0, (0, 0), 1);
        let blank = "/x/DuoCutRust/blank/빈 화면 14213D.mp4".to_string();
        let mut p = Project::new("project-1", None, 5.0, 0.0);
        assert_eq!(Plan::new(&p, &fake, None).unwrap_err(), "아직 넣은 것이 없습니다");
        p.clips = Some(vec![Clip { id: "1".into(), path: blank.clone(), face: None, start: 0.0, end: 5.0, offset: None, volume: None, voice: None, cams: vec![] }]);
        p.canvas = Some(vec![1080, 1920]);
        let plan = Plan::new(&p, &fake, Some(540.0)).unwrap();
        assert_eq!(plan.size, (540, 960), "세로 영상은 짧은 쪽을 기준으로 줄인다");
        assert_eq!(plan.shots[0].blank.as_deref(), Some("#14213D"));
        assert!(plan.tones.is_empty());
        p.proposals = vec![cut(0.0, 5.0)];
        assert!(Plan::new(&p, &fake, None).unwrap_err().starts_with("남는 구간이 없습니다"));
        p.proposals.clear();
        p.clips.as_mut().unwrap()[0].path = fake.path("snd.wav");
        assert!(Plan::new(&p, &fake, None).unwrap_err().starts_with("영상이 아닌 파일입니다"));
        p.clips.as_mut().unwrap()[0].path = "/없는/파일.mp4".into();
        assert!(Plan::new(&p, &fake, None).unwrap_err().starts_with("파일을 찾을 수 없습니다"));
    }

    /// 빈 화면 파일은 64x64짜리다. 그 크기를 따르면 결과 영상도 64x64가 된다.
    #[test]
    fn 모양을_정하지_않으면_녹화의_크기를_따른다() {
        let fake = Fake::new().file("rec.mp4", 10.0, (640, 360), 1).file("tall.mp4", 10.0, (180, 320), 0).file("wide.mp4", 10.0, (1280, 720), 0);
        let clip = |path: &str| Clip { id: path.into(), path: if path == "blank" { "/x/blank/빈 화면 14213D.mp4".into() } else { fake.path(path) }, face: None, start: 0.0, end: 5.0, offset: None, volume: None, voice: None, cams: vec![] };
        let size = |screen: &str, clips: &[&str]| {
            let mut p = Project::new(screen, None, 10.0, 0.0);
            p.clips = Some(clips.iter().map(|c| clip(c)).collect());
            Plan::new(&p, &fake, None).unwrap().size
        };
        let rec = fake.path("rec.mp4");
        // 처음 연 녹화가 타임라인에 있으면 어디에 있든 그 크기다.
        for clips in [["blank", "rec.mp4"], ["tall.mp4", "rec.mp4"], ["rec.mp4", "tall.mp4"]] { assert_eq!(size(&rec, &clips), (640, 360), "{clips:?}"); }
        // 녹화를 뺐거나 직접 만든 프로젝트면 빈 화면이 아닌 첫 영상을 따른다.
        for screen in [rec.as_str(), "project-1"] { assert_eq!(size(screen, &["blank", "tall.mp4", "wide.mp4"]), (180, 320), "{screen}"); }
        for screen in ["project-1", clip("blank").path.as_str()] { assert_eq!(size(screen, &["blank"]), (1920, 1080), "{screen}"); }
        // 얼굴로만 쓰는 녹화는 크기를 정하지 않는다.
        let mut p = Project::new(&rec, None, 10.0, 0.0);
        p.clips = Some(vec![Clip { face: Some(rec.clone()), ..clip("wide.mp4") }]);
        assert_eq!(Plan::new(&p, &fake, None).unwrap().size, (1280, 720));
    }

    #[test]
    fn 내보내는_크기는_4k까지다() {
        let size = |w: usize, h: usize, max: Option<f64>| {
            let fake = Fake::new().file("s.mp4", 2.0, (w, h), 0);
            Plan::new(&Project::new(&fake.path("s.mp4"), None, 2.0, 0.0), &fake, max).unwrap().size
        };
        for (was, want) in [((5120, 2880), (3840, 2160)), ((4480, 2520), (3840, 2160)), ((6016, 3384), (3840, 2160)), ((4096, 2160), (3840, 2026)), ((5120, 1440), (3840, 1080)), ((2880, 5120), (2160, 3840)),
            ((3840, 2400), (3642, 2276)), ((3840, 2560), (3528, 2352)), ((4096, 4096), (2880, 2880))] { assert_eq!(size(was.0, was.1, None), want, "{was:?}"); }
        // 4K 안이면 그대로다.
        for s in [(3840, 2160), (2160, 3840), (3456, 2234), (3024, 1964), (3440, 1440), (1920, 1080), (2880, 2880)] { assert_eq!(size(s.0, s.1, None), s); }
        // 해상도를 고르면 비율은 그대로 두고 짧은 쪽을 맞춘다. 4K까지인 것은 같고, 미리보기는 커지지 않는다.
        let pick = |w: usize, h: usize, q: i64, max: Option<f64>| {
            let fake = Fake::new().file("s.mp4", 2.0, (w, h), 0);
            let mut p = Project::new(&fake.path("s.mp4"), None, 2.0, 0.0); p.quality = Some(q);
            Plan::new(&p, &fake, max).unwrap().size
        };
        for (was, q, want) in [((1920, 1080), 2160, (3840, 2160)), ((3840, 2160), 1080, (1920, 1080)), ((1080, 1920), 2160, (2160, 3840)), ((1080, 1080), 2160, (2160, 2160)), ((3440, 1440), 2160, (3840, 1608)), ((3456, 2234), 1080, (1670, 1080)), ((1920, 1080), 1080, (1920, 1080))] {
            assert_eq!(pick(was.0, was.1, q, None), want, "{was:?} {q}");
            assert_eq!(pick(was.0, was.1, q, Some(720.0)).0.min(pick(was.0, was.1, q, Some(720.0)).1), 720, "{was:?} {q}");
        }
        // 미리보기는 정해 준 크기를 따른다.
        assert_eq!((size(5120, 2880, Some(720.0)), size(640, 360, Some(720.0))), ((1280, 720), (640, 360)));
    }

    /// 윈도우에서는 OBS의 mkv를 그대로 넣을 수 있다. 본 영상으로는 나오는데 얹거나 앞에 붙이면 빠지던 일이 있었다.
    #[test]
    fn mkv도_레이어와_인트로로_쓴다() {
        let fake = Fake::new().file("s.mp4", 4.0, (640, 360), 1).file("o.mkv", 2.0, (640, 360), 1);
        let mut p = Project::new(&fake.path("s.mp4"), None, 4.0, 0.0);
        p.proposals = vec![Proposal { path: Some(fake.path("o.mkv")), ..Proposal::manual(Kind::Image, 0.0, 2.0) }];
        p.settings.intro_path = Some(fake.path("o.mkv"));
        p.settings.outro_path = Some(fake.path("o.mkv"));
        let plan = Plan::new(&p, &fake, None).unwrap();
        assert_eq!((plan.moving.len(), plan.length, plan.shots.len()), (1, 8.0, 3));
    }
}
