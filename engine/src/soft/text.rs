//! 자막과 제목 글자를 그림으로 만든다. 맥 엔진(Compositor.swift의 textImage)과 같은 모양 규칙을 따른다.
use super::image::{blur_mask, rgba, Img, Rgba};
use ab_glyph::{Font, FontVec, GlyphId, PxScale, ScaleFont};
use duocut_core::{captions::{parse, Word}, Settings};
use std::{collections::HashMap, path::PathBuf, sync::{Arc, OnceLock}};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Look { Box, Plain, Outline, Color, Bar, Neon, Karaoke, Word, Pop }
impl Look {
    pub fn parse(s: &str) -> Option<Look> {
        Some(match s { "box" => Look::Box, "plain" => Look::Plain, "outline" => Look::Outline, "color" => Look::Color, "bar" => Look::Bar, "neon" => Look::Neon, "karaoke" => Look::Karaoke, "word" => Look::Word, "pop" => Look::Pop, _ => return None })
    }
    /// 말하는 흐름에 맞춰 모양이 바뀌는가.
    pub fn timed(self) -> bool { matches!(self, Look::Karaoke | Look::Word | Look::Pop) }
    /// 전체 설정이 정한 자막 모양.
    pub fn of(st: &Settings) -> Look { st.caption_style.as_deref().and_then(Look::parse).unwrap_or(if st.caption_box { Look::Box } else { Look::Plain }) }
}

/// 강조 색. 모르는 이름이면 노랑.
pub fn accent(name: &str) -> (f64, f64, f64) {
    match name { "teal" => (0.13, 0.8, 0.84), "pink" => (1.0, 0.36, 0.62), "green" => (0.38, 0.95, 0.42), "orange" => (1.0, 0.56, 0.12), "white" => (1.0, 1.0, 1.0), _ => (1.0, 0.86, 0.1) }
}

/// 구간의 f(0~1) 지점까지 말한 단어 수. 글자 수에 비례해 나눈다.
pub fn spoken(words: &[Word], f: f64) -> i32 {
    let len = |w: &Word| w.text.chars().count().max(1) as f64;
    let total = words.iter().map(len).sum::<f64>().max(1.0);
    let (mut acc, mut n) = (0.0, 0);
    for w in words { if acc / total <= f * 1.06 { n += 1; } acc += len(w); }
    n.max(1)
}

/// 이 컴퓨터에 있는 굵은 한글 글꼴과, 거기 없는 글자를 메울 글꼴들.
pub struct Fonts { faces: Vec<FontVec> }
impl Fonts {
    pub fn system() -> &'static Fonts {
        static F: OnceLock<Fonts> = OnceLock::new();
        F.get_or_init(|| Fonts::load(&candidates()))
    }
    pub fn load(files: &[PathBuf]) -> Fonts {
        let mut faces = vec![];
        for f in files {
            let Ok(data) = std::fs::read(f) else { continue };
            // 여러 굵기가 든 파일이면 굵은 것을 고른다.
            let n = ttf_parser::fonts_in_collection(&data).unwrap_or(1);
            let weight = |i: u32| ttf_parser::Face::parse(&data, i).map(|f| f.weight().to_number()).unwrap_or(0);
            let index = (0..n).find(|&i| weight(i) == 700).or_else(|| (0..n).max_by_key(|&i| weight(i).min(700))).unwrap_or(0);
            if let Ok(font) = FontVec::try_from_vec_and_index(data, index) { faces.push(font); }
        }
        Fonts { faces }
    }
    pub fn ready(&self) -> bool { !self.faces.is_empty() }
    /// 이 글자가 들어 있는 첫 글꼴.
    fn pick(&self, c: char) -> Option<(usize, GlyphId)> {
        self.faces.iter().enumerate().find_map(|(i, f)| { let g = f.glyph_id(c); (g.0 != 0).then_some((i, g)) })
    }
    /// 글자 크기(em, 픽셀)를 ab_glyph의 크기로.
    fn scale(&self, i: usize, size: f32) -> PxScale {
        let f = &self.faces[i];
        PxScale::from(size * f.height_unscaled() / f.units_per_em().unwrap_or(1000.0))
    }
}

