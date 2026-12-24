//! 그림 한 장과 그 위에서 하는 계산. 그래픽 카드 없이 CPU로만 한다.
use crate::Res;
use std::ops::Range;

/// RGBA 그림. 알파를 미리 곱해 둔다. 왼쪽 위가 (0, 0)이다.
#[derive(Clone, Debug, PartialEq)]
pub struct Img { pub w: usize, pub h: usize, pub px: Vec<u8> }

pub type Rgba = [u8; 4];

/// "#RRGGBB" → 불투명한 색.
pub fn hex(s: &str) -> Option<Rgba> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() { return None; }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8, 255])
}
/// w×h 영상을 want 크기로 볼 때, 몇 점을 하나로 묶어 읽어도 되는지(결과가 want보다 작아지지 않는 가장 큰 값).
pub fn shrink(w: usize, h: usize, want: (usize, usize)) -> usize {
    ((w as f64 / want.0.max(1) as f64).min(h as f64 / want.1.max(1) as f64).floor() as usize).max(1)
}
/// 점이 정사각형이 아닌 영상(캠코더의 HDV·DV)을 보이는 모양대로 펼친 너비. ratio는 점 하나의 가로:세로로, 위 32비트가 가로다. 적혀 있지 않거나 말이 안 되는 값이면 그대로 둔다.
pub fn square(w: usize, ratio: u64) -> usize {
    let k = (ratio >> 32) as f64 / (ratio & 0xFFFF_FFFF) as f64;
    if (0.25..=4.0).contains(&k) { (w as f64 * k).round() as usize } else { w }
}
/// 0~1 색과 알파 → 미리 곱한 값.
pub fn rgba(r: f64, g: f64, b: f64, a: f64) -> Rgba {
    let q = |x: f64| (x * a * 255.0).round().clamp(0.0, 255.0) as u8;
    [q(r), q(g), q(b), (a * 255.0).round().clamp(0.0, 255.0) as u8]
}
#[inline] fn mul(a: u8, b: u32) -> u8 { ((a as u32 * b + 127) / 255) as u8 }

/// 그림 파일 하나가 쓸 수 있는 메모리(풀기 전의 파일, 푼 그림, 한 점을 4바이트로 바꾼 그림 저마다).
/// 1억 8백만 화소로 찍은 휴대폰 사진과, 5천만 화소의 16비트 PNG까지 들어간다.
const ROOM: u64 = 440 << 20;
/// 이보다 큰 사진은 읽자마자 줄인다. 결과 영상에서는 더 커도 달라 보이지 않는다.
const SIDE: usize = 4096;
/// 빛의 양에서 밝기를 구하는 비율. HD 영상의 표준(ITU-R BT.709)에 적힌 값이다.
pub const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// sRGB 값(0~255)과 빛의 양(0~1) 사이를 오가는 표.
/// 맥의 합성(Core Image)은 반투명한 것을 얹거나 어둡게 하거나 흐릴 때 빛의 양으로 계산한다. 같은 결과가 나오게 여기서도 그렇게 한다.
/// (값을 그대로 섞으면 반투명한 검정 상자가 훨씬 어둡게 깔린다.)
struct Light { lin: [f32; 256], enc: Vec<u8> }
const STEPS: f32 = 16383.0;
fn light() -> &'static Light {
    static L: std::sync::OnceLock<Light> = std::sync::OnceLock::new();
    L.get_or_init(|| {
        let mut lin = [0f32; 256];
        for (i, v) in lin.iter_mut().enumerate() { let c = i as f64 / 255.0; *v = (if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }) as f32; }
        let enc = (0..=STEPS as usize).map(|i| { let l = i as f64 / STEPS as f64; ((if l <= 0.0031308 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 }) * 255.0).round() as u8 }).collect();
        Light { lin, enc }
    })
}
impl Light {
    #[inline] fn enc(&self, v: f32) -> u8 { self.enc[(v.clamp(0.0, 1.0) * STEPS + 0.5) as usize] }
}
/// 미리 곱한 값 → 곱하기 전의 값.
#[inline] fn straight(v: u8, a: u8) -> u8 { if a == 255 { v } else if a == 0 { 0 } else { ((v as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8 } }

/// 줄 단위로 나눠 여러 코어에서 계산한다(큰 그림만). f는 (줄 번호, 그 줄)을 받는다.
fn rows<T: Send>(px: &mut [T], row: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    if row == 0 { return; }
    let lines = px.len() / row;
    let cores = if px.len() < 1 << 20 { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()).min(8).min(lines.max(1)) };
    if cores <= 1 { for (y, line) in px.chunks_exact_mut(row).enumerate() { f(y, line); } return; }
    let per = lines.div_ceil(cores);
    std::thread::scope(|s| {
        for (i, part) in px.chunks_mut(per * row).enumerate() {
            let f = &f;
            s.spawn(move || for (j, line) in part.chunks_exact_mut(row).enumerate() { f(i * per + j, line); });
        }
    });
}

impl Img {
    pub fn new(w: usize, h: usize) -> Img { Img { w, h, px: vec![0; w * h * 4] } }
    pub fn solid(w: usize, h: usize, c: Rgba) -> Img {
        let mut px = Vec::with_capacity(w * h * 4);
        for _ in 0..w * h { px.extend_from_slice(&c); }
        Img { w, h, px }
    }
    pub fn fill(&mut self, c: Rgba) { for p in self.px.chunks_exact_mut(4) { p.copy_from_slice(&c); } }
    #[inline] pub fn at(&self, x: usize, y: usize) -> Rgba { let i = (y * self.w + x) * 4; [self.px[i], self.px[i + 1], self.px[i + 2], self.px[i + 3]] }

