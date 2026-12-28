//! 결과 영상의 한 장면을 그린다. 미리보기와 내보내기가 같이 쓴다.
//! 맥 엔진(Compositor.swift의 render)과 같은 순서, 같은 수치다. 좌표만 왼쪽 위가 0이다.
use super::{image::{self, blur_mask, Img, LUMA}, media::{is_video, name, Media, Video}, plan::{Plan, Shot}, text::{spoken, Look, Texts}};
use crate::{Mark, Res};
use duocut_core::{captions::parse, Effect, Inset, Kind, Layout, Place, Proposal, Segment, Settings};
use std::{collections::HashMap, sync::Arc};

/// 화면·얼굴·채운 소스·더 띄우는 작은 화면(뒤에 소스 번호가 붙는다)의 파일을 여는 이름
const ROLES: [&str; 4] = ["s", "f", "m", "w"];
/// 넘어가는 동안의 앞 조각이 이 조각과 다른 빠르기일 때 쓰는 이름
const OLD: [&str; 4] = ["os", "of", "om", "ow"];
/// 작은 화면이 놓인 자리: 얼굴 자리면 None, 더 띄운 것이면 그 소스(없으면 영상 자신)와 x, y, w, h
type Seat = (Option<Option<usize>>, (f64, f64, f64, f64));
fn ease(x: f64) -> f64 { let t = x.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// 얼굴을 어디에 얼마나 크게 놓을지. 구성이 바뀔 때 이 값들을 섞어 움직임을 만든다. (x, y는 왼쪽 위 모서리, 픽셀)
#[derive(Clone, Copy, Debug)]
struct FaceState { x: f64, y: f64, h: f64, alpha: f64, bg: f64 }
impl FaceState {
    fn mixed(self, o: FaceState, p: f64) -> FaceState {
        let m = |a: f64, b: f64| a + (b - a) * p;
        FaceState { x: m(self.x, o.x), y: m(self.y, o.y), h: m(self.h, o.h), alpha: m(self.alpha, o.alpha), bg: m(self.bg, o.bg) }
    }
}

/// 작은 얼굴이 놓이는 자리 (화면에 대한 비율, 가운데 기준, y는 위에서부터).
/// g는 그 구간이 따로 정한 자리와 크기고(없는 값은 설정을 따른다), cut은 배경을 지워 사람만 놓는지다. 맥 엔진(Model.swift의 pipBox)과 같은 식이다.
pub fn pip_box(st: &Settings, g: &Inset, face_aspect: f64, frame_aspect: f64, cut: bool) -> (f64, f64, f64, f64) {
    let h = g.scale.unwrap_or(st.pip_scale);
    let w = h * face_aspect / frame_aspect.max(0.01);
    let m = if cut { 0.01 } else { 0.02 };
    let (left, right, top, bottom) = (m + w / 2.0, 1.0 - m - w / 2.0, 0.02 * frame_aspect + h / 2.0, if cut { 1.0 - h / 2.0 } else { 1.0 - 0.02 * frame_aspect - h / 2.0 });
    let Some(p) = g.place else { return (g.x.or(st.pip_x).unwrap_or(if st.pip_left { left } else { right }), g.y.or(st.pip_y).unwrap_or(bottom), w, h) };
    let dx = match p { Place::TopLeft | Place::BottomLeft => left, Place::TopRight | Place::BottomRight => right, _ => 0.5 };
    let dy = match p { Place::Top | Place::TopLeft | Place::TopRight => top, Place::Center => 0.5, _ => bottom };
    (g.x.unwrap_or(dx), g.y.unwrap_or(dy), w, h)
}

/// 레이어를 놓을 자리(왼쪽 위 모서리). 직접 끌어 놓은 위치가 있으면 그곳(가운데 기준), 없으면 정해 둔 자리. 가로나 세로 하나만 정했으면 나머지는 정해 둔 자리대로 둔다.
fn spot(l: &Proposal, fallback: Place, w: f64, h: f64, big: (f64, f64)) -> (f64, f64) {
    let (bw, bh) = big;
    let (mx, my) = (bw * 0.035, bh * 0.06);
    let p = l.place.unwrap_or(fallback);
    let x = match p { Place::TopLeft | Place::BottomLeft => mx, Place::TopRight | Place::BottomRight => bw - w - mx, _ => (bw - w) / 2.0 };
    let y = match p { Place::Top | Place::TopLeft | Place::TopRight => my, Place::Bottom | Place::BottomLeft | Place::BottomRight => bh - h - my, Place::Center => (bh - h) / 2.0 };
    // 화면 밖으로 나가지 않게 한다. 화면보다 큰 것은 반대로 빈틈이 생기지 않는 데까지 움직인다. 0으로 막으면 어디로 끌어도 한쪽 끝에 붙는다.
    let fit = |v: f64, room: f64| v.clamp(room.min(0.0), room.max(0.0));
    (l.x.map_or(x, |x| fit(bw * x - w / 2.0, bw - w)).round(), l.y.map_or(y, |y| fit(bh * y - h / 2.0, bh - h)).round())
}

/// 비율이 비슷하면 꽉 채우고, 많이 다르면(세로 영상 등) 전체가 보이게 넣고 빈 곳은 흐린 화면으로 채운다. much(0~1)만큼 키워 넣고, 1이면 꽉 채운다.
fn frame_in(img: &Img, w: usize, h: usize, much: f64) -> Img {
    if img.w == 0 || img.h == 0 { return Img::solid(w, h, [0, 0, 0, 255]); }
    let ratio = (img.w as f64 / img.h as f64) / (w as f64 / h as f64);
    if ratio > 0.88 && ratio < 1.14 || much > 0.999 { return img.filled(w, h); }
    let (sw, sh) = ((w / 10).max(2), (h / 10).max(2));
    let mut out = img.filled(sw, sh).blurred(h as f64 / 400.0).scaled(w, h).dimmed(0.6);
    let (a, b) = (w as f64 / img.w as f64, h as f64 / img.h as f64);
    let s = a.min(b) * (a.max(b) / a.min(b)).powf(much.max(0.0));
    let (fw, fh) = (img.w as f64 * s, img.h as f64 * s);
    out.place(img, (w as f64 - fw) / 2.0, (h as f64 - fh) / 2.0, fw, fh, 1.0);
    out
}

// 색 효과는 모두 널리 알려진 식이고, 빛의 양으로 계산한다.
/// 채도. 밝기는 그대로 두고 색만 진하게(s > 1) 또는 옅게 한다.
fn saturate(c: [f32; 3], s: f32) -> [f32; 3] { let l = LUMA[0] * c[0] + LUMA[1] * c[1] + LUMA[2] * c[2]; [l + (c[0] - l) * s, l + (c[1] - l) * s, l + (c[2] - l) * s] }
/// 따뜻한 색: 색온도 6500K의 흰색을 4600K의 흰색으로 옮긴다(브래드퍼드 색 순응).
/// 행렬 = (XYZ→sRGB) · B⁻¹ · diag(B·흰색4600K ÷ B·흰색6500K) · B · (sRGB→XYZ). B는 브래드퍼드 행렬,
/// 흰색의 자리는 흑체 궤적의 근사식(M. Krystek, Color Research & Application 10, 1985)이다. 아래 시험이 이 식을 다시 셈해 숫자를 확인한다.
const WARM: [[f32; 3]; 3] = [[1.0856, 0.1324, 0.0185], [-0.0064, 0.9653, 0.0058], [-0.0081, -0.0276, 0.6881]];
fn warm(c: [f32; 3]) -> [f32; 3] { WARM.map(|m| m[0] * c[0] + m[1] * c[1] + m[2] * c[2]) }

/// 사람만 남기고 뒤에 옅은 그림자를 깐다. mask는 프레임과 같은 크기.
fn cutout(face: &Img, mask: &[u8]) -> Img {
    if mask.len() != face.w * face.h { return face.clone(); }
    let unit = face.h as f64 / 1080.0;
    // 살짝 흐려 계단 모양을 없애고, 대비를 올려 안쪽은 불투명하게 가장자리만 부드럽게 남긴다.
    let m: Vec<u8> = blur_mask(mask, face.w, face.h, 1.6 * unit).iter().map(|&v| (2.4 * v as f32 - 0.8 * 255.0).clamp(0.0, 255.0) as u8).collect();
    let mut person = face.clone();
    for (p, &a) in person.px.chunks_exact_mut(4).zip(&m) { for k in 0..4 { p[k] = ((p[k] as u32 * a as u32 + 127) / 255) as u8; } }
    let mut out = Img::new(face.w, face.h);
    let soft = blur_mask(&m, face.w, face.h, 14.0 * unit);
    let mut shadow = Img::new(face.w, face.h);
    for (p, &a) in shadow.px.chunks_exact_mut(4).zip(&soft) { p[3] = (a as f32 * 0.32).round() as u8; }
    out.lay(&shadow, 0, (5.0 * unit).round() as i64, 1.0);
    out.lay(&person, 0, 0, 1.0);
    out
}

/// 장면을 그리는 사람. 연 파일과 만든 글자 그림을 기억해 둔다.
pub struct Painter { media: Arc<dyn Media>, videos: HashMap<String, (Box<dyn Video>, u64)>, turn: u64, stills: HashMap<String, Option<Arc<Img>>>, texts: Texts }

impl Painter {
    pub fn new(media: Arc<dyn Media>) -> Painter { Painter { media, videos: HashMap::new(), turn: 0, stills: HashMap::new(), texts: Texts::default() } }

    /// 이 계획에서 쓰지 않는 파일은 닫는다.
    pub fn keep(&mut self, plan: &Plan) {
        let mut used: Vec<String> = vec![];
        for (s, r) in plan.shots.iter().map(|s| (s, ROLES)).chain(plan.shots.iter().filter_map(|s| s.from.as_deref()).flat_map(|f| [(&f.shot, ROLES), (&f.shot, OLD)])) {
            used.push(format!("{}|{}", r[0], s.path)); if let Some(f) = &s.face { used.push(format!("{}|{}", r[1], f.path)); } if let Some(f) = &s.main { used.push(format!("{}|{}", r[2], f.path)); }
            for q in &s.panes { if let (Some(n), Some(f)) = (q.src, &q.face) { used.push(format!("{}{n}|{}", r[3], f.path)); } }
        }
        for m in &plan.moving { used.push(format!("{}|{}", m.layer.id, m.layer.path.as_deref().unwrap_or(""))); }
        self.videos.retain(|k, _| used.contains(k));
        let paths: Vec<&str> = plan.layers.iter().filter_map(|l| l.path.as_deref()).collect();
        self.stills.retain(|k, _| paths.contains(&k.as_str()));
    }

    fn grab(&mut self, role: &str, path: &str, time: f64, max: (usize, usize)) -> Res<Arc<Img>> {
        let key = format!("{role}|{path}");
        self.turn += 1;
        if !self.videos.contains_key(&key) {
            // 한 장면에 드는 파일은 많아야 스물두 개다(화면, 화면을 채울 소스, 얼굴, 더 띄우는 작은 화면 넷, 넘어가는 동안의 앞 조각 것 일곱, 영상 레이어 여덟). 넘치면 가장 오래 안 쓴 것부터 닫는다.
            while self.videos.len() >= 22 { let old = self.videos.iter().min_by_key(|(_, v)| v.1).map(|(k, _)| k.clone()).unwrap(); self.videos.remove(&old); }
            let v = self.media.video(path)?;
            self.videos.insert(key.clone(), (v, 0));
        }
        let (video, used) = self.videos.get_mut(&key).unwrap();
        *used = self.turn;
        video.frame(time.max(0.0), max)
    }
    fn still(&mut self, path: &str) -> Option<Arc<Img>> {
        if let Some(i) = self.stills.get(path) { return i.clone(); }
        // 못 여는 그림은 빼고 그린다. 왜 안 보이는지는 기록에 한 번만 남긴다.
        let i = Img::open(path).map_err(|e| crate::log(&format!("{}: {e}", name(path)))).ok().map(Arc::new);
        self.stills.insert(path.into(), i.clone());
        i
    }

    /// 화면과 얼굴까지 그린 그림(효과와 레이어를 얹기 전)과, 작은 화면들이 놓인 자리. local은 조각 안에서 흐른 결과 시간이다.
    /// roles는 파일을 여는 이름들이고(ROLES), last가 있으면 화면 파일을 그 시간까지만 읽는다(넘어가는 동안 이어 가는 앞 조각).
    #[allow(clippy::too_many_arguments)]
    fn base(&mut self, shot: &Shot, local: f64, st: &Settings, zooms: &[f64], (w, h): (usize, usize), roles: [&str; 4], last: Option<f64>) -> Res<(Img, Vec<Seat>)> {
        let (bw, bh) = (w as f64, h as f64);
        let gone = local * shot.seg.speed;   // 파일에서 지나간 시간
        // 화면을 채울 소스를 골랐으면 그것을 화면처럼 그린다. 그 파일에 그림이 없는 동안에는 영상 자신을 그린다.
        let filled = shot.main.as_ref().filter(|f| { let ft = f.at + gone; ft >= f.lo && ft < f.hi }).and_then(|f| self.grab(roles[2], &f.path, f.at + gone, (w, h)).ok());
        let mut result = match (filled, shot.blank.as_deref().and_then(image::hex)) {
            (Some(i), _) => frame_in(&i, w, h, st.fill),
            (None, Some(c)) => Img::solid(w, h, c),
            (None, None) => frame_in(&*self.grab(roles[0], &shot.path, last.map_or(shot.at + gone, |l| (shot.at + gone).min(l)), (w, h))?, w, h, st.fill),
        };
        for &z in zooms { result = result.zoomed(z); }
        let mut seats: Vec<Seat> = vec![];

        // 2. 얼굴
        if let Some(f) = shot.face.as_ref().filter(|f| { let ft = f.at + gone; ft >= f.lo && ft < f.hi }) {
            if let Ok(raw) = self.grab(roles[1], &f.path, f.at + gone, (w, h)) {
                let aspect = raw.w as f64 / raw.h.max(1) as f64;
                // 화면을 찍은 영상은 배경을 지우지도 뒤집지도 않는다.
                let cut = st.remove_background && !f.plain;
                let state = |g: &Segment| -> FaceState {
                    let b = pip_box(st, &g.inset, aspect, bw / bh, cut);
                    let (fh, fw) = (bh * b.3, bh * b.3 * aspect);
                    let pip = FaceState { x: bw * b.0 - fw / 2.0, y: bh * b.1 - fh / 2.0, h: fh, alpha: 1.0, bg: 0.0 };
                    match g.layout {
                        Layout::Pip => pip,
                        Layout::ScreenOnly => FaceState { alpha: 0.0, ..pip },
                        Layout::FaceFull => FaceState { x: (bw - bh * aspect) / 2.0, y: 0.0, h: bh, alpha: 1.0, bg: if cut { 1.0 } else { 0.0 } },
                    }
                };
                let mut s = state(&shot.seg);
                // 바뀌는 시간은 이 구간이 정한 값이 먼저고, 없으면 전체 설정이다.
                let turn = shot.seg.fade.unwrap_or(st.layout_transition);
                if let Some(prev) = &shot.previous { if turn > 0.01 && local < turn { s = state(prev).mixed(s, ease(local / turn)); } }
                if s.bg > 0.01 {
                    // 화면을 흐리고 어둡게 깔고 그 위에 사람만 올린다.
                    let (sat, m) = ((1.0 - 0.2 * s.bg) as f32, (1.0 - 0.35 * s.bg) as f32);
                    result = result.blurred(bh / 20.0 * s.bg).recolor(|c| { let c = saturate(c, sat); [c[0] * m, c[1] * m, c[2] * m] });
                }
                if s.alpha > 0.01 {
                    let person = if cut { self.media.matte(&raw).map(|m| cutout(&raw, &m)) } else { None };
                    let mut face: Img = person.unwrap_or_else(|| (*raw).clone());
                    if st.face_flip && !f.plain { face = face.flip_x(); }
                    result.lay_sized(&face, s.x, s.y, s.h * aspect, s.h, s.alpha);
                    if shot.seg.layout == Layout::Pip { seats.push((None, (s.x, s.y, s.h * aspect, s.h))); }
                }
            }
        }
        // 더 띄우는 작은 화면들. 얼굴 자리의 것과 같은 모양으로, 차례대로 위에 얹는다. 영상 자신이면 화면 파일의 지금 장면을 그린다.
        for q in &shot.panes {
            let raw = match (&q.face, shot.blank.as_deref().and_then(image::hex)) {
                (Some(f), _) => { let ft = f.at + gone; if ft < f.lo || ft >= f.hi { continue; } self.grab(&format!("{}{}", roles[3], q.src.unwrap_or(0)), &f.path, ft, (w, h)) }
                (None, Some(c)) => Ok(Arc::new(Img::solid(w, h, c))),
                (None, None) => self.grab(roles[0], &shot.path, last.map_or(shot.at + gone, |l| (shot.at + gone).min(l)), (w, h)),
            };
            let Ok(raw) = raw else { continue };
            let (aspect, camera) = (raw.w as f64 / raw.h.max(1) as f64, q.face.as_ref().is_some_and(|f| !f.plain));
            let cut = st.remove_background && camera;
            let state = |g: &Inset| { let b = pip_box(st, g, aspect, bw / bh, cut); let (fh, fw) = (bh * b.3, bh * b.3 * aspect); FaceState { x: bw * b.0 - fw / 2.0, y: bh * b.1 - fh / 2.0, h: fh, alpha: 1.0, bg: 0.0 } };
            let (mut s, turn) = (state(&q.inset), shot.seg.fade.unwrap_or(st.layout_transition));
            if let Some(g) = &q.from { if turn > 0.01 && local < turn { s = state(g).mixed(s, ease(local / turn)); } }
            let mut pic = if cut { self.media.matte(&raw).map(|m| cutout(&raw, &m)) } else { None }.unwrap_or_else(|| (*raw).clone());
            if st.face_flip && camera { pic = pic.flip_x(); }
            result.lay_sized(&pic, s.x, s.y, s.h * aspect, s.h, 1.0);
            seats.push((Some(q.src), (s.x, s.y, s.h * aspect, s.h)));
        }
        Ok((result, seats))
    }

    /// 결과 시간 out의 장면과, 거기 놓인 것들의 자리.
    pub fn frame(&mut self, plan: &Plan, out: f64) -> Res<(Img, Vec<Mark>)> {
        let (shot, local) = plan.shot(out).ok_or("그릴 것이 없습니다")?;
        let shot: Shot = shot.clone();
        let (w, h) = plan.size;
        let (bw, bh) = (w as f64, h as f64);
        let mut st = plan.settings.clone();
        if shot.plain { st.cut_style = "none".into(); }
        // 배경을 지울 수 없는 컴퓨터에서는 얼굴을 네모 그대로 놓는다.
        st.remove_background &= self.media.can_matte();
        let gone = local * shot.seg.speed;   // 파일에서 지나간 시간
        let t = shot.seg.start + gone;   // 타임라인 시간
        let live: Vec<Proposal> = if shot.plain { vec![] } else { plan.layers.iter().filter(|l| t >= l.start && t < l.end).cloned().collect() };
        let mut boxes: Vec<Mark> = vec![];
        let mut mark = |id: &str, kind: &str, x: f64, y: f64, mw: f64, mh: f64| {
            boxes.push(Mark { id: id.into(), kind: kind.into(), x: (x + mw / 2.0) / bw, y: (y + mh / 2.0) / bh, w: mw / bw, h: mh / bh, handles: false, guides: vec![] });
        };
        // 레이어가 나타나고 사라질 때 0→1→0으로 움직이는 값. d는 따로 정하지 않았을 때의 초.
        let ramp = |l: &Proposal, d: f64| { let d = l.fade.unwrap_or(d); if d > 0.0 { ease(((t - l.start) / d).min((l.end - t) / d)) } else { 1.0 } };
        // 말하는 흐름을 따르는 모양에서, 지금까지 말한 단어 수.
        let said = |l: &Proposal, look: Look| if look.timed() && l.end > l.start { spoken(&parse(l.text.as_deref().unwrap_or("")), (t - l.start) / (l.end - l.start)) } else { -1 };

        // 1~2. 화면과 얼굴. 그림째로 넘어가는 동안에는 앞 조각의 그림도 그려서 섞는다(확대 효과는 둘 다에 건다).
        let zooms: Vec<f64> = live.iter().filter(|l| l.kind == Kind::Effect && l.effect == Some(Effect::Zoom)).map(|l| 1.0 + (l.scale.unwrap_or(1.3) - 1.0) * ramp(l, 0.4)).collect();
        let (mut result, seats);
        match shot.from.as_deref().filter(|f| local < f.len) {
            None => (result, seats) = self.base(&shot, local, &st, &zooms, (w, h), ROLES, None)?,
            Some(f) => {
                // 앞 조각과 빠르기가 같으면 같은 파일의 같은 장면을 보므로 연 파일을 함께 쓴다.
                let (k, roles) = (local / f.len, if f.shot.seg.speed == shot.seg.speed { ROLES } else { OLD });
                if f.effect == "dip" {
                    // 검게 닫았다가 연다. 앞 절반에는 앞 조각만, 뒤 절반에는 이 조각만 보인다.
                    if k < 0.5 { (result, seats) = (self.base(&f.shot, local, &st, &zooms, (w, h), roles, Some(f.last))?.0.dimmed(1.0 - ease(k * 2.0)), vec![]); }
                    else { let b = self.base(&shot, local, &st, &zooms, (w, h), ROLES, None)?; (result, seats) = (b.0.dimmed(ease(k * 2.0 - 1.0)), b.1); }
                } else {
                    let (a, b) = (self.base(&f.shot, local, &st, &zooms, (w, h), roles, Some(f.last))?.0, self.base(&shot, local, &st, &zooms, (w, h), ROLES, None)?);
                    if f.effect == "slide" {
                        // 새 그림이 오른쪽에서 밀고 들어온다.
                        let dx = (bw * ease(k)).round() as i64;
                        result = Img::solid(w, h, [0, 0, 0, 255]);
                        result.lay(&a, -dx, 0, 1.0);
                        result.lay(&b.0, w as i64 - dx, 0, 1.0);
                        seats = b.1.into_iter().map(|(n, r)| (n, (r.0 + (w as i64 - dx) as f64, r.1, r.2, r.3))).collect();
                    } else { (result, seats) = (a.mixed(&b.0, ease(k)), b.1); }
                }
            }
        }
        for (n, (x, y, mw, mh)) in seats { match n { None => mark("", "face", x, y, mw, mh), Some(n) => mark(&n.map_or("own".into(), |n| n.to_string()), "window", x, y, mw, mh) } }

        // 3. 컷마다 살짝 확대해 튀는 느낌을 줄인다
        if st.cut_style == "punch" && shot.seg.run % 2 == 1 { result = result.zoomed(1.06); }

        // 4. 색 효과
        for l in live.iter().filter(|l| l.kind == Kind::Effect) {
            let fx = match l.effect {
                Some(Effect::Mono) => result.mono(),
                Some(Effect::Vivid) => result.recolor(|c| saturate(c, 1.35).map(|v| (v - 0.5) * 1.08 + 0.5)),
                Some(Effect::Warm) => result.recolor(warm),
                Some(Effect::Blur) => result.blurred(bh / 50.0),
                Some(Effect::Zoom) | None => continue,
            };
            result = result.mixed(&fx, ramp(l, 0.25));
        }

        // 5. 이미지
        for l in live.iter().filter(|l| l.kind == Kind::Image) {
            let Some(path) = l.path.as_deref() else { continue };
            let img = match plan.moving.iter().find(|m| m.layer.id == l.id) {
                Some(m) => {
                    let ft = t - l.start + l.trim.unwrap_or(0.0);   // 영상 레이어: 지금 프레임
                    if ft >= m.length { continue; }
                    match self.grab(&l.id, path, ft, (w, h)) { Ok(i) => i, Err(_) => continue }
                }
                None => { if is_video(path) { continue; } match self.still(path) { Some(i) => i, None => continue } }
            };
            if img.w == 0 || img.h == 0 { continue; }
            let ih = bh * l.scale.unwrap_or(0.15);
            let iw = ih * img.w as f64 / img.h as f64;
            let (x, y) = spot(l, Place::TopRight, iw, ih, (bw, bh));
            result.lay_sized(&img, x, y, iw, ih, ramp(l, 0.2));
            mark(&l.id, "image", x, y, iw, ih);
        }

        // 6. 글자 (제목, 자막 순)
        for l in live.iter().filter(|l| l.kind == Kind::Text) {
            let look = l.style.as_deref().and_then(Look::parse).unwrap_or(Look::Plain);
            let Some(img) = l.text.as_deref().and_then(|x| self.texts.image(x, bh * 0.075 * l.scale.unwrap_or(1.0), bw * 0.84, look, &st.caption_accent, said(l, look), l.place.unwrap_or(Place::Center).side())) else { continue };
            let (x, y) = spot(l, Place::Center, img.w as f64, img.h as f64, (bw, bh));
            result.lay(&img, x as i64, y as i64, ramp(l, 0.25));
            mark(&l.id, "text", x, y, img.w as f64, img.h as f64);
        }
        // 같은 때 나오는 자막이 여럿이면 겹치지 않게 차례로 쌓는다(끌어 놓은 자막은 제자리).
        let (mut stack_top, mut stack_bottom) = (0.0, 0.0);
        for l in live.iter().filter(|l| l.kind == Kind::Caption) {
            let look = l.style.as_deref().and_then(Look::parse).unwrap_or(Look::of(&st));
            let Some(text) = l.text.as_deref().filter(|x| !x.is_empty()) else { continue };
            let Some(img) = self.texts.image(text, bh.min(bw * 1.1) * 0.042 * st.caption_size * l.scale.unwrap_or(1.0), bw * 0.72, look, &st.caption_accent, said(l, look), l.place.unwrap_or(st.caption_place).side()) else { continue };
            let (x, mut y) = spot(l, st.caption_place, img.w as f64, img.h as f64, (bw, bh));
            if l.y.is_none() {
                let gap = img.h as f64 + bh * 0.008;
                match l.place.unwrap_or(st.caption_place) {
                    Place::Top | Place::TopLeft | Place::TopRight => { y += stack_top; stack_top += gap; }
                    Place::Bottom | Place::BottomLeft | Place::BottomRight => { y -= stack_bottom; stack_bottom += gap; }
                    Place::Center => {}
                }
            }
            result.lay(&img, x as i64, y as i64, 1.0);
            mark(&l.id, "caption", x, y, img.w as f64, img.h as f64);
        }

        // 7. 컷 앞뒤로 잠깐 어두워지는 전환
        if st.cut_style == "fade" {
            let mut a = 1.0f64;
            if shot.seg.after_cut { a = a.min(ease(local / 0.15)); }
            if shot.seg.before_cut { a = a.min(ease((shot.len - local) / 0.15)); }
            if a < 0.999 { result = result.dimmed(a); }
        }
        Ok((result, boxes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::soft::fake::{time_code, Fake};
    use duocut_core::{Clip, Project};

    fn setup() -> (Arc<Fake>, Project) {
        let fake = Fake::new().file("s.mp4", 20.0, (640, 360), 1).file("f.mp4", 20.0, (320, 180), 0);
        let p = Project::new(&fake.path("s.mp4"), Some(&fake.path("f.mp4")), 20.0, 20.0);
        (Arc::new(fake), p)
    }
    fn paint(fake: &Arc<Fake>, p: &Project, out: f64) -> (Img, Vec<Mark>) {
        let plan = Plan::new(p, &**fake, None).unwrap();
        Painter::new(fake.clone()).frame(&plan, out).unwrap()
    }

    #[test]
    fn 화면_위에_작은_얼굴() {
        let (fake, mut p) = setup();
        p.proposals = vec![Proposal::manual(Kind::Cut, 0.0, 2.0)];
        let (img, boxes) = paint(&fake, &p, 1.5);
        assert_eq!((img.w, img.h), (640, 360));
        // 화면: 자른 2초를 건너뛰어 파일의 3.5초를 보여 준다.
        assert_eq!(img.at(10, 10), [time_code(3.5), fake.seed("s.mp4"), 0, 255]);
        assert_eq!(img.at(400, 10)[2], 255);
        // 얼굴: 오른쪽 아래(네모 그대로, 여백을 두고). 높이는 화면의 36%.
        assert_eq!(boxes.len(), 1);
        let b = &boxes[0];
        assert_eq!((b.kind.as_str(), b.id.as_str()), ("face", ""));
        assert!((b.h - 0.36).abs() < 1e-6 && (b.w - 0.36).abs() < 1e-6, "{b:?}");
        assert!((b.x - (1.0 - 0.02 - 0.18)).abs() < 1e-6 && (b.y - (1.0 - 0.02 * 16.0 / 9.0 - 0.18)).abs() < 1e-6, "{b:?}");
        let (cx, cy) = ((b.x * 640.0) as usize, (b.y * 360.0) as usize);
        assert_eq!(img.at(cx - 20, cy)[..2], [time_code(3.5), fake.seed("f.mp4")]);
        // 끌어 옮긴 자리, 좌우 반전.
        p.settings.pip_x = Some(0.3);
        p.settings.pip_y = Some(0.4);
        p.settings.face_flip = true;
        let (img, boxes) = paint(&fake, &p, 1.5);
        assert!((boxes[0].x - 0.3).abs() < 1e-6 && (boxes[0].y - 0.4).abs() < 1e-6);
        let (cx, cy) = ((0.3 * 640.0) as usize, (0.4 * 360.0) as usize);
        assert_eq!(img.at(cx - 30, cy)[1..3], [fake.seed("f.mp4"), 255], "뒤집혀서 왼쪽이 파랗다");
        assert_eq!(img.at(cx + 30, cy)[1..3], [fake.seed("f.mp4"), 0]);
    }

    #[test]
    fn 구성에_따라_얼굴이_달라진다() {
        let (fake, mut p) = setup();
        let lay = |l, a, b| Proposal { layout: Some(l), ..Proposal::manual(Kind::Layout, a, b) };
        p.proposals = vec![lay(Layout::ScreenOnly, 0.0, 5.0), lay(Layout::FaceFull, 5.0, 10.0)];
        p.settings.layout_transition = 1.0;
        let (img, boxes) = paint(&fake, &p, 2.0);
        assert!(boxes.is_empty());
        assert_eq!(img.at(600, 300)[1], fake.seed("s.mp4"), "화면만");
        // 얼굴 크게: 화면을 가득 덮는다(비율이 같다).
        let (img, boxes) = paint(&fake, &p, 8.0);
        assert!(boxes.is_empty(), "크게 볼 때는 끌 수 없다");
        assert_eq!(img.at(10, 10)[1], fake.seed("f.mp4"));
        assert_eq!(img.at(630, 350)[1], fake.seed("f.mp4"));
        // 바뀌는 중(5.5초): 얼굴이 작은 자리에서 커지는 중이라 왼쪽 위는 아직 화면이다.
        let (img, _) = paint(&fake, &p, 5.5);
        assert_eq!(img.at(5, 5)[1], fake.seed("s.mp4"));
        assert!(img.at(400, 250)[1] != fake.seed("s.mp4"), "가운데 아래는 얼굴이 섞였다");
        // 바로 바뀌게 하면 5.01초에도 가득 덮는다.
        p.settings.layout_transition = 0.0;
        assert_eq!(paint(&fake, &p, 5.01).0.at(5, 5)[1], fake.seed("f.mp4"));
        // 10초부터는 다시 작은 얼굴.
        assert_eq!(paint(&fake, &p, 12.0).1.len(), 1);
    }

    #[test]
    fn 고른_카메라를_그린다() {
        let fake = Arc::new(Fake::new().file("s.mp4", 20.0, (640, 360), 1).file("f.mp4", 20.0, (320, 180), 0).file("c1.mp4", 20.0, (320, 180), 0).file("c2.mp4", 20.0, (320, 180), 0));
        let mut p = Project::new(&fake.path("s.mp4"), Some(&fake.path("f.mp4")), 20.0, 20.0);
        p.clips = Some(vec![Clip { cams: vec![duocut_core::Cam::new(fake.path("c1.mp4"), 0.0, None), duocut_core::Cam::new(fake.path("c2.mp4"), 1.0, None)], ..p.track().remove(0) }]);
        p.set_layout(5.0, 10.0, Layout::Pip, Some(1));
        p.set_layout(10.0, 15.0, Layout::FaceFull, Some(2));
        p.settings.layout_transition = 0.0;
        // 작은 얼굴 자리에 그 구간의 카메라가 나온다. 카메라만 바뀌는 곳(5초)은 바로 바뀐다.
        let small = |p: &Project, t: f64| { let (img, boxes) = paint(&fake, p, t); let b = &boxes[0]; img.at((b.x * 640.0) as usize - 20, (b.y * 360.0) as usize)[..2].to_vec() };
        assert_eq!((small(&p, 2.0), small(&p, 4.97), small(&p, 5.0), small(&p, 7.0)), (vec![time_code(2.0), fake.seed("f.mp4")], vec![time_code(4.97), fake.seed("f.mp4")], vec![time_code(5.0), fake.seed("c1.mp4")], vec![time_code(7.0), fake.seed("c1.mp4")]));
        // 크게 볼 때도 고른 카메라고, 그 카메라의 싱크만큼 밀린 장면이다.
        assert_eq!(paint(&fake, &p, 12.0).0.at(10, 10)[..2], [time_code(13.0), fake.seed("c2.mp4")]);
        assert_eq!(small(&p, 17.0), [time_code(17.0), fake.seed("f.mp4")]);
        // 얼굴 영상 없이 카메라만 있으면 첫 카메라가 얼굴이다.
        p.clips.as_mut().unwrap()[0].face = None;
        assert_eq!(small(&p, 2.0), [time_code(2.0), fake.seed("c1.mp4")]);
    }

    #[test]
    fn 구간마다_화면을_채울_소스와_작은_화면의_자리를_정한다() {
        use duocut_core::{Cam, Scene};
        let fake = Arc::new(Fake::new().file("s.mp4", 20.0, (640, 360), 1).file("f.mp4", 20.0, (320, 180), 0).file("m.mp4", 20.0, (640, 360), 0).file("c.mp4", 6.0, (320, 180), 0));
        let mut p = Project::new(&fake.path("s.mp4"), Some(&fake.path("f.mp4")), 20.0, 20.0);
        // 1번은 둘째 모니터(0.5초 늦게 맞춘다), 2번은 6초에서 끝나는 카메라.
        p.clips = Some(vec![Clip { cams: vec![Cam { screen: true, ..Cam::new(fake.path("m.mp4"), 0.5, None) }, Cam::new(fake.path("c.mp4"), 0.0, None)], ..p.track().remove(0) }]);
        p.settings.layout_transition = 1.0;
        let scene = |l, main, cam| Scene::new("", l, main, cam);
        // 소스가 바뀌는 곳은 그림째로 넘어간다(아래의 다른 시험). 여기서는 자리만 보려고 끊어서 넘긴다.
        let cut = || Some("cut".to_string());
        p.apply_scene(&Scene { place: Some(Place::TopLeft), scale: Some(0.25), transition: cut(), ..scene(Layout::Pip, Some(1), Some(2)) }, 4.0, 8.0);
        p.apply_scene(&Scene { transition: cut(), ..scene(Layout::ScreenOnly, Some(2), None) }, 8.0, 12.0);
        p.apply_scene(&Scene { x: Some(0.3), y: Some(0.4), transition: cut(), ..scene(Layout::Pip, Some(1), None) }, 12.0, 16.0);
        p.apply_scene(&Scene { place: Some(Place::BottomLeft), ..scene(Layout::Pip, Some(1), None) }, 16.0, 20.0);
        let plan = Plan::new(&p, &*fake, None).unwrap();
        assert_eq!(plan.shots.iter().map(|s| (s.seg.start, s.seg.main, s.main.as_ref().map(|m| (m.path.clone(), m.at, m.plain)), s.previous.is_some())).collect::<Vec<_>>(), [(0.0, None, None, false), (4.0, Some(1), Some((fake.path("m.mp4"), 4.5, true)), false),
            (8.0, None, None, false), (12.0, Some(1), Some((fake.path("m.mp4"), 12.5, true)), false), (16.0, Some(1), Some((fake.path("m.mp4"), 16.5, true)), true)], "그림이 없는 소스는 채우지 않고, 소스가 같을 때만 작은 화면을 움직인다");
        assert!(plan.shots.iter().all(|s| s.from.is_none()), "끊어서 넘기라고 한 곳과 소스가 같은 곳은 그림째로 넘어가지 않는다");
        let (s, f, m, c) = (fake.seed("s.mp4"), fake.seed("f.mp4"), fake.seed("m.mp4"), fake.seed("c.mp4"));
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        let mid = |img: &Img, b: &Mark| img.at((b.x * 640.0) as usize - 10, (b.y * 360.0) as usize)[..2].to_vec();
        // 처음에는 영상 자신 위에 얼굴.
        let (img, boxes) = paint(&fake, &p, 2.0);
        assert_eq!((img.at(10, 10)[..2].to_vec(), mid(&img, &boxes[0])), (vec![time_code(2.0), s], vec![time_code(2.0), f]));
        // 4초: 둘째 모니터가 화면을 채우고(그 소스의 싱크만큼 밀린 장면), 2번 카메라가 왼쪽 위에 높이 25%로 놓인다. 끊어서 넘기라고 했으므로 바로 바뀐다.
        for t in [4.02, 5.0] {
            let (img, boxes) = paint(&fake, &p, t);
            let b = &boxes[0];
            assert!(near(b.h, 0.25) && near(b.w, 0.25) && near(b.x, 0.02 + 0.125) && near(b.y, 0.02 * 16.0 / 9.0 + 0.125), "{t}: {b:?}");
            assert_eq!((img.at(600, 300)[..2].to_vec(), mid(&img, b)), (vec![time_code(t + 0.5), m], vec![time_code(t), c]), "{t}");
        }
        // 카메라 파일이 끝나면 작은 화면만 사라지고, 채운 소스는 그대로다.
        let (img, boxes) = paint(&fake, &p, 7.0);
        assert!(boxes.is_empty() && img.at(60, 60)[..2] == [time_code(7.5), m]);
        // 그 시간에 그림이 없는 소스로 채우라고 하면 영상 자신이 나온다.
        assert_eq!(paint(&fake, &p, 10.0).0.at(60, 60)[..2], [time_code(10.0), s]);
        // 끌어 놓은 자리(x, y)가 구석보다 먼저다.
        let (img, boxes) = paint(&fake, &p, 12.02);
        assert!(near(boxes[0].x, 0.3) && near(boxes[0].y, 0.4) && near(boxes[0].h, 0.36), "{:?}", boxes[0]);
        assert_eq!((img.at(600, 20)[..2].to_vec(), mid(&img, &boxes[0])), (vec![time_code(12.52), m], vec![time_code(12.02), f]));
        // 16초: 소스는 같고 자리만 바뀐다. 전체 설정의 시간(1초)에 걸쳐 옮겨 간다.
        let (left, low) = (0.02 + 0.18, 1.0 - 0.02 * 16.0 / 9.0 - 0.18);
        let b = paint(&fake, &p, 16.5).1.remove(0);
        assert!(b.x < 0.3 - 0.01 && b.x > left + 0.01 && b.y > 0.4 + 0.01 && b.y < low - 0.01, "{b:?}");
        let b = paint(&fake, &p, 17.5).1.remove(0);
        assert!(near(b.x, left) && near(b.y, low), "{b:?}");
        // 그 구간이 정한 시간이 전체 설정보다 먼저다: 0이면 바로, 2초면 더 천천히.
        let last = p.proposals.iter().position(|q| q.start == 16.0).unwrap();
        p.proposals[last].fade = Some(0.0);
        let b = paint(&fake, &p, 16.02).1.remove(0);
        assert!(near(b.x, left) && near(b.y, low), "{b:?}");
        p.proposals[last].fade = Some(2.0);
        assert!(paint(&fake, &p, 17.5).1[0].x > left + 0.005);
        (p.proposals[last].fade, p.settings.layout_transition) = (None, 0.0);
        assert!(near(paint(&fake, &p, 16.02).1[0].x, left));
    }

    /// 빛의 양으로 섞은 값(image.rs의 mixed와 같은 식)
    fn blend(a: u8, b: u8, k: f64) -> f64 {
        let lin = |v: u8| { let c = v as f64 / 255.0; if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } };
        let y = lin(a) * (1.0 - k) + lin(b) * k;
        (if y <= 0.0031308 { y * 12.92 } else { 1.055 * y.powf(1.0 / 2.4) - 0.055 }) * 255.0
    }
    #[test]
    fn 소스가_바뀌는_곳은_그림째로_넘어간다() {
        use duocut_core::{Cam, Scene};
        let fake = Arc::new(Fake::new().file("s.mp4", 30.0, (640, 360), 1).file("f.mp4", 30.0, (320, 180), 0).file("m.mp4", 30.0, (640, 360), 0));
        let mut p = Project::new(&fake.path("s.mp4"), Some(&fake.path("f.mp4")), 30.0, 30.0);
        p.clips = Some(vec![Clip { cams: vec![Cam { screen: true, ..Cam::new(fake.path("m.mp4"), 0.0, None) }], ..p.track().remove(0) }]);
        (p.settings.layout_transition, p.settings.default_layout) = (1.0, Layout::ScreenOnly);
        let scene = |main, fade, how: Option<&str>| Scene { fade, transition: how.map(Into::into), ..Scene::new("", Layout::ScreenOnly, main, None) };
        p.apply_scene(&scene(Some(1), None, None), 4.0, 8.0);                  // 모습을 고르지 않았다: 겹치며 넘어간다(전체 설정의 1초)
        p.apply_scene(&scene(None, Some(1.0), Some("dip")), 8.0, 12.0);
        p.apply_scene(&scene(Some(1), Some(1.0), Some("slide")), 12.0, 16.0);
        p.apply_scene(&scene(None, Some(1.0), Some("cut")), 16.0, 20.0);
        p.apply_scene(&scene(Some(1), Some(2.0), None), 20.0, 21.0);           // 짧은 조각: 시간은 짧은 쪽의 절반까지다
        p.apply_scene(&scene(Some(1), Some(0.0), Some("cross")), 24.0, 26.0);  // 시간이 0이면 모습을 골라도 바로 바뀐다
        let plan = Plan::new(&p, &*fake, None).unwrap();
        assert_eq!(plan.shots.iter().map(|s| (s.seg.start, s.from.as_ref().map(|f| (f.effect.as_str(), f.len, f.shot.at, f.shot.seg.main)))).collect::<Vec<_>>(), [(0.0, None), (4.0, Some(("cross", 1.0, 4.0, None))), (8.0, Some(("dip", 1.0, 8.0, Some(1)))), (12.0, Some(("slide", 1.0, 12.0, None))),
            (16.0, None), (20.0, Some(("cross", 0.5, 20.0, None))), (21.0, Some(("cross", 0.5, 21.0, Some(1)))), (24.0, None), (26.0, Some(("cross", 1.0, 26.0, Some(1))))]);
        let (s, m) = (fake.seed("s.mp4"), fake.seed("m.mp4"));
        let px = |p: &Project, t: f64, x: usize| paint(&fake, p, t).0.at(x, 100);
        let near = |got: u8, want: f64| (got as f64 - want).abs() <= 1.5;
        // 겹치기: 한가운데(4.5초)는 두 그림의 평균이다. 앞 그림은 멈추지 않고 계속 흐른다(두 파일 모두 4.5초의 장면이라 빨강이 그대로다).
        let mid = px(&p, 4.5, 100);
        assert!(mid[0] == time_code(4.5) && near(mid[1], blend(s, m, 0.5)) && mid[2] == 0, "{mid:?}");
        let (early, late) = (px(&p, 4.1, 100), px(&p, 4.9, 100));
        assert!(early[0] == time_code(4.1) && near(early[1], blend(s, m, ease(0.1))) && near(late[1], blend(s, m, ease(0.9))), "{early:?} {late:?}");
        assert_eq!((px(&p, 3.97, 100)[..2].to_vec(), px(&p, 5.0, 100)[..2].to_vec()), (vec![time_code(3.97), s], vec![time_code(5.0), m]), "넘어가기 전과 다 넘어간 뒤");
        // 검게: 한가운데는 검고, 앞 절반은 어두워지는 앞 그림, 뒤 절반은 밝아지는 새 그림이다.
        assert_eq!(px(&p, 8.5, 100)[..3], [0, 0, 0]);
        let (a, b) = (px(&p, 8.25, 100), px(&p, 8.75, 100));
        assert!(near(a[1], blend(0, m, 0.5)) && near(b[1], blend(0, s, 0.5)) && near(a[0], blend(0, time_code(8.25), 0.5)), "{a:?} {b:?}");
        // 밀기: 절반 지났을 때 왼쪽 절반은 밀려 나가는 앞 그림의 오른쪽 절반(파랑 255), 오른쪽 절반은 들어오는 새 그림의 왼쪽 절반(파랑 0)이다.
        assert_eq!((px(&p, 12.5, 100), px(&p, 12.5, 500)), ([time_code(12.5), s, 255, 255], [time_code(12.5), m, 0, 255]));
        assert_eq!((px(&p, 12.02, 100)[1..3].to_vec(), px(&p, 12.98, 500)[1..3].to_vec()), (vec![s, 0], vec![m, 255]));
        // 끊기: 시간을 정해도 섞이지 않는다.
        assert_eq!((px(&p, 15.97, 100)[1], px(&p, 16.02, 100)[1], px(&p, 16.5, 100)[1]), (m, s, s));
        assert_eq!(px(&p, 24.02, 100)[1], m, "시간이 0이면 바로 바뀐다");
        // 전체 설정이 0이고 구간도 시간을 정하지 않았으면 예전처럼 바로 바뀐다.
        let mut q = p.clone(); q.settings.layout_transition = 0.0;
        assert_eq!((px(&q, 4.02, 100)[1], Plan::new(&q, &*fake, None).unwrap().shots[1].from.is_none()), (m, true));
        // 빠르기를 바꾼 조각: 시간은 결과 시간이고, 앞 그림은 제 빠르기로 계속 흐른다(0~4초를 2배로 돌리면 결과의 2초에서 바뀌고, 2.5초에 앞 그림은 파일의 5초, 새 그림은 4.5초다).
        let mut q = p.clone(); q.set_speed(0.0, 4.0, 2.0, false);
        let plan = Plan::new(&q, &*fake, None).unwrap();
        assert_eq!(plan.shots[1].from.as_ref().map(|f| (f.len, f.shot.at, f.shot.seg.speed)), Some((1.0, 4.0, 2.0)));
        let mid = px(&q, 2.5, 100);
        assert!(near(mid[0], blend(time_code(5.0), time_code(4.5), 0.5)) && near(mid[1], blend(s, m, 0.5)), "{mid:?}");
        q.set_speed(0.0, 4.0, 8.0, false);   // 결과에서 0.5초짜리 조각: 0.25초까지만 걸린다
        assert_eq!(Plan::new(&q, &*fake, None).unwrap().shots[1].from.as_ref().map(|f| f.len), Some(0.25));
        // 모습을 고른 구간의 한가운데에서 빠르기만 바뀌면 거기서 또 넘어가지 않는다.
        let mut q = p.clone(); q.set_speed(9.0, 10.0, 2.0, false);
        let plan = Plan::new(&q, &*fake, None).unwrap();
        assert_eq!(plan.shots.iter().filter(|x| x.seg.start >= 8.0 && x.seg.end <= 12.0).map(|x| x.from.as_ref().map(|f| f.effect.clone())).collect::<Vec<_>>(), [Some("dip".to_string()), None, None]);
        // 자른 곳을 사이에 두면 넘어가지 않는다(컷의 규칙을 따른다).
        let mut q = p.clone(); q.proposals.push(Proposal::manual(Kind::Cut, 3.5, 4.0));
        assert!(Plan::new(&q, &*fake, None).unwrap().shots[1].from.is_none() && px(&q, 3.52, 100)[1] == m);
    }
    #[test]
    fn 자리만_바뀌는_곳도_모습을_고르면_그림째로_넘어간다() {
        let (fake, mut p) = setup();
        use duocut_core::Scene;
        p.settings.layout_transition = 1.0;
        p.apply_scene(&Scene::new("", Layout::FaceFull, None, None), 5.0, 10.0);                                             // 고르지 않으면 얼굴이 커지며 움직인다
        p.apply_scene(&Scene { transition: Some("cross".into()), ..Scene::new("", Layout::ScreenOnly, None, None) }, 10.0, 15.0);
        p.apply_scene(&Scene { transition: Some("cut".into()), ..Scene::new("", Layout::FaceFull, None, None) }, 15.0, 20.0);
        let plan = Plan::new(&p, &*fake, None).unwrap();
        assert_eq!(plan.shots.iter().map(|s| (s.previous.is_some(), s.from.as_ref().map(|f| f.effect.clone()))).collect::<Vec<_>>(), [(false, None), (true, None), (false, Some("cross".into())), (false, None)]);
        // 10.5초: 가득 찬 얼굴(앞 그림, 계속 흐른다)과 화면이 반씩 섞인다. 얼굴이 작아지며 움직이지 않는다.
        let (s, f) = (fake.seed("s.mp4"), fake.seed("f.mp4"));
        let mid = paint(&fake, &p, 10.5).0;
        for at in [(5, 5), (600, 300)] { let c = mid.at(at.0, at.1); assert!(c[0] == time_code(10.5) && (c[1] as f64 - blend(f, s, 0.5)).abs() <= 1.5, "{at:?} {c:?}"); }
        assert_eq!((paint(&fake, &p, 15.02).0.at(5, 5)[1], paint(&fake, &p, 14.0).0.at(5, 5)[1]), (f, s), "끊기는 움직이지도 섞이지도 않는다");
    }

    #[test]
    fn 화면을_찍은_영상은_배경을_지우거나_뒤집지_않는다() {
        use duocut_core::{Cam, Scene};
        let mut fake = Fake::new().file("s.mp4", 20.0, (640, 360), 1).file("f.mp4", 20.0, (320, 180), 0).file("m.mp4", 20.0, (320, 180), 0);
        fake.matte = true;
        let fake = Arc::new(fake);
        let mut p = Project::new(&fake.path("s.mp4"), Some(&fake.path("f.mp4")), 20.0, 20.0);
        p.clips = Some(vec![Clip { cams: vec![Cam { screen: true, ..Cam::new(fake.path("m.mp4"), 0.0, None) }], ..p.track().remove(0) }]);
        p.settings.face_flip = true;
        p.apply_scene(&Scene::new("", Layout::Pip, None, Some(1)), 5.0, 10.0);
        p.apply_scene(&Scene::new("", Layout::FaceFull, None, Some(1)), 10.0, 15.0);
        p.apply_scene(&Scene::new("", Layout::ScreenOnly, Some(0), None), 15.0, 20.0);
        let (s, f, m) = (fake.seed("s.mp4"), fake.seed("f.mp4"), fake.seed("m.mp4"));
        // 얼굴은 사람만 남고(왼쪽 절반) 뒤집힌다. 바닥에 붙는다.
        let (img, boxes) = paint(&fake, &p, 2.0);
        let (cx, cy) = ((boxes[0].x * 640.0) as usize, (boxes[0].y * 360.0) as usize);
        assert!((boxes[0].y - (1.0 - 0.18)).abs() < 1e-6 && img.at(cx - 40, cy)[1] == s && img.at(cx + 40, cy)[1..3] == [f, 0], "{:?}", boxes[0]);
        // 둘째 모니터는 네모 그대로, 뒤집지 않고, 네모일 때의 여백으로 놓인다.
        let (img, boxes) = paint(&fake, &p, 7.0);
        let (cx, cy) = ((boxes[0].x * 640.0) as usize, (boxes[0].y * 360.0) as usize);
        assert!((boxes[0].y - (1.0 - 0.02 * 16.0 / 9.0 - 0.18)).abs() < 1e-6 && (boxes[0].x - (1.0 - 0.02 - 0.18)).abs() < 1e-6, "{:?}", boxes[0]);
        assert_eq!((img.at(cx - 40, cy)[1..3].to_vec(), img.at(cx + 40, cy)[1..3].to_vec()), (vec![m, 0], vec![m, 255]));
        // 크게 볼 때도 뒤 화면을 흐리게 깔지 않고 그대로 덮는다.
        let img = paint(&fake, &p, 12.0).0;
        assert_eq!((img.at(100, 100)[1..3].to_vec(), img.at(600, 100)[1..3].to_vec()), (vec![m, 0], vec![m, 255]));
        // 얼굴 영상으로 화면을 채우면 화면 영상처럼 그대로 그린다(지우지도 뒤집지도 않는다).
        let img = paint(&fake, &p, 17.0).0;
        assert_eq!((img.at(100, 100)[1..3].to_vec(), img.at(600, 100)[1..3].to_vec()), (vec![f, 0], vec![f, 255]));
    }

    #[test]
    fn 작은_화면을_여럿_띄운다() {
        use duocut_core::{Cam, Scene, Show, Window};
        let mut fake = Fake::new().file("s.mp4", 20.0, (640, 360), 1).file("f.mp4", 20.0, (320, 180), 0).file("m.mp4", 20.0, (320, 180), 0).file("c.mp4", 8.0, (320, 180), 0);
        fake.matte = true;
        let fake = Arc::new(fake);
        let mut p = Project::new(&fake.path("s.mp4"), Some(&fake.path("f.mp4")), 20.0, 20.0);
        p.clips = Some(vec![Clip { cams: vec![Cam { screen: true, ..Cam::new(fake.path("m.mp4"), 0.0, None) }, Cam::new(fake.path("c.mp4"), 0.0, None)], ..p.track().remove(0) }]);
        (p.settings.remove_background, p.settings.layout_transition) = (false, 1.0);
        let win = |src, place| Window { src, place: Some(place), ..Window::default() };
        let (s, f, m, c) = (fake.seed("s.mp4"), fake.seed("f.mp4"), fake.seed("m.mp4"), fake.seed("c.mp4"));
        // 얼굴은 오른쪽 아래, 둘째 모니터는 왼쪽 아래, 카메라는 왼쪽 위.
        p.apply_scene(&Scene { windows: vec![win(Some(1), Place::BottomLeft), win(Some(2), Place::TopLeft)], ..Scene::new("", Layout::Pip, None, None) }, 0.0, 4.0);
        let (img, boxes) = paint(&fake, &p, 2.0);
        assert_eq!((img.at(520, 280)[1], img.at(100, 280)[1], img.at(100, 60)[1], img.at(560, 60)[1]), (f, m, c, s));
        assert_eq!(boxes.iter().map(|b| (b.kind.as_str(), b.id.as_str())).collect::<Vec<_>>(), [("face", ""), ("window", "1"), ("window", "2")]);
        // 겹치면 뒤의 것이 위다. 배경 지우기와 좌우 반전은 카메라에만 건다(얼굴과 같다).
        let mut q = p.clone();
        for w in &mut q.proposals[0].windows { w.place = Some(Place::Center); }
        assert_eq!(paint(&fake, &q, 2.0).0.at(320, 180)[1], c);
        (q.settings.remove_background, q.settings.face_flip) = (true, true);
        q.proposals[0].windows[0].place = Some(Place::BottomLeft);
        let img = paint(&fake, &q, 2.0).0;
        assert_eq!((img.at(280, 180)[1], img.at(360, 180)[1..3].to_vec(), img.at(60, 280)[1..3].to_vec()), (s, vec![c, 0], vec![m, 0]), "카메라는 사람만 남아 뒤집히고, 모니터는 그대로다");
        // 소스들은 같고 자리만 다르면 창들이 저마다 움직인다.
        p.apply_scene(&Scene { windows: vec![win(Some(1), Place::TopLeft), win(Some(2), Place::TopLeft)], ..Scene::new("", Layout::Pip, None, None) }, 4.0, 6.0);
        let plan = Plan::new(&p, &*fake, None).unwrap();
        assert!(plan.shots[1].previous.is_some() && plan.shots[1].from.is_none());
        let y = |t: f64| paint(&fake, &p, t).1.iter().find(|b| b.id == "1").unwrap().y;
        assert!((y(4.5) - (y(3.9) + y(5.5)) / 2.0).abs() < 1e-6 && y(3.9) > y(5.5) + 0.3);
        // 창이 생기거나 없어지는 곳은 소스가 바뀌는 곳처럼 그림째로 넘어간다.
        p.apply_scene(&Scene { windows: vec![win(None, Place::TopLeft)], ..Scene::new("", Layout::FaceFull, None, None) }, 6.0, 8.0);
        let plan = Plan::new(&p, &*fake, None).unwrap();
        assert_eq!(plan.shots[2].from.as_ref().map(|x| (x.effect.as_str(), x.shot.panes.len())), Some(("cross", 2)));
        let mid = paint(&fake, &p, 6.5).0.at(100, 60);
        assert!((mid[1] as f64 - blend(c, s, 0.5)).abs() <= 1.5, "{mid:?}");
        // 얼굴이 가득이고 영상 자신이 작은 창이다.
        let (img, boxes) = paint(&fake, &p, 7.5);
        assert_eq!((img.at(100, 60)[..2].to_vec(), img.at(500, 300)[1], boxes[0].id.as_str()), (vec![time_code(7.5), s], f, "own"));
        // 그림이 끝난 소스의 창은 그리지 않는다. 다른 창은 제자리다.
        p.set_source(8.0, 20.0, Some(2), Show::Window, &Inset::default()).unwrap();
        p.set_source(8.0, 20.0, Some(1), Show::Window, &Inset::default()).unwrap();
        assert_eq!(paint(&fake, &p, 12.0).1.iter().map(|b| (b.id.clone(), b.x > 0.5, b.y > 0.5)).collect::<Vec<_>>(), [(String::new(), true, true), ("1".into(), true, false)]);
        // 창 하나를 cam으로 적은 예전 방식과 windows로 적은 것이 같은 그림이다.
        let one = |sc: Scene| { let mut q = p.clone(); q.proposals.clear(); q.apply_scene(&sc, 0.0, 20.0); paint(&fake, &q, 2.0).0.px };
        assert!(one(Scene { place: Some(Place::TopLeft), scale: Some(0.3), ..Scene::new("", Layout::Pip, None, Some(1)) }) == one(Scene { windows: vec![Window { scale: Some(0.3), ..win(Some(1), Place::TopLeft) }], ..Scene::new("", Layout::ScreenOnly, None, None) }));
    }

    #[test]
    fn 배경을_지울_수_있으면_사람만_얹는다() {
        let mut fake = Fake::new().file("s.mp4", 20.0, (640, 360), 1).file("f.mp4", 20.0, (320, 180), 0);
        fake.matte = true;
        let fake = Arc::new(fake);
        let mut p = Project::new(&fake.path("s.mp4"), Some(&fake.path("f.mp4")), 20.0, 20.0);
        let (img, boxes) = paint(&fake, &p, 1.0);
        let b = &boxes[0];
        assert!((b.y - (1.0 - 0.18)).abs() < 1e-6 && (b.x - (1.0 - 0.01 - 0.18)).abs() < 1e-6, "바닥에 붙는다: {b:?}");
        let (cx, cy) = ((b.x * 640.0) as usize, (b.y * 360.0) as usize);
        assert_eq!(img.at(cx - 40, cy)[1], fake.seed("f.mp4"), "사람(왼쪽 절반)은 보인다");
        assert_eq!(img.at(cx + 60, cy)[1], fake.seed("s.mp4"), "배경(오른쪽 절반)은 지워진다");
        // 얼굴 크게: 뒤 화면은 흐리고 어둡게.
        p.proposals = vec![Proposal { layout: Some(Layout::FaceFull), ..Proposal::manual(Kind::Layout, 0.0, 20.0) }];
        let (img, _) = paint(&fake, &p, 1.0);
        assert_eq!(img.at(100, 100)[1], fake.seed("f.mp4"));
        let back = img.at(600, 100);
        assert!(back[2] < 230 && back[2] > 100, "어두워진 화면: {back:?}");
        // 끄면 네모 그대로.
        p.settings.remove_background = false;
        assert_eq!(paint(&fake, &p, 1.0).0.at(600, 100)[1], fake.seed("f.mp4"));
    }

    /// 따뜻한 색의 숫자는 공개된 식에서만 나온 것이다. 그 식을 처음부터 다시 셈한다.
    #[test]
    fn 따뜻한_색은_공개된_식에서_나온다() {
        type M = [[f64; 3]; 3];
        fn times(a: M, b: M) -> M { std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum())) }
        fn apply(a: M, v: [f64; 3]) -> [f64; 3] { a.map(|r| (0..3).map(|k| r[k] * v[k]).sum()) }
        fn inverse(m: M) -> M {
            let c = |i: usize, j: usize| { let (a, b, c, d) = ((i + 1) % 3, (i + 2) % 3, (j + 1) % 3, (j + 2) % 3); m[a][c] * m[b][d] - m[a][d] * m[b][c] };
            let det: f64 = (0..3).map(|j| m[0][j] * c(0, j)).sum();
            std::array::from_fn(|i| std::array::from_fn(|j| c(j, i) / det))
        }
        /// 흑체의 흰색(XYZ, 밝기 1). Krystek의 식은 CIE 1960 (u, v)를 준다.
        fn white(t: f64) -> [f64; 3] {
            let u = (0.860117757 + 1.54118254e-4 * t + 1.28641212e-7 * t * t) / (1.0 + 8.42420235e-4 * t + 7.08145163e-7 * t * t);
            let v = (0.317398726 + 4.22806245e-5 * t + 4.20481691e-8 * t * t) / (1.0 - 2.89741816e-5 * t + 1.61456053e-7 * t * t);
            let (x, y) = (3.0 * u / (2.0 * u - 8.0 * v + 4.0), 2.0 * v / (2.0 * u - 8.0 * v + 4.0));
            [x / y, 1.0, (1.0 - x - y) / y]
        }
        let srgb: M = [[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]];   // IEC 61966-2-1
        let cone: M = [[0.8951, 0.2664, -0.1614], [-0.7502, 1.7135, 0.0367], [0.0389, -0.0685, 1.0296]];   // 브래드퍼드
        let (from, to) = (apply(cone, white(6500.0)), apply(cone, white(4600.0)));
        let gain: M = std::array::from_fn(|i| std::array::from_fn(|j| if i == j { to[i] / from[i] } else { 0.0 }));
        let m = times(inverse(srgb), times(inverse(cone), times(gain, times(cone, srgb))));
        for (i, j) in (0..9).map(|k| (k / 3, k % 3)) { assert!((m[i][j] - WARM[i][j] as f64).abs() < 1e-4, "{i}{j}: {} {}", m[i][j], WARM[i][j]); }
    }

    #[test]
    fn 효과와_전환() {
        let (fake, mut p) = setup();
        p.face_path = None;
        let fx = |e, a, b| Proposal { effect: Some(e), ..Proposal::manual(Kind::Effect, a, b) };
        p.proposals = vec![fx(Effect::Mono, 0.0, 4.0), fx(Effect::Zoom, 6.0, 10.0), fx(Effect::Warm, 12.0, 14.0), fx(Effect::Vivid, 14.0, 16.0), fx(Effect::Blur, 16.0, 18.0)];
        let mono = paint(&fake, &p, 2.0).0.at(10, 10);
        assert!(mono[0] == mono[1] && mono[1] == mono[2], "흑백: {mono:?}");
        // 빛의 양으로 셈한 밝기(BT.709)다: 파일의 2초는 (20, 초록 = 파일 번호, 0).
        let lin = |v: f64| { let c = v / 255.0; if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } };
        let y = 0.2126 * lin(time_code(2.0) as f64) + 0.7152 * lin(fake.seed("s.mp4") as f64);
        let want = (if y <= 0.0031308 { y * 12.92 } else { 1.055 * y.powf(1.0 / 2.4) - 0.055 }) * 255.0;
        assert!((mono[0] as f64 - want).abs() < 1.0, "{mono:?} {want}");
        // 효과가 걸리는 처음에는 조금만 섞인다.
        let start = paint(&fake, &p, 0.05).0.at(10, 10);
        assert!(start[0] != start[1]);
        // 확대: 가운데의 색 경계(왼쪽 0, 오른쪽 255)는 그대로고, 가장자리는 안쪽 그림이 온다.
        let z = paint(&fake, &p, 8.0).0;
        assert_eq!((z.at(300, 180)[2], z.at(340, 180)[2]), (0, 255));
        let warm = paint(&fake, &p, 13.0).0.at(400, 10);
        assert!(warm[2] < 225 && warm[2] > 200, "파랑이 줄어든다: {warm:?}");
        let vivid = paint(&fake, &p, 15.0).0.at(400, 10);
        assert_eq!(vivid[2], 255);
        let blur = paint(&fake, &p, 17.0).0;
        assert!(blur.at(320, 180)[2] > 60 && blur.at(320, 180)[2] < 200, "경계가 흐려진다");
        // 자른 곳 앞뒤로 어두워지는 전환.
        p.proposals = vec![Proposal::manual(Kind::Cut, 5.0, 6.0)];
        p.settings.cut_style = "fade".into();
        let g = fake.seed("s.mp4");
        assert_eq!(paint(&fake, &p, 2.0).0.at(10, 10)[1], g);
        assert!(paint(&fake, &p, 4.95).0.at(10, 10)[1] < g / 2, "자르기 직전");
        assert!(paint(&fake, &p, 5.02).0.at(10, 10)[1] < g / 2, "자른 직후");
        assert_eq!(paint(&fake, &p, 0.0).0.at(10, 10)[1], g, "맨 처음은 그대로");
        // 컷마다 살짝 확대: 둘째 조각만.
        p.settings.cut_style = "punch".into();
        let (a, b) = (paint(&fake, &p, 2.0).0, paint(&fake, &p, 7.0).0);
        assert_eq!((a.at(319, 5)[2], a.at(321, 5)[2]), (0, 255));
        assert_eq!((b.at(310, 5)[2], b.at(330, 5)[2]), (0, 255));
        assert!(b.at(319, 5)[2] > 0 || b.at(320, 5)[2] < 255, "키운 그림은 경계가 부드럽다");
        assert_eq!(b.at(5, 5)[1], g);
    }

    #[test]
    fn 그림과_글자를_얹는다() {
        let (_, mut p) = setup();
        p.face_path = None;
        let pic = std::env::temp_dir().join(format!("duocut-paint-{}.png", std::process::id()));
        std::fs::write(&pic, Img::solid(40, 20, [255, 0, 255, 255]).png().unwrap()).unwrap();
        let fake = Arc::new(Fake::new().file("s.mp4", 20.0, (640, 360), 1).file("o.mp4", 3.0, (160, 90), 0));
        p.screen_path = fake.path("s.mp4");
        let img = |path: String, a, b| Proposal { path: Some(path), ..Proposal::manual(Kind::Image, a, b) };
        p.proposals = vec![
            img(pic.to_string_lossy().into(), 0.0, 5.0),
            Proposal { x: Some(0.25), y: Some(0.5), scale: Some(0.5), trim: Some(1.0), ..img(fake.path("o.mp4"), 4.0, 10.0) },
            img("/없는/그림.png".into(), 0.0, 5.0),
            Proposal { text: Some("제목".into()), ..Proposal::manual(Kind::Text, 0.0, 5.0) },
            Proposal { text: Some("첫 자막".into()), ..Proposal::manual(Kind::Caption, 0.0, 5.0) },
            Proposal { text: Some("둘째 자막".into()), ..Proposal::manual(Kind::Caption, 0.0, 5.0) },
            Proposal { text: Some("위 자막".into()), place: Some(Place::Top), ..Proposal::manual(Kind::Caption, 0.0, 5.0) },
            Proposal { text: Some("끈 자막".into()), x: Some(0.2), y: Some(0.3), ..Proposal::manual(Kind::Caption, 0.0, 5.0) },
            Proposal { text: Some("".into()), ..Proposal::manual(Kind::Caption, 0.0, 5.0) },
            Proposal { text: Some("세로만 정한 자막".into()), y: Some(0.5), ..Proposal::manual(Kind::Caption, 0.0, 5.0) },
        ];
        let (out, boxes) = paint(&fake, &p, 2.0);
        let _ = std::fs::remove_file(&pic);
        let by = |kind: &str| -> Vec<&Mark> { boxes.iter().filter(|b| b.kind == kind).collect() };
        // 그림: 오른쪽 위, 높이 15%.
        let i = by("image");
        assert_eq!(i.len(), 1, "없는 그림과 아직 시작하지 않은 영상 레이어는 빠진다");
        assert!((i[0].h - 0.15).abs() < 0.002 && i[0].x > 0.8 && i[0].y < 0.2, "{:?}", i[0]);
        assert_eq!(out.at((i[0].x * 640.0) as usize, (i[0].y * 360.0) as usize), [255, 0, 255, 255]);
        if crate::soft::text::Fonts::system().ready() {
            // 제목은 가운데.
            let t = by("text");
            assert!((t[0].x - 0.5).abs() < 0.01 && (t[0].y - 0.5).abs() < 0.01, "{:?}", t[0]);
            // 자막: 아래 둘은 위로 쌓이고, 위 자막은 위에, 끈 자막은 그 자리에.
            let c = by("caption");
            assert_eq!(c.len(), 5);
            assert!(c[0].y > 0.8 && c[1].y < c[0].y - c[0].h * 0.9, "{:?} {:?}", c[0], c[1]);
            assert!(c[2].y < 0.2);
            assert!((c[3].x - 0.2).abs() < 0.01 && (c[3].y - 0.3).abs() < 0.01);
            assert!((c[4].x - 0.5).abs() < 0.01 && (c[4].y - 0.5).abs() < 0.01, "가로는 가운데, 세로는 정한 곳: {:?}", c[4]);
        }
        // 영상 레이어: 4초에 시작해 파일의 1초부터(앞을 건너뜀) 보여 준다. 파일이 끝나면(6초) 사라진다.
        let (out, boxes) = paint(&fake, &p, 5.0);
        let m: Vec<&Mark> = boxes.iter().filter(|b| b.kind == "image").collect();
        assert!((m[0].x - 0.25).abs() < 0.01 && (m[0].h - 0.5).abs() < 0.01);
        assert_eq!(out.at(140, 180)[..2], [time_code(2.0), fake.seed("o.mp4")]);
        assert!(paint(&fake, &p, 6.5).1.is_empty());
    }

    /// 화면보다 큰 그림은 끄는 대로 다른 데가 보여야 한다. 한쪽 끝에 붙어 버리면 나머지를 볼 길이 없다.
    #[test]
    fn 화면보다_큰_그림도_움직인다() {
        let (fake, mut p) = setup();
        p.face_path = None;
        // 위 절반은 빨강, 아래 절반은 하양.
        let mut pic = Img::solid(640, 720, [255, 255, 255, 255]);
        for px in pic.px[..640 * 360 * 4].chunks_exact_mut(4) { px.copy_from_slice(&[255, 0, 0, 255]); }
        let file = fake.path("큰 그림.png");
        std::fs::write(&file, pic.png().unwrap()).unwrap();
        let mut at = |x: Option<f64>, y: Option<f64>| {
            p.proposals = vec![Proposal { path: Some(file.clone()), x, y, scale: Some(2.0), place: Some(Place::Center), ..Proposal::manual(Kind::Image, 0.0, 10.0) }];
            let (img, boxes) = paint(&fake, &p, 5.0);
            ([10, 170, 190, 350].map(|y| img.at(320, y)[1] > 128), boxes[0].x, boxes[0].y)
        };
        let near = |a: f64, b: f64| (a - b).abs() < 0.002;
        // 그림의 가운데(색이 바뀌는 곳)가 놓은 자리로 온다.
        let (white, _, y) = at(None, None);
        assert!(white == [false, false, true, true] && near(y, 0.5), "{white:?} {y}");
        let (white, _, y) = at(None, Some(0.4));
        assert!(white == [false, true, true, true] && near(y, 0.4), "{white:?} {y}");
        let (white, _, y) = at(Some(0.5), Some(0.6));
        assert!(white == [false, false, false, true] && near(y, 0.6), "{white:?} {y}");
        // 끝까지 끌면 그림의 끝이 화면의 끝에 닿은 데서 멈춘다. 너비는 화면과 같아서 옆으로는 움직이지 않는다.
        assert_eq!((at(Some(0.2), Some(-1.0)), at(Some(0.8), Some(2.0))), (([true; 4], 0.5, 0.0), ([false; 4], 0.5, 1.0)));
    }

    #[test]
    fn 나타나고_사라지는_시간을_정할_수_있다() {
        let fake = Arc::new(Fake::new().file("s.mp4", 20.0, (640, 360), 1).file("o.mp4", 3.0, (640, 360), 0));
        let mut p = Project::new(&fake.path("s.mp4"), None, 20.0, 0.0);
        p.proposals = vec![Proposal { path: Some(fake.path("o.mp4")), scale: Some(1.0), place: Some(Place::Center), ..Proposal::manual(Kind::Image, 4.0, 6.0) }];
        let (under, over) = (fake.seed("s.mp4"), fake.seed("o.mp4"));
        let at = |p: &Project, t: f64| paint(&fake, p, t).0.at(320, 180)[1];
        assert_eq!((at(&p, 3.9), at(&p, 4.0), at(&p, 5.0)), (under, under, over), "그대로 두면 서서히 나타난다");
        p.proposals[0].fade = Some(0.0);
        assert_eq!((at(&p, 3.99), at(&p, 4.0), at(&p, 5.97), at(&p, 6.0)), (under, over, over, under), "0이면 바로 나타나고 바로 사라진다");
        p.proposals[0].fade = Some(1.0);
        assert!(at(&p, 4.3) != under && at(&p, 4.3) != over && at(&p, 5.0) == over);
    }

    #[test]
    fn 세로_영상과_빈_화면과_인트로() {
        let fake = Arc::new(Fake::new().file("tall.mp4", 10.0, (180, 320), 0).file("intro.mp4", 2.0, (640, 360), 0));
        let mut p = Project::new("project-1", None, 8.0, 0.0);
        p.canvas = Some(vec![640, 360]);
        p.clips = Some(vec![
            Clip { id: "1".into(), path: "/x/DuoCutRust/blank/빈 화면 14213D.mp4".into(), face: None, start: 0.0, end: 4.0, offset: None, volume: None, voice: None, cams: vec![] },
            Clip { id: "2".into(), path: fake.path("tall.mp4"), face: None, start: 0.0, end: 4.0, offset: None, volume: None, voice: None, cams: vec![] },
        ]);
        p.settings.intro_path = Some(fake.path("intro.mp4"));
        p.settings.cut_style = "fade".into();
        p.proposals = vec![Proposal { text: Some("자막".into()), ..Proposal::manual(Kind::Caption, 0.0, 8.0) }];
        let plan = Plan::new(&p, &*fake, None).unwrap();
        let mut painter = Painter::new(fake.clone());
        // 인트로에는 자막을 얹지 않는다. 어두워지는 전환도 없다.
        let (img, boxes) = painter.frame(&plan, 1.95).unwrap();
        assert!(boxes.is_empty());
        assert_eq!(img.at(10, 10)[..2], [time_code(1.95), fake.seed("intro.mp4")]);
        // 빈 화면은 색을 그대로 칠한다.
        let (img, _) = painter.frame(&plan, 3.0).unwrap();
        assert_eq!(img.at(10, 10), [0x14, 0x21, 0x3D, 255]);
        // 세로 영상: 가운데에 전체가 보이고, 양옆은 흐리고 어두운 같은 그림.
        let (img, _) = painter.frame(&plan, 8.0).unwrap();
        let g = fake.seed("tall.mp4");
        assert_eq!(img.at(320 - 50, 100)[..2], [time_code(2.0), g]);
        let side = img.at(20, 100);
        assert!(side[1] < g && side[1] > g / 3, "{side:?}");
        // 쓰지 않게 된 파일은 닫는다.
        assert_eq!(painter.videos.len(), 2);
        p.settings.intro_path = None;
        painter.keep(&Plan::new(&p, &*fake, None).unwrap());
        assert_eq!(painter.videos.len(), 1);
        assert_eq!(pip_box(&Settings::default(), &Inset::default(), 16.0 / 9.0, 16.0 / 9.0, true).3, 0.36);
    }

    #[test]
    fn 레이어가_많아도_여는_파일은_늘지_않는다() {
        let fake = Arc::new(Fake::new().file("s.mp4", 40.0, (640, 360), 0).file("m.mp4", 40.0, (640, 360), 0));
        let mut p = Project::new(&fake.path("s.mp4"), None, 40.0, 0.0);
        p.proposals = (0..30).map(|i| Proposal { path: Some(fake.path("m.mp4")), scale: Some(1.0), place: Some(Place::Center), ..Proposal::manual(Kind::Image, i as f64, i as f64 + 1.0) }).collect();
        let (plan, mut painter) = (Plan::new(&p, &*fake, None).unwrap(), Painter::new(fake.clone()));
        // 앞뒤로 오가도 레이어마다 제 장면이 나온다. 레이어는 저마다 파일의 처음부터 시작한다.
        for i in (0..30).chain([3, 17, 0]) {
            let (img, boxes) = painter.frame(&plan, i as f64 + 0.5).unwrap();
            assert_eq!((img.at(320, 180)[..2].to_vec(), boxes.len()), (vec![time_code(0.5), fake.seed("m.mp4")], 1), "{i}");
            assert!(painter.videos.len() <= 22, "{}", painter.videos.len());
        }
    }
}