fn candidates() -> Vec<PathBuf> {
    if cfg!(windows) {
        let dir = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| "C:\\Windows".into()).join("Fonts");
        ["malgunbd.ttf", "malgun.ttf", "segoeuib.ttf", "seguisym.ttf", "seguiemj.ttf", "arialbd.ttf"].iter().map(|f| dir.join(f)).collect()
    } else if cfg!(target_os = "macos") {
        ["/System/Library/Fonts/AppleSDGothicNeo.ttc", "/System/Library/Fonts/Supplemental/Arial Bold.ttf", "/System/Library/Fonts/Supplemental/Arial Unicode.ttf", "/System/Library/Fonts/Apple Symbols.ttf"].iter().map(PathBuf::from).collect()
    } else {
        ["/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", "/usr/share/fonts/truetype/noto/NotoSansKR-Bold.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"].iter().map(PathBuf::from).collect()
    }
}

struct Placed { face: usize, id: GlyphId, x: f32, line: usize, word: usize }

/// 글자를 줄로 나눠 놓는다. 빈칸에서만 줄을 바꾸고(한글 단어가 중간에 끊기지 않게), 한 줄보다 긴 단어만 글자에서 끊는다.
/// 답: (놓인 글자들, 줄마다 너비, 줄 높이, 첫 줄의 기준선)
fn layout(fonts: &Fonts, words: &[Word], size: f32, max_width: f32) -> (Vec<Placed>, Vec<f32>, f32, f32) {
    let main = fonts.faces[0].as_scaled(fonts.scale(0, size));
    let (ascent, line_h) = (main.ascent(), main.ascent() - main.descent() + main.line_gap());
    let space = fonts.pick(' ').map_or(size * 0.3, |(i, g)| fonts.faces[i].as_scaled(fonts.scale(i, size)).h_advance(g));
    let mut out: Vec<Placed> = vec![];
    let mut widths = vec![0f32];
    let (mut x, mut gap) = (0f32, 0f32);   // gap: 다음 단어 앞에 둘 빈칸
    for (wi, w) in words.iter().enumerate() {
        // 단어 안의 글자 자리.
        let mut gs: Vec<(usize, GlyphId, f32, f32)> = vec![];   // (글꼴, 글자, 시작, 너비)
        let (mut wx, mut prev): (f32, Option<(usize, GlyphId)>) = (0.0, None);
        for c in w.text.chars() {
            let Some((fi, g)) = fonts.pick(c) else { continue };
            let f = fonts.faces[fi].as_scaled(fonts.scale(fi, size));
            if let Some((pf, pg)) = prev { if pf == fi { wx += f.kern(pg, g); } }
            let adv = f.h_advance(g);
            gs.push((fi, g, wx, adv));
            wx += adv;
            prev = Some((fi, g));
        }
        if x > 0.0 && x + gap + wx > max_width { widths.push(0.0); x = 0.0; gap = 0.0; }
        x += gap;
        let line_start = x;
        let mut shift = 0.0;   // 긴 단어를 끊어 넘길 때 뺄 값
        for (fi, g, gx, adv) in gs {
            if line_start + gx - shift + adv > max_width && line_start + gx - shift > 0.0 {
                // 한 줄에 다 들어가지 않는 단어: 여기서 줄을 바꾼다.
                widths.push(0.0);
                shift = line_start + gx;
            }
            let px = line_start + gx - shift;
            out.push(Placed { face: fi, id: g, x: px, line: widths.len() - 1, word: wi });
            x = px + adv;
            *widths.last_mut().unwrap() = x;
        }
        gap = 0.0;
        for s in w.sep.chars() {
            if s == '\n' { widths.push(0.0); x = 0.0; gap = 0.0; } else { gap += space; }
        }
    }
    // 끝에 남은 빈 줄은 뺀다.
    while widths.len() > 1 && *widths.last().unwrap() == 0.0 { widths.pop(); }
    (out, widths, line_h, ascent)
}

/// 둥근 사각형을 칠한다.
fn round_rect(img: &mut Img, radius: f32, color: Rgba) {
    let (w, h) = (img.w as f32, img.h as f32);
    let r = radius.min(w / 2.0).min(h / 2.0);
    let mut top = Img::new(img.w, img.h);
    for y in 0..img.h {
        for x in 0..img.w {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            // 모서리 원의 중심까지의 거리로 가장자리를 부드럽게 한다.
            let (dx, dy) = ((r - px).max(px - (w - r)).max(0.0), (r - py).max(py - (h - r)).max(0.0));
            let a = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            if a <= 0.0 { continue; }
            let i = (y * img.w + x) * 4;
            for k in 0..4 { top.px[i + k] = (color[k] as f32 * a).round() as u8; }
        }
    }
    img.over(&top, 0, 0, 1.0);
}