    /// 영상 프레임(BGRA, 줄마다 stride 바이트)을 읽는다. 아래에서 위로 쌓인 그림이면 뒤집는다. 알파는 버린다.
    pub fn from_bgra(data: &[u8], w: usize, h: usize, stride: usize, bottom_up: bool) -> Option<Img> {
        if w == 0 || h == 0 || stride < w * 4 || data.len() < stride * (h - 1) + w * 4 { return None; }
        let mut px = vec![0u8; w * h * 4];
        for y in 0..h {
            let row = &data[(if bottom_up { h - 1 - y } else { y }) * stride..][..w * 4];
            for (o, i) in px[y * w * 4..][..w * 4].chunks_exact_mut(4).zip(row.chunks_exact(4)) { o[0] = i[2]; o[1] = i[1]; o[2] = i[0]; o[3] = 255; }
        }
        Some(Img { w, h, px })
    }
    /// from_bgra와 같되 k×k 점을 하나로 평균 내어 줄인다(큰 영상을 작게 볼 때 빠르다).
    pub fn from_bgra_shrunk(data: &[u8], w: usize, h: usize, stride: usize, bottom_up: bool, k: usize) -> Option<Img> {
        if k <= 1 { return Img::from_bgra(data, w, h, stride, bottom_up); }
        if w < k || h < k || stride < w * 4 || data.len() < stride * (h - 1) + w * 4 { return None; }
        let (ow, oh, area) = (w / k, h / k, (k * k) as u32);
        let mut px = vec![0u8; ow * oh * 4];
        let mut acc = vec![[0u32; 3]; ow];
        for oy in 0..oh {
            acc.iter_mut().for_each(|a| *a = [0; 3]);
            for dy in 0..k {
                let y = oy * k + dy;
                let row = &data[(if bottom_up { h - 1 - y } else { y }) * stride..][..ow * k * 4];
                for (a, block) in acc.iter_mut().zip(row.chunks_exact(k * 4)) { for p in block.chunks_exact(4) { a[0] += p[2] as u32; a[1] += p[1] as u32; a[2] += p[0] as u32; } }
            }
            for (o, a) in px[oy * ow * 4..][..ow * 4].chunks_exact_mut(4).zip(&acc) { for c in 0..3 { o[c] = ((a[c] + area / 2) / area) as u8; } o[3] = 255; }
        }
        Some(Img { w: ow, h: oh, px })
    }
    /// 곱하지 않은 RGBA(그림 파일 등)에서.
    pub fn from_straight(w: usize, h: usize, mut px: Vec<u8>) -> Img {
        for p in px.chunks_exact_mut(4) { let a = p[3] as u32; if a < 255 { p[0] = mul(p[0], a); p[1] = mul(p[1], a); p[2] = mul(p[2], a); } }
        Img { w, h, px }
    }
    /// 그림 파일을 읽는다. 사진에 적힌 방향대로 돌리고, 아주 큰 사진은 줄인다. 움직이는 그림은 첫 장만 읽는다.
    pub fn open(path: &str) -> Res<Img> { Img::load(path).map(|x| x.0) }
    /// 그림과, 줄이기 전의 크기(바로 세운 것).
    pub fn load(path: &str) -> Res<(Img, (usize, usize))> {
        use image::{metadata::Orientation::*, DynamicImage, ImageDecoder, ImageError};
        let big = || "너무 큰 그림이라 열 수 없습니다. 크기를 줄여서 다시 넣어 주세요.".to_string();
        let bad = |e: ImageError| if matches!(e, ImageError::Limits(_)) { big() } else { format!("그림을 읽지 못했습니다: {e}") };
        // 머리글에 가로 6만, 세로 6만이라고만 적어 둔 작은 파일도 있다. 푼 크기를 먼저 셈해 보고, 메모리를 다 쓰기 전에 그만둔다.
        if std::fs::metadata(path).map_err(|e| format!("그림을 열지 못했습니다: {e}"))?.len() > ROOM { return Err(big()); }
        let mut r = image::ImageReader::open(path).and_then(|r| r.with_guessed_format()).map_err(|e| format!("그림을 열지 못했습니다: {e}"))?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(ROOM);
        r.limits(limits);
        let mut d = r.into_decoder().map_err(bad)?;
        // 흑백 그림은 한 점이 1바이트라 푼 크기는 작아도, 색 그림으로 바꾸면 네 배가 된다.
        let (w, h) = d.dimensions();
        if d.total_bytes().max((w as u64 * h as u64).saturating_mul(4)) > ROOM { return Err(big()); }
        let (turn, w, h) = (d.orientation().unwrap_or(NoTransforms), w as usize, h as usize);
        let i = Img::from_straight(w, h, DynamicImage::from_decoder(d).map_err(bad)?.into_rgba8().into_raw());
        // 줄인 뒤에 돌린다(큰 사진을 두 벌 들고 있지 않게).
        let i = if w.max(h) > SIDE { i.fit(SIDE) } else { i };
        let mut i = DynamicImage::ImageRgba8(image::RgbaImage::from_raw(i.w as u32, i.h as u32, i.px).ok_or_else(big)?);
        i.apply_orientation(turn);
        let i = i.into_rgba8();
        let size = if matches!(turn, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH) { (h, w) } else { (w, h) };
        Ok((Img { w: i.width() as usize, h: i.height() as usize, px: i.into_raw() }, size))
    }
    pub fn opaque(&self) -> bool { self.px.chunks_exact(4).all(|p| p[3] == 255) }

    pub fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Img {
        let (x, y) = (x.min(self.w), y.min(self.h));
        let (w, h) = (w.min(self.w - x), h.min(self.h - y));
        let mut o = Img::new(w, h);
        for r in 0..h { o.px[r * w * 4..][..w * 4].copy_from_slice(&self.px[((y + r) * self.w + x) * 4..][..w * 4]); }
        o
    }
    pub fn flip_x(&self) -> Img {
        let mut o = self.clone();
        for row in o.px.chunks_exact_mut(self.w * 4) { for x in 0..self.w / 2 { for k in 0..4 { row.swap(x * 4 + k, (self.w - 1 - x) * 4 + k); } } }
        o
    }
    /// 시계 방향으로 90도씩 n번 돌린다.
    pub fn turn(&self, n: u32) -> Img {
        match n % 4 {
            0 => self.clone(),
            2 => { let mut o = self.clone(); let n = self.w * self.h; for i in 0..n / 2 { for k in 0..4 { o.px.swap(i * 4 + k, (n - 1 - i) * 4 + k); } } o }
            q => {
                let mut o = Img::new(self.h, self.w);
                for y in 0..self.h { for x in 0..self.w {
                    let (nx, ny) = if q == 1 { (self.h - 1 - y, x) } else { (y, self.w - 1 - x) };
                    o.px[(ny * o.w + nx) * 4..][..4].copy_from_slice(&self.px[(y * self.w + x) * 4..][..4]);
                } }
                o
            }
        }
    }

    /// 크기를 바꾼다. 줄일 때는 넓이 평균, 키울 때는 부드럽게 잇는다.
    pub fn scaled(&self, w: usize, h: usize) -> Img { let (w, h) = (w.max(1), h.max(1)); self.part(w, h, 0..w, 0..h) }
    /// w×h로 바꾼 그림에서 xs·ys 부분만 만든다.
    fn part(&self, w: usize, h: usize, xs: Range<usize>, ys: Range<usize>) -> Img {
        if self.w == 0 || self.h == 0 { return Img::new(xs.len(), ys.len()); }
        if (w, h) == (self.w, self.h) { return self.crop(xs.start, ys.start, xs.len(), ys.len()); }
        // 가로 먼저, 세로 다음. 줄마다 (시작, 가중치들)를 미리 구해 둔다.
        fn taps(src: usize, dst: usize, only: Range<usize>) -> Vec<(usize, Vec<u32>)> {
            let k = src as f64 / dst as f64;
            only.map(|i| {
                if k > 1.0 {
                    let (a, b) = (i as f64 * k, (i + 1) as f64 * k);
                    let (lo, hi) = (a.floor() as usize, (b.ceil() as usize).min(src));
                    let mut ws: Vec<f64> = (lo..hi).map(|j| ((j + 1) as f64).min(b) - (j as f64).max(a)).collect();
                    let sum: f64 = ws.iter().sum();
                    ws.iter_mut().for_each(|x| *x /= sum);
                    (lo, fix(&ws))
                } else {
                    let c = ((i as f64 + 0.5) * k - 0.5).clamp(0.0, (src - 1) as f64);
                    let lo = (c.floor() as usize).min(src.saturating_sub(2));
                    if src == 1 { return (0, vec![1 << 14]); }
                    let f = c - lo as f64;
                    (lo, fix(&[1.0 - f, f]))
                }
            }).collect()
        }
        fn fix(ws: &[f64]) -> Vec<u32> {
            let mut v: Vec<u32> = ws.iter().map(|x| (x * 16384.0).round() as u32).collect();
            let sum: u32 = v.iter().sum();
            // 반올림으로 생긴 차이는 가장 큰 값에 얹어 합을 정확히 맞춘다(밝기가 변하지 않게).
            if let Some(m) = (0..v.len()).max_by_key(|&i| v[i]) { v[m] = (v[m] as i64 + 16384 - sum as i64).max(0) as u32; }
            v
        }
        let whole = w == self.w && xs.len() == w;
        let (t, w) = (if whole { vec![] } else { taps(self.w, w, xs.clone()) }, xs.len());
        let mid = if whole { None } else {
            let mut m = vec![0u8; w * self.h * 4];
            for y in 0..self.h {
                let row = &self.px[y * self.w * 4..][..self.w * 4];
                let out = &mut m[y * w * 4..][..w * 4];
                for (x, (lo, ws)) in t.iter().enumerate() {
                    let mut acc = [0u32; 4];
                    for (j, &wt) in ws.iter().enumerate() { let p = &row[(lo + j) * 4..][..4]; for k in 0..4 { acc[k] += p[k] as u32 * wt; } }
                    for k in 0..4 { out[x * 4 + k] = ((acc[k] + 8192) >> 14) as u8; }
                }
            }
            Some(m)
        };
        let src = mid.as_deref().unwrap_or(&self.px);
        if h == self.h && ys.len() == h { return Img { w, h, px: src.to_vec() }; }
        let (t, h) = (taps(self.h, h, ys.clone()), ys.len());
        let mut o = vec![0u8; w * h * 4];
        let mut acc = vec![0u32; w * 4];
        for (y, (lo, ws)) in t.iter().enumerate() {
            acc.iter_mut().for_each(|a| *a = 0);
            for (j, &wt) in ws.iter().enumerate() {
                let row = &src[(lo + j) * w * 4..][..w * 4];
                for (a, &p) in acc.iter_mut().zip(row) { *a += p as u32 * wt; }
            }
            for (d, &a) in o[y * w * 4..][..w * 4].iter_mut().zip(&acc) { *d = ((a + 8192) >> 14) as u8; }
        }
        Img { w, h, px: o }
    }

    /// 다른 그림을 (x, y)에 얹는다. alpha는 전체 투명도(0~1).
    pub fn over(&mut self, top: &Img, x: i64, y: i64, alpha: f64) {
        let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
        if a == 0 { return; }
        let (x0, y0) = (x.max(0), y.max(0));
        let (x1, y1) = ((x + top.w as i64).min(self.w as i64), (y + top.h as i64).min(self.h as i64));
        if x1 <= x0 || y1 <= y0 { return; }
        let n = (x1 - x0) as usize;
        for yy in y0..y1 {
            let s = &top.px[(((yy - y) as usize) * top.w + (x0 - x) as usize) * 4..][..n * 4];
            let d = &mut self.px[((yy as usize) * self.w + x0 as usize) * 4..][..n * 4];
            for (d, s) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
                let sa = if a == 255 { s[3] as u32 } else { (s[3] as u32 * a + 127) / 255 };
                if sa == 0 { continue; }
                if sa == 255 && a == 255 { d.copy_from_slice(s); continue; }
                let inv = 255 - sa;
                for k in 0..4 {
                    let sv = if a == 255 { s[k] as u32 } else { (s[k] as u32 * a + 127) / 255 };
                    d[k] = (sv + (d[k] as u32 * inv + 127) / 255).min(255) as u8;
                }
            }
        }
    }
    /// 다른 그림을 (x, y)에 얹되 빛의 양으로 섞는다(맥의 합성과 같은 결과). 영상 위에 글자·그림·얼굴을 얹을 때 쓴다.
    pub fn lay(&mut self, top: &Img, x: i64, y: i64, alpha: f64) {
        let a = alpha.clamp(0.0, 1.0) as f32;
        if a < 0.002 { return; }
        let whole = a > 0.998;
        let (x0, y0) = (x.max(0), y.max(0));
        let (x1, y1) = ((x + top.w as i64).min(self.w as i64), (y + top.h as i64).min(self.h as i64));
        if x1 <= x0 || y1 <= y0 { return; }
        let (n, t, w) = ((x1 - x0) as usize, light(), self.w);
        rows(&mut self.px[y0 as usize * w * 4..y1 as usize * w * 4], w * 4, |line, d| {
            let s = &top.px[(((y0 - y) as usize + line) * top.w + (x0 - x) as usize) * 4..][..n * 4];
            for (d, s) in d[x0 as usize * 4..][..n * 4].chunks_exact_mut(4).zip(s.chunks_exact(4)) {
                let sa = s[3];
                if sa == 0 { continue; }
                if sa == 255 && whole { d.copy_from_slice(s); continue; }
                let ea = if whole { sa as f32 / 255.0 } else { sa as f32 / 255.0 * a };
                let inv = 1.0 - ea;
                if d[3] == 255 {
                    for k in 0..3 { d[k] = t.enc(t.lin[straight(s[k], sa) as usize] * ea + t.lin[d[k] as usize] * inv); }
                } else {
                    // 밑이 비치는 그림 위에 얹을 때: 알파도 함께 합친다.
                    let da = d[3] as f32 / 255.0;
                    let oa = ea + da * inv;
                    for k in 0..3 {
                        let l = (t.lin[straight(s[k], sa) as usize] * ea + t.lin[straight(d[k], d[3]) as usize] * da * inv) / oa;
                        d[k] = (t.enc(l) as f32 * oa).round() as u8;
                    }
                    d[3] = (oa * 255.0).round() as u8;
                }
            }
        });
    }
    /// (x, y)에 w×h로 놓을 그림에서 이 그림 안에 보이는 부분만 만든다: (만든 그림, 놓을 자리).
    /// 가늘고 긴 그림을 크게 놓으면 통째로는 몇십 GB가 된다. 화면 밖은 만들지 않는다.
    fn seen(&self, top: &Img, x: f64, y: f64, w: f64, h: f64) -> Option<(Img, i64, i64)> {
        let (x, y, w, h) = (x.round() as i64, y.round() as i64, w.round().max(1.0) as usize, h.round().max(1.0) as usize);
        let cut = |at: i64, len: usize, room: usize| (0i64.saturating_sub(at).clamp(0, len as i64)) as usize..((room as i64).saturating_sub(at).clamp(0, len as i64)) as usize;
        let (xs, ys) = (cut(x, w, self.w), cut(y, h, self.h));
        if xs.is_empty() || ys.is_empty() { return None; }
        let (x, y) = (x + xs.start as i64, y + ys.start as i64);
        Some((top.part(w, h, xs, ys), x, y))
    }
    /// 크기를 바꿔서 빛의 양으로 얹는다.
    pub fn lay_sized(&mut self, top: &Img, x: f64, y: f64, w: f64, h: f64, alpha: f64) {
        if (w.round(), h.round()) == (top.w as f64, top.h as f64) { return self.lay(top, x.round() as i64, y.round() as i64, alpha); }
        if let Some((img, x, y)) = self.seen(top, x, y, w, h) { self.lay(&img, x, y, alpha); }
    }
    /// 크기를 바꿔서 얹는다.
    pub fn place(&mut self, top: &Img, x: f64, y: f64, w: f64, h: f64, alpha: f64) {
        if (w.round(), h.round()) == (top.w as f64, top.h as f64) { return self.over(top, x.round() as i64, y.round() as i64, alpha); }
        if let Some((img, x, y)) = self.seen(top, x, y, w, h) { self.over(&img, x, y, alpha); }
    }
    /// 가운데를 기준으로 k배 키운다(바깥은 잘린다). 불투명한 그림에만 쓴다.
    pub fn zoomed(&self, k: f64) -> Img {
        if (k - 1.0).abs() < 0.0005 || k <= 0.0 { return self.clone(); }
        if k < 1.0 { let mut o = Img::solid(self.w, self.h, [0, 0, 0, 255]); let (w, h) = (self.w as f64 * k, self.h as f64 * k); o.place(self, (self.w as f64 - w) / 2.0, (self.h as f64 - h) / 2.0, w, h, 1.0); return o; }
        let (w, h) = ((self.w as f64 / k).round().max(1.0) as usize, (self.h as f64 / k).round().max(1.0) as usize);
        self.crop((self.w - w) / 2, (self.h - h) / 2, w, h).scaled(self.w, self.h)
    }
    /// 화면을 가득 채우게 넣는다(넘치는 쪽은 가운데를 남기고 자른다).
    pub fn filled(&self, w: usize, h: usize) -> Img {
        if (self.w, self.h) == (w, h) { return self.clone(); }
        let s = (w as f64 / self.w as f64).max(h as f64 / self.h as f64);
        let (cw, ch) = (((w as f64 / s).round() as usize).clamp(1, self.w), ((h as f64 / s).round() as usize).clamp(1, self.h));
        self.crop((self.w - cw) / 2, (self.h - ch) / 2, cw, ch).scaled(w, h)
    }

    /// 흐리게 한다(빛의 양으로). 상자 흐림을 세 번 겹치면 가우스 흐림과 거의 같다. 큰 흐림은 줄여서 한다. 불투명한 그림에만 쓴다.
    pub fn blurred(&self, sigma: f64) -> Img {
        if sigma < 0.3 || self.w == 0 || self.h == 0 { return self.clone(); }
        let t = light();
        let k = if sigma > 6.0 && self.w > 16 && self.h > 16 { ((sigma / 3.0).floor() as usize).clamp(2, 8) } else { 1 };
        let (sw, sh, w, h) = (self.w.div_ceil(k), self.h.div_ceil(k), self.w, self.h);
        // 1. 빛의 양으로 바꾸면서 k×k 점을 하나로 묶는다.
        let mut small = vec![0u16; sw * sh * 3];
        rows(&mut small, sw * 3, |y, line| {
            for (x, o) in line.chunks_exact_mut(3).enumerate() {
                let (mut acc, mut n) = ([0f32; 3], 0u32);
                for yy in y * k..((y + 1) * k).min(h) {
                    for p in self.px[(yy * w + x * k) * 4..(yy * w + ((x + 1) * k).min(w)) * 4].chunks_exact(4) { for c in 0..3 { acc[c] += t.lin[p[c] as usize]; } n += 1; }
                }
                for c in 0..3 { o[c] = (acc[c] / n as f32 * 65535.0 + 0.5) as u16; }
            }
        });
        // 2. 흐린다.
        for r in boxes(sigma / k as f64) { small = box16(&small, sw, sh, r, true); small = box16(&small, sw, sh, r, false); }
        // 3. 원래 크기로 늘리면서 sRGB 값으로 되돌린다.
        let mut o = Img::solid(w, h, [0, 0, 0, 255]);
        rows(&mut o.px, w * 4, |y, line| {
            let fy = ((y as f32 + 0.5) / k as f32 - 0.5).clamp(0.0, (sh - 1) as f32);
            let (y0, ty) = (fy as usize, fy.fract());
            let y1 = (y0 + 1).min(sh - 1);
            for (x, p) in line.chunks_exact_mut(4).enumerate() {
                let fx = ((x as f32 + 0.5) / k as f32 - 0.5).clamp(0.0, (sw - 1) as f32);
                let (x0, tx) = (fx as usize, fx.fract());
                let x1 = (x0 + 1).min(sw - 1);
                for c in 0..3 {
                    let g = |x: usize, y: usize| small[(y * sw + x) * 3 + c] as f32;
                    let v = (g(x0, y0) * (1.0 - tx) + g(x1, y0) * tx) * (1.0 - ty) + (g(x0, y1) * (1.0 - tx) + g(x1, y1) * tx) * ty;
                    p[c] = t.enc(v / 65535.0);
                }
            }
        });
        o
    }

    /// 색을 바꾼 그림을 만든다. f는 빛의 양(r, g, b: 0~1)을 받아 새 값을 준다(넘치는 값은 잘린다). 불투명한 그림에만 쓴다.
    pub fn recolor(&self, f: impl Fn([f32; 3]) -> [f32; 3] + Sync) -> Img {
        let t = light();
        let mut o = self.clone();
        rows(&mut o.px, self.w.max(1) * 4, |_, line| for p in line.chunks_exact_mut(4) {
            let c = f([t.lin[p[0] as usize], t.lin[p[1] as usize], t.lin[p[2] as usize]]);
            for k in 0..3 { p[k] = t.enc(c[k]); }
        });
        o
    }
    /// 흑백으로: 빛의 양의 밝기(LUMA)만 남긴다. 맥 엔진(Compositor.swift)도 같은 식이다. 불투명한 그림에만 쓴다.
    pub fn mono(&self) -> Img { self.recolor(|c| [LUMA[0] * c[0] + LUMA[1] * c[1] + LUMA[2] * c[2]; 3]) }
    /// 빛의 양을 a배로 줄인다(a = 1이면 그대로, 0이면 검정). 불투명한 그림에만 쓴다.
    pub fn dimmed(&self, a: f64) -> Img {
        let (t, a) = (light(), a.clamp(0.0, 1.0) as f32);
        let mut lut = [0u8; 256];
        for (i, v) in lut.iter_mut().enumerate() { *v = t.enc(t.lin[i] * a); }
        let mut o = self.clone();
        rows(&mut o.px, self.w.max(1) * 4, |_, line| for p in line.chunks_exact_mut(4) { for k in 0..3 { p[k] = lut[p[k] as usize]; } });
        o
    }
    /// 다른 그림(같은 크기)과 빛의 양으로 섞는다. a = 1이면 전부 other. 불투명한 그림에만 쓴다.
    pub fn mixed(&self, other: &Img, a: f64) -> Img {
        if a >= 0.999 || (self.w, self.h) != (other.w, other.h) { return if a >= 0.999 { other.clone() } else { self.clone() }; }
        if a <= 0.001 { return self.clone(); }
        let (t, a, row) = (light(), a as f32, self.w.max(1) * 4);
        let mut o = self.clone();
        rows(&mut o.px, row, |y, line| {
            for (d, s) in line.chunks_exact_mut(4).zip(other.px[y * row..][..row].chunks_exact(4)) {
                for k in 0..3 { if d[k] != s[k] { d[k] = t.enc(t.lin[d[k] as usize] * (1.0 - a) + t.lin[s[k] as usize] * a); } }
            }
        });
        o
    }

    pub fn jpeg(&self, quality: u8) -> Res<Vec<u8>> {
        let (Ok(w), Ok(h)) = (u16::try_from(self.w), u16::try_from(self.h)) else { return Err("그림이 너무 커서 JPEG로 바꾸지 못했습니다".into()) };
        let mut out = Vec::with_capacity(self.w * self.h / 4);
        jpeg_encoder::Encoder::new(&mut out, quality).encode(&self.px, w, h, jpeg_encoder::ColorType::Rgba).map_err(|e| format!("그림으로 바꾸지 못했습니다: {e}"))?;
        Ok(out)
    }
    pub fn png(&self) -> Res<Vec<u8>> {
        use image::ImageEncoder;
        let mut straight = self.px.clone();
        for p in straight.chunks_exact_mut(4) { let a = p[3] as u32; if a > 0 && a < 255 { for k in 0..3 { p[k] = ((p[k] as u32 * 255 + a / 2) / a).min(255) as u8; } } }
        let mut out = vec![];
        image::codecs::png::PngEncoder::new(&mut out).write_image(&straight, self.w as u32, self.h as u32, image::ExtendedColorType::Rgba8).map_err(|e| format!("그림으로 바꾸지 못했습니다: {e}"))?;
        Ok(out)
    }
    /// 화면(웹)에 바로 넣을 수 있는 주소. 투명한 곳이 있으면 PNG로 둔다.
    pub fn data_url(&self, quality: u8) -> Res<String> {
        use base64::Engine;
        let e = base64::engine::general_purpose::STANDARD;
        Ok(if self.opaque() { format!("data:image/jpeg;base64,{}", e.encode(self.jpeg(quality)?)) } else { format!("data:image/png;base64,{}", e.encode(self.png()?)) })
    }
    /// 긴 쪽이 side를 넘지 않게 줄인다.
    pub fn fit(&self, side: usize) -> Img {
        let m = self.w.max(self.h);
        if m <= side || m == 0 { return self.clone(); }
        self.scaled((self.w * side / m).max(1), (self.h * side / m).max(1))
    }
    /// 영상 압축에 넣는 NV12(밝기 한 장 + 색 반 장). HD 영상의 표준(BT.709, 16~235)을 따른다. 가로·세로는 짝수여야 한다.
    pub fn nv12(&self) -> Vec<u8> {
        let (w, h) = (self.w & !1, self.h & !1);
        let mut out = vec![0u8; w * h * 3 / 2];
        let (ys, uv) = out.split_at_mut(w * h);
        for y in 0..h {
            let row = &self.px[y * self.w * 4..][..w * 4];
            for (o, p) in ys[y * w..][..w].iter_mut().zip(row.chunks_exact(4)) { *o = (16 + ((47 * p[0] as u32 + 157 * p[1] as u32 + 16 * p[2] as u32 + 128) >> 8)) as u8; }
        }
        for y in 0..h / 2 {
            let (a, b) = (&self.px[y * 2 * self.w * 4..][..w * 4], &self.px[(y * 2 + 1) * self.w * 4..][..w * 4]);
            for (x, o) in uv[y * w..][..w].chunks_exact_mut(2).enumerate() {
                // 네 점의 평균 색으로 색 값을 구한다.
                let s = |k: usize| (a[x * 8 + k] as i32 + a[x * 8 + 4 + k] as i32 + b[x * 8 + k] as i32 + b[x * 8 + 4 + k] as i32 + 2) >> 2;
                let (r, g, bl) = (s(0), s(1), s(2));
                o[0] = (128 + ((-26 * r - 86 * g + 112 * bl + 128) >> 8)).clamp(0, 255) as u8;
                o[1] = (128 + ((112 * r - 102 * g - 10 * bl + 128) >> 8)).clamp(0, 255) as u8;
            }
        }
        out
    }
    /// 흑백 밝기만(0~255).
    pub fn gray(&self) -> Vec<u8> { self.px.chunks_exact(4).map(|p| ((p[0] as u32 * 54 + p[1] as u32 * 183 + p[2] as u32 * 19) >> 8) as u8).collect() }
}