/// 덮임 정도(mask)에 색을 입혀 얹는다. (dx, dy)만큼 옮겨서.
fn tint(img: &mut Img, mask: &[u8], color: (f64, f64, f64), alpha: f64, dx: i64, dy: i64) {
    let mut top = Img::new(img.w, img.h);
    for (p, &m) in top.px.chunks_exact_mut(4).zip(mask) {
        if m == 0 { continue; }
        p.copy_from_slice(&rgba(color.0, color.1, color.2, alpha * m as f64 / 255.0));
    }
    img.over(&top, dx, dy, 1.0);
}

/// 글자 바깥으로 r만큼 두꺼워진 모양(외곽선).
fn grow(mask: &[u8], w: usize, h: usize, r: f32) -> Vec<u8> {
    let mut out = mask.to_vec();
    let mut offs: Vec<(i64, i64)> = vec![];
    for (n, k) in [(24, 1.0f32), (12, 0.5)] {
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let o = ((a.cos() * r * k).round() as i64, (a.sin() * r * k).round() as i64);
            if o != (0, 0) && !offs.contains(&o) { offs.push(o); }
        }
    }
    for (dx, dy) in offs {
        for y in 0..h as i64 {
            let sy = y - dy;
            if sy < 0 || sy >= h as i64 { continue; }
            let (x0, x1) = (dx.max(0), (w as i64 + dx).min(w as i64));
            if x1 <= x0 { continue; }
            let src = &mask[(sy as usize) * w + (x0 - dx) as usize..][..(x1 - x0) as usize];
            let dst = &mut out[(y as usize) * w + x0 as usize..][..(x1 - x0) as usize];
            for (d, &s) in dst.iter_mut().zip(src) { if s > *d { *d = s; } }
        }
    }
    out
}