/// 빛의 양(세 색, 16비트)을 한 방향으로 상자 흐림. 가장자리는 끝 값을 늘려 쓴다.
fn box16(src: &[u16], w: usize, h: usize, r: usize, across: bool) -> Vec<u16> {
    if r == 0 { return src.to_vec(); }
    let mut o = vec![0u16; src.len()];
    let (n, lines, step, jump) = if across { (w, h, 3, w * 3) } else { (h, w, w * 3, 3) };
    let d = (2 * r + 1) as u32;
    for l in 0..lines {
        let base = l * jump;
        let get = |i: isize, k: usize| src[base + (i.clamp(0, n as isize - 1) as usize) * step + k] as u32;
        let mut acc = [0u32; 3];
        for i in -(r as isize)..=(r as isize) { for k in 0..3 { acc[k] += get(i, k); } }
        for i in 0..n {
            for k in 0..3 { o[base + i * step + k] = ((acc[k] + d / 2) / d) as u16; }
            for k in 0..3 { acc[k] = acc[k] + get(i as isize + r as isize + 1, k) - get(i as isize - r as isize, k); }
        }
    }
    o
}
/// 가우스 흐림(sigma)에 가까운 상자 흐림 세 번의 반지름.
fn boxes(sigma: f64) -> [usize; 3] {
    let w = ((12.0 * sigma * sigma / 3.0 + 1.0).sqrt()).floor() as i64;
    let lo = if w % 2 == 0 { w - 1 } else { w };
    let m = ((12.0 * sigma * sigma - (3 * lo * lo + 12 * lo + 9) as f64) / (-4.0 * lo as f64 - 4.0)).round() as i64;
    let r = |i: i64| ((if i < m { lo } else { lo + 2 } - 1) / 2).max(0) as usize;
    [r(0), r(1), r(2)]
}