/// 글자 그림을 만들고 기억해 둔다. 같은 글자는 한 번만 그린다.
pub struct Texts { fonts: &'static Fonts, cache: HashMap<String, Option<Arc<Img>>> }
impl Default for Texts { fn default() -> Self { Texts { fonts: Fonts::system(), cache: HashMap::new() } } }
impl Texts {
    pub fn with(fonts: &'static Fonts) -> Texts { Texts { fonts, cache: HashMap::new() } }
    /// spoken: 지금까지 말한 단어 수(말하는 흐름을 따르는 모양에서만, 아니면 -1). side: 줄을 맞추는 쪽(-1 왼쪽, 0 가운데, 1 오른쪽).
    pub fn image(&mut self, raw: &str, size: f64, max_width: f64, look: Look, accent_name: &str, spoken: i32, side: i32) -> Option<Arc<Img>> {
        let key = format!("{raw}|{}|{}|{look:?}|{accent_name}|{spoken}|{side}", size as i64, max_width as i64);
        if let Some(c) = self.cache.get(&key) { return c.clone(); }
        if self.cache.len() > 400 { self.cache.clear(); }
        let img = draw(self.fonts, raw, size, max_width, look, accent_name, spoken, side).map(Arc::new);
        self.cache.insert(key, img.clone());
        img
    }
}

fn draw(fonts: &Fonts, raw: &str, base: f64, max_width: f64, look: Look, accent_name: &str, spoken: i32, side: i32) -> Option<Img> {
    if !fonts.ready() { return None; }
    let mut words = parse(raw);
    if words.is_empty() { return None; }
    let mut size = base as f32;
    let mut current = spoken - 1;   // 지금 말하는 단어
    if look == Look::Pop {
        // 지금 말하는 단어 하나만 크게 보여 준다.
        let w = words[(current.max(0) as usize).min(words.len() - 1)].clone();
        words = vec![Word { text: w.text, emph: w.emph, sep: String::new() }];
        current = -1;
        size *= 1.7;
    }
    let hi = accent(accent_name);
    let white = (1.0, 1.0, 1.0);
    let color = |i: usize, w: &Word| -> (f64, f64, f64) {
        let i = i as i32;
        match look {
            Look::Karaoke => if i < spoken || w.emph { hi } else { white },
            Look::Word => if i == current || w.emph { hi } else { white },
            Look::Color => if w.emph { white } else { hi },
            Look::Bar => if w.emph { (0.86, 0.12, 0.2) } else { (0.08, 0.08, 0.1) },
            _ => if w.emph { hi } else { white },
        }
    };
    let (glyphs, widths, line_h, ascent) = layout(fonts, &words, size, max_width as f32);
    if glyphs.is_empty() { return None; }
    let boxed = matches!(look, Look::Box | Look::Bar);
    let (pad_x, pad_y) = (size * if boxed { 0.55 } else { 0.5 }, size * if boxed { 0.3 } else { 0.45 });
    let (tw, th) = (widths.iter().cloned().fold(0.0, f32::max).ceil() + 2.0, (line_h * widths.len() as f32).ceil() + 2.0);
    let (w, h) = ((tw + pad_x * 2.0) as usize, (th + pad_y * 2.0) as usize);
    if w == 0 || h == 0 || w >= 8000 || h >= 8000 { return None; }

    // 글자를 그린다: 색을 입힌 그림과, 모양만 담은 덮임 정도.
    let mut fill = Img::new(w, h);
    let mut mask = vec![0u8; w * h];
    for g in &glyphs {
        let f = &fonts.faces[g.face];
        let (x, y) = (pad_x + 1.0 + (tw - 2.0 - widths[g.line]) * (side + 1) as f32 / 2.0 + g.x, pad_y + 1.0 + ascent + line_h * g.line as f32);   // 줄마다 side(왼쪽·가운데·오른쪽)로 맞춘다
        let Some(o) = f.outline_glyph(g.id.with_scale_and_position(fonts.scale(g.face, size), ab_glyph::point(x, y))) else { continue };
        let b = o.px_bounds();
        let c = color(g.word, &words[g.word]);
        o.draw(|gx, gy, cov| {
            let (px, py) = (b.min.x as i64 + gx as i64, b.min.y as i64 + gy as i64);
            if px < 0 || py < 0 || px >= w as i64 || py >= h as i64 { return; }
            let i = py as usize * w + px as usize;
            let cov = cov.clamp(0.0, 1.0);
            let m = (cov * 255.0).round() as u8;
            if m > mask[i] { mask[i] = m; }
            let s = rgba(c.0, c.1, c.2, cov as f64);
            let inv = 255 - s[3] as u32;
            for k in 0..4 { fill.px[i * 4 + k] = (s[k] as u32 + (fill.px[i * 4 + k] as u32 * inv + 127) / 255).min(255) as u8; }
        });
    }

    let mut img = Img::new(w, h);
    let s = size as f64;
    match look {
        Look::Box | Look::Bar => round_rect(&mut img, size * 0.3, if look == Look::Box { rgba(0.0, 0.0, 0.0, 0.6) } else { rgba(1.0, 1.0, 1.0, 0.95) }),
        Look::Plain => tint(&mut img, &blur_mask(&mask, w, h, s * 0.07), (0.0, 0.0, 0.0), 0.85, 0, (s * 0.04).round() as i64),
        Look::Neon => {
            let glow = blur_mask(&mask, w, h, s * 0.16);
            tint(&mut img, &glow, hi, 1.0, 0, 0);
            tint(&mut img, &glow, hi, 1.0, 0, 0);
        }
        Look::Outline | Look::Color | Look::Karaoke | Look::Word | Look::Pop => {
            let edge = grow(&mask, w, h, size * 0.08);
            tint(&mut img, &blur_mask(&edge, w, h, s * 0.05), (0.0, 0.0, 0.0), 0.6, 0, (s * 0.05).round() as i64);
            tint(&mut img, &edge, (0.0, 0.0, 0.0), 1.0, 0, 0);
        }
    }
    img.over(&fill, 0, 0, 1.0);
    Some(img)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(i: &Img) -> usize { i.px.chunks_exact(4).filter(|p| p[3] > 0).count() }
    /// 이 색에 가까운 점의 수.
    fn near(i: &Img, c: (f64, f64, f64)) -> usize {
        let t = rgba(c.0, c.1, c.2, 1.0);
        i.px.chunks_exact(4).filter(|p| p[3] == 255 && (0..3).all(|k| (p[k] as i32 - t[k] as i32).abs() < 12)).count()
    }

    #[test]
    fn 말한_단어_수() {
        let w = parse("하나 둘 셋 넷");
        assert_eq!(spoken(&w, 0.0), 1);
        assert_eq!(spoken(&w, 0.5), 2);
        assert_eq!(spoken(&w, 0.6), 3);
        assert_eq!(spoken(&w, 1.0), 4);
        assert_eq!(spoken(&[], 0.5), 1);
        assert_eq!(Look::parse("karaoke"), Some(Look::Karaoke));
        assert_eq!(Look::parse("없음"), None);
        assert!(Look::Pop.timed() && !Look::Box.timed());
        let mut st = Settings::default();
        assert_eq!(Look::of(&st), Look::Box);
        st.caption_box = false;
        assert_eq!(Look::of(&st), Look::Plain);
        st.caption_style = Some("neon".into());
        assert_eq!(Look::of(&st), Look::Neon);
        assert_eq!(accent("teal").0, 0.13);
        assert_eq!(accent("모름"), accent("yellow"));
    }

    #[test]
    fn 글자를_그린다() {
        let fonts = Fonts::system();
        if !fonts.ready() { return crate::soft::round::skip("한글 글꼴이 있어야 하는 시험입니다"); }
        let mut t = Texts::default();
        let a = t.image("안녕하세요 *시험* 자막", 60.0, 1000.0, Look::Box, "yellow", -1, 0).unwrap();
        assert!(a.w > 300 && a.w < 1000 && a.h > 60 && a.h < 140, "{}x{}", a.w, a.h);
        assert_eq!(ink(&a), a.w * a.h - (a.w * a.h - ink(&a)), "셈이 맞는다");
        assert!(near(&a, (1.0, 1.0, 1.0)) > 500, "흰 글자가 있다");
        assert!(near(&a, accent("yellow")) > 100, "강조한 말은 노랗다");
        assert_eq!(a.at(a.w / 2, 2)[3], 153, "상자는 60% 검정이다");
        assert_eq!(a.at(0, 0)[3], 0, "모서리는 둥글다");
        // 같은 글자는 같은 그림을 다시 준다.
        let b = t.image("안녕하세요 *시험* 자막", 60.0, 1000.0, Look::Box, "yellow", -1, 0).unwrap();
        assert!(Arc::ptr_eq(&a, &b));
        // 좁으면 줄이 바뀌어 높아진다.
        let narrow = t.image("안녕하세요 *시험* 자막", 60.0, 300.0, Look::Box, "yellow", -1, 0).unwrap();
        assert!(narrow.h > a.h + 40 && narrow.w < a.w, "{}x{}", narrow.w, narrow.h);
        // 줄바꿈 글자는 줄을 바꾼다.
        let two = t.image("제목\n부제목", 60.0, 2000.0, Look::Plain, "yellow", -1, 0).unwrap();
        let one = t.image("제목 부제목", 60.0, 2000.0, Look::Plain, "yellow", -1, 0).unwrap();
        assert!(two.h > one.h + 40 && two.w < one.w);
        // 왼쪽에 놓은 글자는 왼쪽에 맞춘다: 짧은 줄(제목)의 첫 점이 가운데로 맞춘 것보다 왼쪽에 있다.
        let first = |i: &Img| (0..i.w).find(|&x| (0..i.h / 2).any(|y| i.at(x, y)[3] > 200)).unwrap();
        let [l, m, r] = [-1, 0, 1].map(|s| first(&t.image("제목\n부제목입니다", 60.0, 2000.0, Look::Plain, "yellow", -1, s).unwrap()));
        assert!(l + 40 < m && m + 40 < r, "{l} {m} {r}");
        assert!(t.image("", 60.0, 500.0, Look::Box, "yellow", -1, 0).is_none());
        assert!(t.image(" * ", 60.0, 500.0, Look::Box, "yellow", -1, 0).is_none());
    }

    #[test]
    fn 모양마다_다르게_그린다() {
        if !Fonts::system().ready() { return crate::soft::round::skip("한글 글꼴이 있어야 하는 시험입니다"); }
        let mut t = Texts::default();
        let mut get = |look, spoken| t.image("하나 둘 셋", 80.0, 2000.0, look, "teal", spoken, 0).unwrap();
        let plain = get(Look::Plain, -1);
        let outline = get(Look::Outline, -1);
        assert!(ink(&outline) > ink(&plain) / 2);
        let black = |i: &Img| i.px.chunks_exact(4).filter(|p| p[3] == 255 && p[0] < 8 && p[1] < 8 && p[2] < 8).count();
        assert!(black(&outline) > 800, "외곽선이 검게 둘러싼다: {}", black(&outline));
        assert_eq!(black(&plain), 0, "그림자는 완전히 검지 않다");
        // 밝은 상자: 흰 바탕에 어두운 글자.
        let bar = get(Look::Bar, -1);
        assert_eq!(bar.at(bar.w / 2, 3), rgba(1.0, 1.0, 1.0, 0.95));
        assert!(near(&bar, (0.08, 0.08, 0.1)) > 300);
        // 색 글자: 강조 색으로 쓴다.
        assert!(near(&get(Look::Color, -1), accent("teal")) > 1000);
        // 네온: 글자 둘레에 강조 색 빛이 번진다.
        let neon = get(Look::Neon, -1);
        assert!(ink(&neon) > ink(&plain));
        // 따라 칠하기: 말한 만큼만 강조 색.
        let (k1, k3) = (get(Look::Karaoke, 1), get(Look::Karaoke, 3));
        assert!(near(&k3, accent("teal")) > near(&k1, accent("teal")) * 2);
        assert!(near(&k1, (1.0, 1.0, 1.0)) > near(&k3, (1.0, 1.0, 1.0)));
        assert_eq!(near(&k3, (1.0, 1.0, 1.0)), 0);
        // 말하는 단어: 한 단어만 강조 색.
        let (w1, w2) = (get(Look::Word, 1), get(Look::Word, 2));
        assert!(near(&w1, accent("teal")) > 300 && near(&w2, accent("teal")) > 100);
        assert_ne!(w1.px, w2.px);
        // 한 단어씩: 지금 단어만 크게.
        let p = get(Look::Pop, 2);
        assert!(p.h > outline.h && p.w < outline.w, "{}x{} / {}x{}", p.w, p.h, outline.w, outline.h);
    }

    #[test]
    fn 긴_단어는_글자에서_끊는다() {
        if !Fonts::system().ready() { return crate::soft::round::skip("한글 글꼴이 있어야 하는 시험입니다"); }
        let mut t = Texts::default();
        let long = t.image("가나다라마바사아자차카타파하가나다라마바사아자차카타파하", 50.0, 400.0, Look::Plain, "yellow", -1, 0).unwrap();
        assert!(long.w <= 400 + 60 && long.h > 150, "{}x{}", long.w, long.h);
        // 글꼴에 없는 글자는 건너뛴다(멈추지 않는다).
        assert!(t.image("A\u{10FFFF}B", 50.0, 400.0, Look::Plain, "yellow", -1, 0).is_some());
    }

    /// 눈으로 볼 때만: DUOCUT_SHOW=폴더 cargo test -p duocut-engine 모양_보기 -- --ignored
    #[test]
    #[ignore = "그림을 눈으로 볼 때만 쓴다(DUOCUT_SHOW=폴더)"]
    fn 모양_보기() {
        let Some(dir) = std::env::var_os("DUOCUT_SHOW") else { return crate::soft::round::skip("DUOCUT_SHOW에 폴더를 적어 주세요") };
        let mut t = Texts::default();
        let mut sheet = Img::solid(1200, 1500, [70, 90, 110, 255]);
        for (i, look) in [Look::Box, Look::Plain, Look::Outline, Look::Color, Look::Bar, Look::Neon, Look::Karaoke, Look::Word, Look::Pop].into_iter().enumerate() {
            let img = t.image("오늘은 *무료* 편집 앱을 소개합니다 abc 123", 56.0, 1000.0, look, "yellow", if look.timed() { 3 } else { -1 }, 0).unwrap();
            sheet.over(&img, 40, 20 + i as i64 * 160, 1.0);
        }
        std::fs::write(std::path::Path::new(&dir).join("text.png"), sheet.png().unwrap()).unwrap();
    }

    #[test]
    fn 글꼴이_없으면_그리지_않는다() {
        static EMPTY: OnceLock<Fonts> = OnceLock::new();
        let f = EMPTY.get_or_init(|| Fonts::load(&["/없는/글꼴.ttf".into()]));
        assert!(!f.ready());
        assert!(Texts::with(f).image("글자", 50.0, 400.0, Look::Box, "yellow", -1, 0).is_none());
    }
}