/// 한 채널짜리 그림(글자의 덮임 정도 등)을 흐리게 한다.
pub fn blur_mask(m: &[u8], w: usize, h: usize, sigma: f64) -> Vec<u8> {
    if sigma < 0.3 || w == 0 || h == 0 { return m.to_vec(); }
    let mut cur = m.to_vec();
    let mut tmp = vec![0u8; w * h];
    for r in boxes(sigma) {
        if r == 0 { continue; }
        let d = (2 * r + 1) as u32;
        for across in [true, false] {
            let (n, lines, step, jump) = if across { (w, h, 1, w) } else { (h, w, w, 1) };
            for l in 0..lines {
                let base = l * jump;
                let get = |i: isize| if i < 0 || i >= n as isize { 0 } else { cur[base + i as usize * step] as u32 };   // 바깥은 비어 있다
                let mut acc: u32 = (-(r as isize)..=(r as isize)).map(get).sum();
                for i in 0..n {
                    tmp[base + i * step] = ((acc + d / 2) / d) as u8;
                    acc = acc + get(i as isize + r as isize + 1) - get(i as isize - r as isize);
                }
            }
            std::mem::swap(&mut cur, &mut tmp);
        }
    }
    cur
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 압축용_색으로_바꾼다() {
        let mut i = Img::solid(4, 2, [255, 255, 255, 255]);
        for x in 2..4 { for y in 0..2 { i.px[(y * 4 + x) * 4..][..4].copy_from_slice(&[255, 0, 0, 255]); } }
        let n = i.nv12();
        assert_eq!(n.len(), 4 * 2 * 3 / 2);
        assert_eq!(n[0], 235, "흰색의 밝기");
        assert_eq!(&n[8..10], &[128, 128], "흰색은 색 값이 가운데");
        assert_eq!(n[2], 63, "빨강의 밝기");
        assert!(n[10] < 110 && n[11] > 235, "빨강: {:?}", &n[10..12]);
        assert_eq!(Img::solid(2, 2, [0, 0, 0, 255]).nv12(), vec![16, 16, 16, 16, 128, 128]);
        // 홀수 크기는 마지막 줄·칸을 뺀다.
        assert_eq!(Img::solid(3, 3, [0, 0, 0, 255]).nv12().len(), 6);
    }

    #[test]
    fn 영상_프레임을_줄여_읽는다() {
        // 4×4 BGRA(줄마다 20바이트, 남는 4바이트는 쓰레기). 왼쪽 위 2×2는 빨강 계열, 나머지는 파랑.
        let mut data = vec![9u8; 20 * 4];
        for y in 0..4 { for x in 0..4 {
            let v: [u8; 4] = if x < 2 && y < 2 { [0, 0, (100 + x * 20 + y * 40) as u8, 7] } else { [200, 0, 0, 7] };
            data[y * 20 + x * 4..][..4].copy_from_slice(&v);
        } }
        let i = Img::from_bgra_shrunk(&data, 4, 4, 20, false, 2).unwrap();
        assert_eq!((i.w, i.h), (2, 2));
        assert_eq!(i.at(0, 0), [130, 0, 0, 255], "네 점의 평균, 알파는 버린다");
        assert_eq!(i.at(1, 0), [0, 0, 200, 255]);
        assert_eq!(i.at(1, 1), [0, 0, 200, 255]);
        // 아래에서 위로 쌓인 그림.
        assert_eq!(Img::from_bgra_shrunk(&data, 4, 4, 20, true, 2).unwrap().at(0, 1), [130, 0, 0, 255]);
        assert_eq!(Img::from_bgra_shrunk(&data, 4, 4, 20, false, 1), Img::from_bgra(&data, 4, 4, 20, false));
        assert!(Img::from_bgra_shrunk(&data, 4, 4, 20, false, 5).is_none());
        assert!(Img::from_bgra_shrunk(&data[..40], 4, 4, 20, false, 2).is_none());
        assert_eq!(shrink(3840, 2160, (960, 540)), 4);
        assert_eq!(shrink(3840, 2160, (1000, 540)), 3);
        assert_eq!(shrink(1280, 720, (1920, 1080)), 1);
        assert_eq!(shrink(100, 100, (0, 0)), 100);
    }

    #[test]
    fn 점이_정사각형이_아니면_펼친다() {
        let at = |w: usize, x: u64, y: u64| square(w, x << 32 | y);
        // HDV, DV(16:9 PAL), DV(4:3 NTSC). 720은 정한 대로 계산하면 1024와 640이 된다.
        assert_eq!((at(1440, 4, 3), at(720, 64, 45), at(720, 8, 9)), (1920, 1024, 640));
        // 정사각형이거나, 적혀 있지 않거나, 말이 안 되는 값이면 그대로다.
        for (x, y) in [(1, 1), (0, 0), (0, 1), (1, 0), (100, 1), (1, 100)] { assert_eq!(at(1440, x, y), 1440, "{x}:{y}"); }
    }

    #[test]
    fn 색을_읽는다() {
        assert_eq!(hex("#14213D"), Some([0x14, 0x21, 0x3D, 255]));
        assert_eq!(hex("14213D"), None);
        assert_eq!(hex("#12345"), None);
        assert_eq!(hex("#가나"), None);
        assert_eq!(rgba(1.0, 0.5, 0.0, 0.5), [128, 64, 0, 128]);
    }

    #[test]
    fn 프레임을_바로_세운다() {
        // 2x2, 줄마다 4바이트 여유. 아래에서 위로 쌓인 그림.
        let mut d = vec![0u8; 12 * 2];
        d[0..4].copy_from_slice(&[1, 2, 3, 0]);       // 아랫줄 첫 점 (B, G, R)
        d[12..16].copy_from_slice(&[10, 20, 30, 0]);  // 윗줄 첫 점
        let i = Img::from_bgra(&d, 2, 2, 12, true).unwrap();
        assert_eq!(i.at(0, 0), [30, 20, 10, 255]);
        assert_eq!(i.at(0, 1), [3, 2, 1, 255]);
        assert!(Img::from_bgra(&d, 2, 2, 4, false).is_none());
        assert!(Img::from_bgra(&d[..10], 2, 2, 12, false).is_none());
    }

    #[test]
    fn 줄이고_키워도_밝기가_같다() {
        let a = Img::solid(64, 36, [200, 100, 50, 255]);
        for (w, h) in [(16, 9), (7, 5), (128, 72), (64, 20), (100, 36), (1, 1)] {
            let b = a.scaled(w, h);
            assert_eq!((b.w, b.h), (w, h));
            assert!(b.px.chunks_exact(4).all(|p| p == [200, 100, 50, 255]), "{w}x{h}");
        }
        // 왼쪽 절반은 검정, 오른쪽 절반은 흰색 → 반으로 줄여도 경계가 그대로다.
        let mut c = Img::solid(8, 2, [0, 0, 0, 255]);
        for y in 0..2 { for x in 4..8 { c.px[(y * 8 + x) * 4..][..3].copy_from_slice(&[255, 255, 255]); } }
        let d = c.scaled(4, 1);
        assert_eq!(d.at(1, 0), [0, 0, 0, 255]);
        assert_eq!(d.at(2, 0), [255, 255, 255, 255]);
        // 3으로 나누어떨어지지 않게 줄이면 경계 점은 섞인다.
        let e = c.scaled(3, 1);
        assert_eq!(e.at(0, 0)[0], 0);
        assert!(e.at(1, 0)[0] > 100 && e.at(1, 0)[0] < 155);
        assert_eq!(e.at(2, 0)[0], 255);
    }

    #[test]
    fn 얹으면_위의_것이_보인다() {
        let mut bg = Img::solid(10, 10, [0, 0, 255, 255]);
        bg.over(&Img::solid(4, 4, [255, 0, 0, 255]), 8, 8, 1.0);   // 밖으로 나간 부분은 잘린다
        assert_eq!(bg.at(9, 9), [255, 0, 0, 255]);
        assert_eq!(bg.at(7, 7), [0, 0, 255, 255]);
        bg.over(&Img::solid(2, 2, [255, 0, 0, 255]), -1, -1, 0.5);
        let p = bg.at(0, 0);
        assert!(p[0] > 120 && p[0] < 135 && p[2] > 120 && p[2] < 135 && p[3] == 255, "{p:?}");
        // 반투명한 그림(미리 곱한 값)
        let mut bg = Img::solid(2, 2, [0, 0, 0, 255]);
        bg.over(&Img::solid(2, 2, rgba(1.0, 1.0, 1.0, 0.25)), 0, 0, 1.0);
        assert!((bg.at(0, 0)[0] as i32 - 64).abs() <= 1);
        bg.over(&Img::solid(2, 2, [9, 9, 9, 255]), 5, 5, 1.0);   // 완전히 밖
        bg.over(&Img::solid(2, 2, [9, 9, 9, 255]), 0, 0, 0.0);   // 보이지 않음
        assert!((bg.at(0, 0)[0] as i32 - 64).abs() <= 1);
    }

    #[test]
    fn 돌리고_뒤집는다() {
        let mut i = Img::new(2, 1);
        i.px.copy_from_slice(&[1, 0, 0, 255, 2, 0, 0, 255]);
        assert_eq!(i.flip_x().at(0, 0)[0], 2);
        let r = i.turn(1);   // 시계 방향: 왼쪽이 위로 간다
        assert_eq!((r.w, r.h), (1, 2));
        assert_eq!((r.at(0, 0)[0], r.at(0, 1)[0]), (1, 2));
        let l = i.turn(3);
        assert_eq!((l.at(0, 0)[0], l.at(0, 1)[0]), (2, 1));
        assert_eq!(i.turn(2).at(0, 0)[0], 2);
        assert_eq!(i.turn(4), i);
    }

    #[test]
    fn 채우고_키운다() {
        // 세로로 긴 그림을 가로 화면에 채우면 가운데만 남는다.
        let mut t = Img::solid(4, 8, [0, 0, 0, 255]);
        for y in 3..5 { for x in 0..4 { t.px[(y * 4 + x) * 4] = 255; } }
        let f = t.filled(8, 4);
        assert_eq!((f.w, f.h), (8, 4));
        assert!(f.at(4, 1)[0] > 200 && f.at(4, 2)[0] > 200);
        let z = Img::solid(10, 10, [5, 6, 7, 255]).zoomed(1.3);
        assert_eq!((z.w, z.h), (10, 10));
        assert_eq!(z.at(5, 5), [5, 6, 7, 255]);
        assert_eq!(Img::solid(10, 10, [5, 6, 7, 255]).zoomed(1.0).at(0, 0), [5, 6, 7, 255]);
    }

    #[test]
    fn 빛의_양으로_섞는다() {
        // 표: 값 → 빛 → 값이 그대로 돌아온다.
        let t = light();
        assert!((0..=255u8).all(|v| t.enc(t.lin[v as usize]) == v));
        assert_eq!((t.enc(0.0), t.enc(1.0), t.enc(2.0), t.enc(-1.0)), (0, 255, 255, 0));
        // 흰 바탕에 검정 60%: 값을 그대로 섞으면 102지만, 빛의 양으로는 170(맥의 결과와 같다).
        let mut bg = Img::solid(4, 4, [255, 255, 255, 255]);
        bg.lay(&Img::solid(2, 2, rgba(0.0, 0.0, 0.0, 0.6)), 0, 0, 1.0);
        assert_eq!(bg.at(0, 0), [170, 170, 170, 255]);
        assert_eq!(bg.at(3, 3), [255, 255, 255, 255]);
        // 불투명한 것은 그대로 덮고, 전체 투명도도 곱해진다.
        bg.lay(&Img::solid(1, 1, [10, 20, 30, 255]), 3, 3, 1.0);
        assert_eq!(bg.at(3, 3), [10, 20, 30, 255]);
        let mut half = Img::solid(2, 2, [0, 0, 0, 255]);
        half.lay(&Img::solid(2, 2, [255, 255, 255, 255]), 0, 0, 0.5);
        assert_eq!(half.at(0, 0), [188, 188, 188, 255]);   // 빛이 절반이면 값은 188
        half.lay(&Img::solid(2, 2, [9, 9, 9, 255]), 0, 0, 0.0);
        half.lay(&Img::solid(2, 2, [9, 9, 9, 255]), 5, 5, 1.0);
        assert_eq!(half.at(1, 1), [188, 188, 188, 255]);
        // 비치는 바탕 위에 얹으면 알파도 합쳐진다.
        let mut clear = Img::new(2, 1);
        clear.lay(&Img::solid(1, 1, rgba(1.0, 0.0, 0.0, 0.5)), 0, 0, 1.0);
        assert_eq!(clear.at(0, 0), [128, 0, 0, 128]);
        clear.lay(&Img::solid(1, 1, rgba(1.0, 0.0, 0.0, 0.5)), 0, 0, 1.0);
        assert_eq!(clear.at(0, 0), [192, 0, 0, 192]);
        assert_eq!(clear.at(1, 0), [0, 0, 0, 0]);
        // 어둡게·섞기·색 바꾸기도 빛의 양으로.
        let white = Img::solid(2, 2, [255, 255, 255, 255]);
        assert_eq!(white.dimmed(0.5).at(0, 0), [188, 188, 188, 255]);
        assert_eq!(white.dimmed(1.0).at(0, 0), [255, 255, 255, 255]);
        assert_eq!(white.dimmed(0.0).at(0, 0), [0, 0, 0, 255]);
        let black = Img::solid(2, 2, [0, 0, 0, 255]);
        assert_eq!(black.mixed(&white, 0.5).at(1, 1), [188, 188, 188, 255]);
        assert_eq!(black.mixed(&white, 1.0).at(1, 1), [255, 255, 255, 255]);
        assert_eq!(black.mixed(&white, 0.0).at(1, 1), [0, 0, 0, 255]);
        assert_eq!(white.recolor(|c| [c[0] * 0.5, c[1] * 2.0, -1.0]).at(0, 0), [188, 255, 0, 255]);
        let gray = Img::solid(2, 2, [200, 40, 90, 255]).mono().at(0, 0);
        assert!(gray[0] == gray[1] && gray[1] == gray[2] && gray[3] == 255);
        // 큰 그림은 여러 코어로 나눠 계산해도 결과가 같다.
        let mut big = Img::solid(1024, 600, [10, 200, 90, 255]);
        for (i, p) in big.px.chunks_exact_mut(4).enumerate() { p[0] = (i % 251) as u8; }
        let (a, b) = (big.dimmed(0.4), big.recolor(|c| [c[0] * 0.4, c[1] * 0.4, c[2] * 0.4]));
        assert_eq!(a, b);
        assert_eq!(a.at(1023, 599)[1], light().enc(light().lin[200] * 0.4));
    }

    #[test]
    fn 흐려도_평균은_같다() {
        let mut i = Img::solid(40, 40, [0, 0, 0, 255]);
        for y in 10..30 { for x in 10..30 { i.px[(y * 40 + x) * 4] = 200; } }
        for s in [1.0, 2.5, 9.0] {
            let b = i.blurred(s);
            assert_eq!((b.w, b.h), (40, 40));
            // 빛의 양으로 흐리므로, 빛의 양의 합이 그대로다.
            let sum = |x: &Img| x.px.iter().step_by(4).map(|&v| light().lin[v as usize] as f64).sum::<f64>();
            let (m0, m1) = (sum(&i), sum(&b));
            // 크게 흐리면 빛이 그림 밖으로 조금 나간다.
            assert!((m0 - m1).abs() / m0 < if s > 5.0 { 0.12 } else { 0.06 }, "sigma {s}: {m0} {m1}");
            assert!(b.at(10, 10)[0] > 20 && b.at(10, 10)[0] < 180, "경계가 부드러워진다");
            assert!(b.px.chunks_exact(4).all(|p| p[3] == 255));
        }
        let m = blur_mask(&[0, 0, 255, 0, 0], 5, 1, 1.0);
        assert!(m[2] < 255 && m[1] > 0 && m[1] == m[3]);
        assert_eq!(boxes(0.2), [0, 0, 0]);
    }

    #[test]
    fn 그림_파일로_바꾼다() {
        let i = Img::solid(32, 16, [200, 30, 30, 255]);
        let j = i.jpeg(80).unwrap();
        assert_eq!(&j[..2], &[0xFF, 0xD8]);
        assert!(i.data_url(70).unwrap().starts_with("data:image/jpeg;base64,"));
        let mut clear = i.clone();
        clear.px[3] = 0;
        assert!(clear.data_url(70).unwrap().starts_with("data:image/png;base64,"));
        // PNG로 썼다가 읽으면 같다.
        let half = Img::solid(3, 3, rgba(1.0, 0.0, 0.0, 0.5));
        let f = std::env::temp_dir().join(format!("duocut-img-{}.png", std::process::id()));
        std::fs::write(&f, half.png().unwrap()).unwrap();
        let back = Img::open(&f.to_string_lossy()).unwrap();
        let _ = std::fs::remove_file(&f);
        assert_eq!((back.w, back.h), (3, 3));
        assert!((back.at(1, 1)[0] as i32 - 128).abs() <= 1 && back.at(1, 1)[3] == 128, "{:?}", back.at(1, 1));
        assert!(Img::open("/없는/그림.png").is_err());
        assert_eq!(Img::solid(100, 50, [1, 1, 1, 255]).fit(20).w, 20);
        assert_eq!(Img::solid(100, 50, [1, 1, 1, 255]).fit(20).h, 10);
        assert_eq!(Img::solid(2, 1, [255, 255, 255, 255]).gray(), vec![255, 255]);
        assert!(Img::new(70_000, 1).jpeg(80).is_err());
    }

    /// 파일로 썼다가 연다.
    fn reopen(name: &str, data: &[u8]) -> Res<(Img, (usize, usize))> {
        let f = std::env::temp_dir().join(format!("duocut-odd-{}-{name}", std::process::id()));
        std::fs::write(&f, data).unwrap();
        let r = Img::load(&f.to_string_lossy());
        let _ = std::fs::remove_file(&f);
        r
    }
    /// 방향을 적은 JPEG. 왼쪽 위 빨강, 오른쪽 위 초록, 왼쪽 아래 파랑, 오른쪽 아래 흰색(32×16).
    fn photo(orientation: u8) -> Vec<u8> {
        use image::ImageEncoder;
        let c = |x: u32, y: u32| match (x < 16, y < 8) { (true, true) => [220, 30, 30], (false, true) => [30, 200, 30], (true, false) => [30, 30, 220], _ => [250, 250, 250] };
        let i = image::RgbImage::from_fn(32, 16, |x, y| image::Rgb(c(x, y)));
        // EXIF: 작은 수부터(II), 항목 하나(0x0112 = 방향, 16비트 하나).
        let exif = [b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".as_slice(), &[orientation, 0, 0, 0, 0, 0, 0, 0]].concat();
        let mut out = vec![];
        let mut e = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 95);
        e.set_exif_metadata(exif).unwrap();
        e.write_image(&i, 32, 16, image::ExtendedColorType::Rgb8).unwrap();
        out
    }

    #[test]
    fn 휴대폰_사진은_바로_세운다() {
        // 네 귀퉁이(왼쪽 위, 오른쪽 위, 왼쪽 아래, 오른쪽 아래)의 색으로 방향을 안다.
        let look = |o: u8| {
            let (i, size) = reopen(&format!("turn{o}.jpg"), &photo(o)).unwrap();
            assert_eq!((i.w, i.h), size);
            let name = |p: Rgba| match p { [r, g, b, _] if r > 200 && g > 200 && b > 200 => 'W', [r, ..] if r > 150 => 'R', [_, g, ..] if g > 150 => 'G', _ => 'B' };
            (size, [(3, 3), (i.w - 4, 3), (3, i.h - 4), (i.w - 4, i.h - 4)].map(|(x, y)| name(i.at(x, y))).iter().collect::<String>())
        };
        for (o, size, corners) in [(1, (32, 16), "RGBW"), (2, (32, 16), "GRWB"), (3, (32, 16), "WBGR"), (4, (32, 16), "BWRG"), (5, (16, 32), "RBGW"), (6, (16, 32), "BRWG"), (7, (16, 32), "WGBR"), (8, (16, 32), "GWRB")] {
            assert_eq!(look(o), (size, corners.to_string()), "방향 {o}");
        }
    }

    #[test]
    fn 이상한_그림은_오류로_끝난다() {
        let png = { let mut i = Img::solid(200, 100, [10, 200, 90, 255]); for (n, p) in i.px.chunks_exact_mut(4).enumerate() { p[0] = (n * 31 % 251) as u8; } i.png().unwrap() };
        assert_eq!(reopen("good.png", &png).unwrap().1, (200, 100));
        // 중간에 잘린 그림, 그림이 아닌 것, 빈 파일.
        assert!(reopen("cut.png", &png[..png.len() / 2]).unwrap_err().starts_with("그림을 읽지 못했습니다"));
        for name in ["text.png", "text.jpg", "text.gif", "text.webp", "text.bmp"] { assert!(reopen(name, "그림이 아닙니다".as_bytes()).is_err(), "{name}"); assert!(reopen(name, b"").is_err(), "{name}"); }
        // 머리글에만 어마어마한 크기를 적은 작은 파일. 메모리를 잡기 전에 그만둔다.
        let crc = |d: &[u8]| !d.iter().fold(!0u32, |c, b| (0..8).fold(c ^ *b as u32, |c, _| if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 }));
        let head = |side: u32, color: u8| {
            let mut d = png.clone();
            d[16..20].copy_from_slice(&side.to_be_bytes()); d[20..24].copy_from_slice(&side.to_be_bytes()); d[25] = color;
            let c = crc(&d[12..29]);
            d[29..33].copy_from_slice(&c.to_be_bytes());
            d
        };
        // 흑백 4억 화소(0번 색)는 푼 것만 보면 400MB지만 색 그림으로 바꾸면 1.6GB다.
        let (huge, gray) = (head(60000, 6), head(20000, 0));
        let mut jpg = photo(1);
        let at = jpg.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
        jpg[at + 5..at + 9].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
        let gif = [b"GIF89a".as_slice(), &[0xFF, 0xFF, 0xFF, 0xFF, 0x80, 0, 0, 255, 0, 0, 0, 0, 255], b",\0\0\0\0\x02\0\x01\0\0\x02\x02\x44\x0a\0;"].concat();
        let mut bmp = vec![0u8; 58];
        bmp[..2].copy_from_slice(b"BM"); bmp[10] = 54; bmp[14] = 40; bmp[26] = 1; bmp[28] = 24;
        bmp[18..22].copy_from_slice(&60000u32.to_le_bytes()); bmp[22..26].copy_from_slice(&60000u32.to_le_bytes());
        for (name, data) in [("huge.png", &huge), ("gray.png", &gray), ("huge.jpg", &jpg), ("huge.gif", &gif), ("huge.bmp", &bmp)] {
            let began = std::time::Instant::now();
            assert!(reopen(name, data).unwrap_err().starts_with("너무 큰 그림"), "{name}: {:?}", reopen(name, data).unwrap_err());
            assert!(began.elapsed().as_secs_f64() < 2.0, "{name}");
        }
    }

    /// 앱은 이 목록으로 받을 그림을 가린다. 적힌 것은 정말 모두 열려야 한다.
    #[test]
    fn 받는다고_적은_그림은_모두_열린다() {
        let i = image::RgbImage::from_pixel(40, 20, image::Rgb([200, 60, 30]));
        for ext in crate::soft::media::PICTURES {
            let mut out = std::io::Cursor::new(vec![]);
            i.write_to(&mut out, image::ImageFormat::from_extension(ext).unwrap()).unwrap();
            let (o, size) = reopen(&format!("모양.{ext}"), out.get_ref()).unwrap_or_else(|e| panic!("{ext}: {e}"));
            assert!(size == (40, 20) && o.at(20, 10)[0].abs_diff(200) < 6 && o.at(20, 10)[2].abs_diff(30) < 6, "{ext}: {:?}", o.at(20, 10));
        }
    }

    #[test]
    fn 움직이는_그림은_첫_장을_쓴다() {
        let mut out = vec![];
        {
            let mut e = image::codecs::gif::GifEncoder::new(&mut out);
            for c in [[250, 0, 0, 255], [0, 250, 0, 255], [0, 0, 250, 255]] { e.encode_frame(image::Frame::new(image::RgbaImage::from_pixel(20, 10, image::Rgba(c)))).unwrap(); }
        }
        let (i, size) = reopen("moving.gif", &out).unwrap();
        assert_eq!(size, (20, 10));
        assert!(i.at(10, 5)[0] > 200 && i.at(10, 5)[1] < 40, "{:?}", i.at(10, 5));
    }

    #[test]
    fn 큰_사진은_줄여서_연다() {
        // 왼쪽 절반은 빨강, 오른쪽 절반은 파랑. (세로는 짧게 했다. 천3백만 화소로 하면 개발용 빌드에서 1분 넘게 걸린다)
        let (w, h) = (4200usize, 525usize);
        let row: Vec<u8> = (0..w).flat_map(|x| if x < w / 2 { [200, 30, 30] } else { [30, 30, 200] }).collect();
        let mut data = vec![];
        jpeg_encoder::Encoder::new(&mut data, 80).encode(&row.repeat(h), w as u16, h as u16, jpeg_encoder::ColorType::Rgb).unwrap();
        let (i, size) = reopen("big.jpg", &data).unwrap();
        assert_eq!(size, (w, h));
        assert_eq!((i.w, i.h), (4096, 512));
        assert!(i.at(100, 100)[0] > 180 && i.at(4000, 500)[2] > 180);
    }

    #[test]
    fn 화면보다_훨씬_크게_놓아도_보이는_만큼만_만든다() {
        let mut top = Img::solid(6, 3, [255, 0, 0, 255]);
        for y in 0..3 { for x in 3..6 { top.px[(y * 6 + x) * 4..][..4].copy_from_slice(&[0, 0, 255, 255]); } }
        // 통째로 키운 것과 보이는 부분만 키운 것이 같다.
        for (x, y, w, h) in [(-13.0, -4.0, 60.0, 30.0), (5.0, 3.0, 7.0, 20.0), (-3.0, 10.0, 6.0, 30.0), (2.0, 2.0, 6.0, 3.0), (10.0, -50.0, 3.0, 90.0)] {
            let (mut a, mut b) = (Img::solid(20, 16, [9, 9, 9, 255]), Img::solid(20, 16, [9, 9, 9, 255]));
            a.lay_sized(&top, x, y, w, h, 0.7);
            b.lay(&top.scaled(w as usize, h as usize), x as i64, y as i64, 0.7);
            assert_eq!(a, b, "{x} {y} {w} {h}");
            a.place(&top, x, y, w, h, 1.0);
            b.over(&top.scaled(w as usize, h as usize), x as i64, y as i64, 1.0);
            assert_eq!(a, b, "{x} {y} {w} {h}");
        }
        // 통째로 만들면 40TB인 크기. 왼쪽의 빨간 곳과 오른쪽의 파란 곳을 차례로 본다.
        let mut a = Img::solid(20, 16, [9, 9, 9, 255]);
        a.lay_sized(&top, -1_000_000.0, -1_000_000.0, 4_000_000.0, 2_500_000.0, 1.0);
        assert_eq!((a.at(0, 0), a.at(19, 15)), ([255, 0, 0, 255], [255, 0, 0, 255]));
        a.lay_sized(&top, -3_000_000.0, -1_000_000.0, 4_000_000.0, 2_500_000.0, 1.0);
        assert_eq!((a.at(0, 0), a.at(19, 15)), ([0, 0, 255, 255], [0, 0, 255, 255]));
        a.lay_sized(&top, 100.0, 0.0, 4_000_000.0, 2_500_000.0, 1.0);   // 완전히 밖
        assert_eq!(a.at(2, 8), [0, 0, 255, 255]);
    }
}
