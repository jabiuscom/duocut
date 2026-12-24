//! 목소리 다듬기와 바꾸기: 잡음 줄이기, 또렷하게, 크기 맞추기, 목소리 효과. 이 컴퓨터에서 계산하고, 인터넷도 다른 프로그램도 쓰지 않는다.
//! 긴 녹화도 메모리를 조금만 쓰도록 30초씩 나눠 하고, 이음매는 앞뒤를 조금 더 계산해 겹쳐 잇는다. 결과의 길이는 원래와 같다.
use std::{collections::VecDeque, f64::consts::PI, fs::File, io::{BufWriter, Read, Seek, SeekFrom, Write}, path::Path};

pub const RATE: usize = 48000;
/// 목소리 효과의 이름과 화면에 보일 말
pub const EFFECTS: [(&str, &str); 10] = [("deep", "낮게"), ("high", "높게"), ("chipmunk", "다람쥐"), ("monster", "괴물"), ("robot", "로봇"), ("whisper", "속삭임"), ("phone", "전화기"), ("megaphone", "확성기"), ("echo", "메아리"), ("cave", "동굴")];
/// 크기를 맞출 때의 목표(LUFS). 유튜브 같은 곳이 이보다 큰 소리를 줄여서 튼다고 알려진 값이다.
pub const TARGET: f64 = -14.0;
const CEILING: f32 = 0.89;   // -1dB. 압축하면 꼭대기가 조금 넘쳐서 여유를 둔다

/// 어떻게 바꿀지
#[derive(Clone, Debug, Default, PartialEq)]
pub struct How { pub denoise: bool, pub clear: bool, pub even: bool, pub effect: Option<String> }

// ── 셈 도구 ──

/// 길이가 2의 거듭제곱인 푸리에 변환
struct Fft { n: usize, w: Vec<(f32, f32)> }
impl Fft {
    fn new(n: usize) -> Fft { Fft { n, w: (0..n / 2).map(|i| { let a = -2.0 * PI * i as f64 / n as f64; (a.cos() as f32, a.sin() as f32) }).collect() } }
    fn run(&self, x: &mut [(f32, f32)], back: bool) {
        let (n, bits) = (self.n, self.n.trailing_zeros());
        for i in 0..n { let j = i.reverse_bits() >> (usize::BITS - bits); if i < j { x.swap(i, j); } }
        let mut size = 2;
        while size <= n {
            let (half, step) = (size / 2, n / size);
            for part in x.chunks_exact_mut(size) {
                let (a, b) = part.split_at_mut(half);
                for k in 0..half {
                    let (c, mut s) = self.w[k * step];
                    if back { s = -s; }
                    let t = (b[k].0 * c - b[k].1 * s, b[k].0 * s + b[k].1 * c);
                    (b[k], a[k]) = ((a[k].0 - t.0, a[k].1 - t.1), (a[k].0 + t.0, a[k].1 + t.1));
                }
            }
            size *= 2;
        }
        if back { let k = 1.0 / n as f32; for v in x { v.0 *= k; v.1 *= k; } }
    }
}
fn window(n: usize) -> Vec<f32> { (0..n).map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / n as f64).cos()).sqrt() as f32).collect() }
/// 짧게 겹쳐 잘라 주파수로 바꾸고, f가 고친 것을 다시 소리로 잇는다. f는 (0 ~ n/2번 칸)만 고치면 된다.
fn spectral(x: &[f32], n: usize, hop: usize, mut f: impl FnMut(&mut [(f32, f32)])) -> Vec<f32> {
    let (fft, w) = (Fft::new(n), window(n));
    let (mut out, mut sum, mut b) = (vec![0f32; x.len() + n], vec![0f32; x.len() + n], vec![(0f32, 0f32); n]);
    let mut at = -(n as i64) + hop as i64;
    while at < x.len() as i64 {
        for i in 0..n { let j = at + i as i64; b[i] = (if j >= 0 && j < x.len() as i64 { x[j as usize] * w[i] } else { 0.0 }, 0.0); }
        fft.run(&mut b, false);
        f(&mut b[..=n / 2]);
        for i in 1..n / 2 { b[n - i] = (b[i].0, -b[i].1); }
        b[0].1 = 0.0; b[n / 2].1 = 0.0;
        fft.run(&mut b, true);
        for i in 0..n { let j = at + i as i64; if j >= 0 { out[j as usize] += b[i].0 * w[i]; sum[j as usize] += w[i] * w[i]; } }
        at += hop as i64;
    }
    out.truncate(x.len());
    for (v, s) in out.iter_mut().zip(&sum) { if *s > 1e-3 { *v /= s; } }
    out
}

/// 이차 거르개
#[derive(Clone)]
struct Biquad { b: [f64; 3], a: [f64; 2], z: [f64; 2] }
impl Biquad {
    fn raw(b: [f64; 3], a: [f64; 2]) -> Biquad { Biquad { b, a, z: [0.0; 2] } }
    fn of(b: [f64; 3], a: [f64; 3]) -> Biquad { Biquad::raw(b.map(|v| v / a[0]), [a[1] / a[0], a[2] / a[0]]) }
    fn turn(hz: f64, q: f64) -> (f64, f64) { let w = 2.0 * PI * hz / RATE as f64; (w.cos(), w.sin() / (2.0 * q)) }
    fn high(hz: f64, q: f64) -> Biquad { let (c, k) = Biquad::turn(hz, q); Biquad::of([(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0], [1.0 + k, -2.0 * c, 1.0 - k]) }
    fn low(hz: f64, q: f64) -> Biquad { let (c, k) = Biquad::turn(hz, q); Biquad::of([(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0], [1.0 + k, -2.0 * c, 1.0 - k]) }
    fn bell(hz: f64, q: f64, db: f64) -> Biquad { let ((c, k), g) = (Biquad::turn(hz, q), 10f64.powf(db / 40.0)); Biquad::of([1.0 + k * g, -2.0 * c, 1.0 - k * g], [1.0 + k / g, -2.0 * c, 1.0 - k / g]) }
    #[inline]
    fn go(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z = [self.b[1] * x - self.a[0] * y + self.z[1], self.b[2] * x - self.a[1] * y];
        y
    }
    fn all(mut self, x: &mut [f32]) { for v in x { *v = self.go(*v as f64) as f32; } }
}

/// 들리는 크기(LUFS, ITU-R BS.1770)를 조금씩 받아 가며 잰다. ch개 채널이 번갈아 든 소리를 받는다.
/// 한 채널짜리는 양쪽 귀에 똑같이 나오는 것으로 보고 잰다(영상에서 그렇게 나온다).
pub struct Meter { ch: usize, k: Vec<[Biquad; 2]>, sum: f64, n: usize, bins: Vec<f64>, pub peak: f32 }
impl Meter {
    pub fn new(ch: usize) -> Meter {
        let one = [Biquad::raw([1.53512485958697, -2.69169618940638, 1.19839281085285], [-1.69065929318241, 0.73248077421585]), Biquad::raw([1.0, -2.0, 1.0], [-1.99004745483398, 0.99007225036621])];
        Meter { ch: ch.max(1), k: vec![one; ch.max(1)], sum: 0.0, n: 0, bins: vec![], peak: 0.0 }
    }
    pub fn put(&mut self, x: &[f32]) {
        for f in x.chunks_exact(self.ch) {
            for (v, k) in f.iter().zip(&mut self.k) { self.peak = self.peak.max(v.abs()); let y = k[0].go(*v as f64); let y = k[1].go(y); self.sum += y * y; }
            self.n += 1;
            if self.n == RATE / 10 { self.bins.push(self.sum / self.n as f64 * if self.ch == 1 { 2.0 } else { 1.0 }); (self.sum, self.n) = (0.0, 0); }
        }
    }
    /// 잰 값. 0.4초가 안 되거나 조용하기만 하면 None.
    pub fn loudness(&self) -> Option<f64> {
        let db = |p: f64| -0.691 + 10.0 * p.max(1e-20).log10();
        let blocks: Vec<f64> = self.bins.windows(4).map(|w| w.iter().sum::<f64>() / 4.0).filter(|p| db(*p) > -70.0).collect();
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        if blocks.is_empty() { return None; }
        let gate = db(mean(&blocks)) - 10.0;
        let loud: Vec<f64> = blocks.into_iter().filter(|p| db(*p) > gate).collect();
        (!loud.is_empty()).then(|| db(mean(&loud)))
    }
}

/// 넘치는 꼭대기를 앞을 조금 내다보고 부드럽게 누른다. 결과는 꼭 CEILING 안에 든다.
struct Limiter { gain: f32, hold: VecDeque<f32>, near: VecDeque<(usize, f32)>, past: VecDeque<f32>, sum: f64, rel: f32, n: usize }
impl Limiter {
    const AHEAD: usize = 240;
    fn new(gain: f32) -> Limiter { Limiter { gain, hold: VecDeque::new(), near: VecDeque::new(), past: VecDeque::from(vec![1.0; Self::AHEAD]), sum: Self::AHEAD as f64, rel: 1.0, n: 0 } }
    /// 하나를 넣으면 AHEAD개 앞의 것이 나온다.
    fn put(&mut self, x: f32) -> Option<f32> {
        let (x, i) = (x * self.gain, self.n);
        self.n += 1;
        let need = if x.abs() > CEILING { CEILING / x.abs() } else { 1.0 };
        while self.near.back().is_some_and(|b| b.1 >= need) { self.near.pop_back(); }
        self.near.push_back((i, need));
        self.hold.push_back(x);
        if self.hold.len() <= Self::AHEAD { return None; }
        while self.near.front().is_some_and(|f| f.0 + Self::AHEAD < i) { self.near.pop_front(); }
        self.rel = (self.rel + (1.0 - self.rel) * 2e-4).min(self.near.front().map_or(1.0, |f| f.1));
        self.past.push_back(self.rel); self.sum += self.rel as f64;
        self.sum -= self.past.pop_front().unwrap() as f64;
        let y = self.hold.pop_front()? * (self.sum / Self::AHEAD as f64) as f32;
        Some(y.clamp(-CEILING, CEILING))
    }
}

// ── 다듬기 ──

const N: usize = 2048;
/// 조용한 곳에서 배운 잡음의 모양(주파수 칸마다의 힘)
struct Hiss(Vec<f32>);
/// 잡음을 줄인다. 말과 잡음의 비를 앞 순간의 것과 섞어 어림해서(Ephraim-Malah), 물방울 같은 소리가 남지 않게 한다. 다 지우지는 않는다. 다 지우면 뒤가 뚝뚝 끊겨 들린다.
fn denoise(x: &[f32], hiss: &Hiss) -> Vec<f32> {
    let mut was = vec![1f32; N / 2 + 1];
    spectral(x, N, N / 4, |b| for ((v, n), was) in b.iter_mut().zip(&hiss.0).zip(&mut was) {
        let post = (v.0 * v.0 + v.1 * v.1) / n.max(1e-12);
        let prior = 0.96 * *was + 0.04 * (post - 1.0).max(0.0);
        let g = prior / (1.0 + prior);
        *was = g * g * post;
        let g = g.max(0.08);
        v.0 *= g; v.1 *= g;
    })
}
/// 웅웅거림을 걷고, 말의 또렷한 높이를 조금 키우고, 큰 말과 작은 말의 차이를 줄인다. loud는 이 소리의 크기(LUFS).
fn clear(x: &mut [f32], loud: f64) {
    for f in [Biquad::high(80.0, 0.707), Biquad::bell(300.0, 1.0, -2.0), Biquad::bell(3500.0, 0.8, 3.0), Biquad::bell(9000.0, 0.7, 1.5)] { f.all(x); }
    let (from, mut env) = (10f64.powf((loud + 1.0) / 20.0), 0.0f64);
    let (up, down) = (1.0 - (-1.0 / (0.005 * RATE as f64)).exp(), 1.0 - (-1.0 / (0.12 * RATE as f64)).exp());
    for v in x {
        let a = (*v as f64).abs();
        env += (a - env) * if a > env { up } else { down };
        if env > from { *v *= (env / from).powf(-0.6) as f32; }
    }
}
/// 높이는 그대로 두고 길이를 r배로. 비슷한 자리끼리 겹친다(WSOLA). 끝에 조금 남는다.
fn stretch(src: &[f32], r: f64) -> Vec<f32> {
    const W: usize = 2048; const H: usize = W / 2; const SEEK: i64 = 600;
    let at = |i: i64| if i >= 0 && (i as usize) < src.len() { src[i as usize] } else { 0.0 };
    let long = (src.len() as f64 * r) as usize + W;
    let (mut out, mut last) = (vec![0f32; long + W], 0i64);
    let win: Vec<f32> = (0..W).map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / W as f64).cos()) as f32).collect();
    let mut k = 0usize;
    while k * H < long {
        let want = (k as f64 * H as f64 / r) as i64;
        let mut best = want;
        if k > 0 {
            let next: Vec<f32> = (0..H as i64).step_by(8).map(|i| at(last + H as i64 + i)).collect();   // 바로 앞의 것을 그대로 이었으면 나왔을 소리
            let score = |p: i64| { let (mut a, mut e) = (0f32, 1e-6f32); for (j, n) in next.iter().enumerate() { let v = at(p + j as i64 * 8); a += v * n; e += v * v; } a / e.sqrt() };
            let find = |lo: i64, hi: i64, step: usize| (lo..=hi).step_by(step).map(|p| (p, score(p))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
            best = find(want - SEEK, want + SEEK, 8);
            best = find(best - 7, best + 7, 1);
        }
        for i in 0..W { out[k * H + i] += at(best + i as i64) * win[i]; }
        last = best; k += 1;
    }
    out
}
/// 길이는 그대로 두고 높이를 r배로. 길이를 r배로 늘린 다음 그만큼 빨리 읽는다.
fn pitch(x: &[f32], r: f64) -> Vec<f32> {
    let mut src = x.to_vec();
    if r > 1.0 { Biquad::low(20000.0 / r, 0.707).all(&mut src); }
    let out = stretch(&src, r);
    (0..x.len()).map(|i| {
        let p = i as f64 * r; let (j, f) = (p as usize, p.fract() as f32);
        let g = |k: usize| out.get(k).copied().unwrap_or(0.0);
        let (a, b, c, d) = (if j > 0 { g(j - 1) } else { 0.0 }, g(j), g(j + 1), g(j + 2));
        b + 0.5 * f * (c - a + f * (2.0 * a - 5.0 * b + 4.0 * c - d + f * (3.0 * (b - c) + d - a)))
    }).collect()
}
fn band(x: &mut [f32], lo: f64, hi: f64) { for f in [Biquad::high(lo, 0.707), Biquad::high(lo, 0.707), Biquad::low(hi, 0.707), Biquad::low(hi, 0.707)] { f.all(x); } }
/// 조금 뒤에 작게 다시 들리는 소리들(초, 크기)
fn repeat(x: &[f32], taps: &[(f64, f32)]) -> Vec<f32> {
    let mut out = x.to_vec();
    for (t, g) in taps { let d = (t * RATE as f64) as usize; for i in d..x.len() { out[i] += x[i - d] * g; } }
    out
}
/// 넓은 동굴의 울림
fn cave(x: &[f32]) -> Vec<f32> {
    let mut wet = vec![0f32; x.len()];
    for ms in [43.7, 53.1, 61.3, 71.9] {
        let d = (ms * RATE as f64 / 1000.0) as usize;
        let (g, mut line, mut dull) = (10f64.powf(-3.0 * ms / 1000.0 / 1.7) as f32, vec![0f32; d], 0f32);
        for (i, v) in x.iter().enumerate() { let y = line[i % d]; dull += (y - dull) * 0.45; line[i % d] = v + dull * g; wet[i] += y * 0.3; }
    }
    for ms in [5.3, 1.9] {
        let d = (ms * RATE as f64 / 1000.0) as usize;
        let mut line = vec![0f32; d];
        for (i, v) in wet.iter_mut().enumerate() { let y = line[i % d]; let s = *v + y * 0.7; line[i % d] = s; *v = y - s * 0.7; }
    }
    x.iter().zip(&wet).map(|(a, b)| a * 0.8 + b * 0.55).collect()
}
/// 효과 하나를 건다. at은 이 토막이 파일에서 시작하는 자리(표본). 모르는 이름이면 그대로 둔다.
fn effect(mut x: Vec<f32>, name: &str, at: i64) -> Vec<f32> {
    match name {
        "deep" => pitch(&x, 0.8), "high" => pitch(&x, 1.28), "chipmunk" => pitch(&x, 1.75), "monster" => { let mut y = pitch(&x, 0.6); for v in &mut y { *v = (*v * 1.6).tanh() / 1.3; } y }
        // 소리의 결만 남기고 높낮이를 하나로 고정한다. 겹치는 간격이 그대로 음높이(110Hz)가 된다. 토막마다 같은 박자에서 시작하게 앞을 맞춘다.
        "robot" => { let hop = RATE / 110; let skip = at.rem_euclid(hop as i64) as usize; let mut y = vec![0.0; skip]; y.append(&mut x); spectral(&y, 1024, hop, |b| for v in b { *v = ((v.0 * v.0 + v.1 * v.1).sqrt(), 0.0); }).split_off(skip) }
        "whisper" => { let mut r = 0x9E3779B97F4A7C15u64 ^ at as u64; spectral(&x, 512, 128, |b| for v in b { r ^= r << 13; r ^= r >> 7; r ^= r << 17; let (m, p) = ((v.0 * v.0 + v.1 * v.1).sqrt(), (r >> 40) as f32 / (1u64 << 24) as f32 * 2.0 * PI as f32); *v = (m * p.cos(), m * p.sin()); }) }
        "phone" => { band(&mut x, 350.0, 3200.0); for v in &mut x { *v = (*v * 2.0).tanh() * 0.6; } x }
        "megaphone" => { band(&mut x, 500.0, 4200.0); for v in &mut x { *v = (*v * 6.0).tanh() * 0.4; } repeat(&x, &[(0.09, 0.22)]) }
        "echo" => repeat(&x, &[(0.28, 0.45), (0.56, 0.22), (0.84, 0.11), (1.12, 0.05)]),
        "cave" => cave(&x),
        _ => x,
    }
}

// ── 파일 하나를 통째로 ──

/// 머리글 없는 소리 파일(48kHz, f32, ch개 채널이 번갈아). 한 채널로 모아 읽는다.
struct Raw { file: File, ch: usize, len: usize }
impl Raw {
    fn open(path: &Path, ch: usize) -> std::io::Result<Raw> { let file = File::open(path)?; let len = file.metadata()?.len() as usize / 4 / ch; Ok(Raw { file, ch, len }) }
    /// from번째부터 n개. 파일 밖은 0이다.
    fn read(&mut self, from: i64, n: usize) -> std::io::Result<Vec<f32>> {
        let mut out = vec![0f32; n];
        let (a, b) = (from.clamp(0, self.len as i64), (from + n as i64).clamp(0, self.len as i64));
        if b <= a { return Ok(out); }
        let mut d = vec![0u8; (b - a) as usize * 4 * self.ch];
        self.file.seek(SeekFrom::Start(a as u64 * 4 * self.ch as u64))?;
        self.file.read_exact(&mut d)?;
        for (o, f) in out[(a - from) as usize..].iter_mut().zip(d.chunks_exact(4 * self.ch)) {
            let s: f32 = f.chunks_exact(4).map(|b| { let v = f32::from_le_bytes([b[0], b[1], b[2], b[3]]); if v.is_finite() { v.clamp(-16.0, 16.0) } else { 0.0 } }).sum();
            *o = s / self.ch as f32;
        }
        Ok(out)
    }
}
/// 16비트 wav를 앞에서부터 쓴다.
pub struct Wav { f: BufWriter<File> }
impl Wav {
    /// frames: 채널 하나의 표본 수. wav는 4GB를 넘을 수 없다.
    pub fn new(path: &Path, ch: usize, frames: usize) -> std::io::Result<Wav> {
        let size = u32::try_from(frames * ch * 2).ok().filter(|n| *n < u32::MAX - 36).ok_or_else(|| std::io::Error::other("소리가 너무 깁니다"))?;
        let mut f = BufWriter::new(File::create(path)?);
        f.write_all(b"RIFF")?; f.write_all(&(36 + size).to_le_bytes())?; f.write_all(b"WAVEfmt ")?; f.write_all(&16u32.to_le_bytes())?; f.write_all(&1u16.to_le_bytes())?; f.write_all(&(ch as u16).to_le_bytes())?;
        f.write_all(&(RATE as u32).to_le_bytes())?; f.write_all(&((RATE * ch * 2) as u32).to_le_bytes())?; f.write_all(&((ch * 2) as u16).to_le_bytes())?; f.write_all(&16u16.to_le_bytes())?; f.write_all(b"data")?; f.write_all(&size.to_le_bytes())?;
        Ok(Wav { f })
    }
    pub fn put(&mut self, x: f32) -> std::io::Result<()> { self.f.write_all(&((x.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()) }
    pub fn done(mut self) -> std::io::Result<()> { self.f.flush() }
}
const CHUNK: usize = RATE * 30;
fn chunks(len: usize) -> impl Iterator<Item = (usize, usize)> { (0..len).step_by(CHUNK).map(move |a| (a, CHUNK.min(len - a))) }

/// 조용한 곳(가장 작은 열에 하나)의 소리로 잡음의 모양을 배운다. 조용한 곳이 없으면(내내 말하거나 음악이면) None. 배운 것이 틀려서 말을 깎게 된다.
fn learn(raw: &mut Raw) -> std::io::Result<Option<Hiss>> {
    let power = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32;
    let mut all = vec![];
    for (a, n) in chunks(raw.len) { all.extend(raw.read(a as i64, n)?.chunks_exact(N).map(power)); }
    let mut some: Vec<f32> = all.iter().copied().filter(|p| *p > 1e-11).collect();   // 아예 소리가 없는 곳은 잡음이 아니라 빈 곳이다
    if some.len() < 10 { return Ok(None); }
    some.sort_by(f32::total_cmp);
    let (quiet, loud) = (some[some.len() / 10], some[some.len() * 9 / 10]);
    if loud < quiet * 8.0 { return Ok(None); }
    let (fft, w, mut sum, mut count) = (Fft::new(N), window(N), vec![0f64; N / 2 + 1], 0);
    for (a, n) in chunks(raw.len) {
        for x in raw.read(a as i64, n)?.chunks_exact(N) {
            let p = power(x);
            if p > quiet || p <= 1e-11 { continue; }
            let mut b: Vec<(f32, f32)> = x.iter().zip(&w).map(|(x, w)| (x * w, 0.0)).collect();
            fft.run(&mut b, false);
            for (s, v) in sum.iter_mut().zip(&b) { *s += (v.0 * v.0 + v.1 * v.1) as f64; }
            count += 1;
        }
    }
    Ok((count > 0).then(|| Hiss(sum.iter().map(|s| (s / count as f64 * 1.6) as f32).collect())))   // 가장 조용한 것만 골라 배워서 실제보다 조금 작다
}

/// src(머리글 없는 48kHz f32, ch개 채널)를 how대로 바꿔 to에 한 채널 wav로 쓴다. 길이는 그대로다. go는 진행(0~1)을 받고, 그만두려면 Err를 준다.
pub fn render(src: &Path, ch: usize, how: &How, to: &Path, go: &dyn Fn(f64) -> Result<(), String>) -> Result<(), String> {
    let why = |e: std::io::Error| format!("소리 파일을 다루지 못했습니다: {e}");
    let mut raw = Raw::open(src, ch.max(1)).map_err(why)?;
    if raw.len == 0 { return Err("소리가 비어 있습니다".into()); }
    let mut meter = Meter::new(1);
    for (a, n) in chunks(raw.len) { meter.put(&raw.read(a as i64, n).map_err(why)?); go(0.1 * a as f64 / raw.len as f64)?; }
    let loud = meter.loudness();
    let hiss = if how.denoise { learn(&mut raw).map_err(why)? } else { None };
    go(0.15)?;
    // 앞은 울림이 남을 만큼, 뒤는 겹쳐 셈할 만큼 더 읽는다.
    const PRE: usize = RATE * 5 / 2; const POST: usize = RATE / 2; const SEAM: usize = RATE / 50;
    let (len, part) = (raw.len, to.with_extension("part"));
    let made = (|| {
        let (mut out, mut m, mut tail) = (BufWriter::new(File::create(&part).map_err(why)?), Meter::new(1), Vec::<f32>::new());
        for (a, n) in chunks(len) {
            let from = a as i64 - PRE as i64;
            let mut x = raw.read(from, PRE + n + POST).map_err(why)?;
            if let Some(h) = &hiss { x = denoise(&x, h); }
            if how.clear { clear(&mut x, loud.unwrap_or(-24.0)); }
            if let Some(e) = &how.effect { x = effect(x, e, from); }
            for (i, t) in tail.iter().enumerate().take(n) { let k = i as f32 / SEAM as f32; x[PRE + i] = x[PRE + i] * k + t * (1.0 - k); }
            tail = x[PRE + n..PRE + n + SEAM].to_vec();
            m.put(&x[PRE..PRE + n]);
            for v in &x[PRE..PRE + n] { out.write_all(&v.to_le_bytes()).map_err(why)?; }
            go(0.15 + 0.75 * (a + n) as f64 / len as f64)?;
        }
        out.flush().map_err(why)?;
        drop(out);
        // 크기: 맞추라고 했으면 목표로, 아니면 원래 들리던 크기로 되돌린다. 거의 소리가 없는 것을 억지로 키우지는 않는다.
        let gain = match (m.loudness(), if how.even { Some(TARGET) } else { loud }) { (Some(now), Some(want)) => 10f64.powf((want - now).clamp(-30.0, 24.0) / 20.0), _ => 1.0 };
        let (mut raw, mut lim, mut wav) = (Raw::open(&part, 1).map_err(why)?, Limiter::new(gain as f32), Wav::new(to, 1, len).map_err(why)?);
        for (a, n) in chunks(len) { for v in raw.read(a as i64, n).map_err(why)? { if let Some(y) = lim.put(v) { wav.put(y).map_err(why)?; } } go(0.9 + 0.1 * a as f64 / len as f64)?; }
        for _ in 0..Limiter::AHEAD.min(len) { if let Some(y) = lim.put(0.0) { wav.put(y).map_err(why)?; } }
        wav.done().map_err(why)
    })();
    let _ = std::fs::remove_file(&part);
    if made.is_err() { let _ = std::fs::remove_file(to); }
    made
}
/// src를 높이는 그대로 두고 k배 빨리 읽은 것으로 만든다. 한 마디씩 하는 나레이션에 쓰므로 통째로 읽는다.
pub fn faster(src: &Path, ch: usize, k: f64, to: &Path) -> Result<(), String> {
    let why = |e: std::io::Error| format!("소리 파일을 다루지 못했습니다: {e}");
    let mut raw = Raw::open(src, ch.max(1)).map_err(why)?;
    if raw.len == 0 { return Err("소리가 비어 있습니다".into()); }
    let n = raw.len;
    let (x, len) = (stretch(&raw.read(0, n).map_err(why)?, 1.0 / k), (n as f64 / k) as usize);
    let made = (|| { let mut w = Wav::new(to, 1, len)?; for v in &x[..len] { w.put(*v)?; } w.done() })();
    made.map_err(|e| { let _ = std::fs::remove_file(to); why(e) })
}
/// src를 그대로 wav로 옮긴다(소리만 꺼내기).
pub fn copy(src: &Path, ch: usize, to: &Path) -> Result<(), String> {
    let why = |e: std::io::Error| format!("소리를 저장하지 못했습니다: {e}");
    let mut f = File::open(src).map_err(why)?;
    let frames = f.metadata().map_err(why)?.len() as usize / 4 / ch;
    if frames == 0 { return Err("소리가 비어 있습니다".into()); }
    let made = (|| { let (mut w, mut d) = (Wav::new(to, ch, frames)?, vec![0u8; 1 << 20]); let mut left = frames * ch * 4; while left > 0 { let n = left.min(d.len()); f.read_exact(&mut d[..n])?; for b in d[..n].chunks_exact(4) { w.put(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))?; } left -= n; } w.done() })();
    made.map_err(|e| { let _ = std::fs::remove_file(to); why(e) })
}
/// src의 크기(LUFS)와 꼭대기(dB)
pub fn measure(src: &Path, ch: usize) -> Result<Option<(f64, f64)>, String> {
    let why = |e: std::io::Error| format!("소리를 재지 못했습니다: {e}");
    let (mut f, mut m, mut d) = (File::open(src).map_err(why)?, Meter::new(ch), vec![0u8; ch * 4 * 48000]);
    loop {
        let mut n = 0;
        while n < d.len() { let k = f.read(&mut d[n..]).map_err(why)?; if k == 0 { break; } n += k; }
        if n == 0 { break; }
        m.put(&d[..n].chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect::<Vec<_>>());
    }
    Ok(m.loudness().map(|l| (l, 20.0 * m.peak.max(1e-6).log10() as f64)))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sine(hz: f64, amp: f64, sec: f64) -> Vec<f32> { (0..(sec * RATE as f64) as usize).map(|i| ((2.0 * PI * hz * i as f64 / RATE as f64).sin() * amp) as f32).collect() }
    /// 이 높이의 소리가 얼마나 들었는지(크기)
    fn has(x: &[f32], hz: f64) -> f64 { let (mut a, mut b) = (0.0, 0.0); for (i, v) in x.iter().enumerate() { let w = 2.0 * PI * hz * i as f64 / RATE as f64; a += *v as f64 * w.cos(); b += *v as f64 * w.sin(); } 2.0 * (a * a + b * b).sqrt() / x.len() as f64 }
    fn rms(x: &[f32]) -> f64 { (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt() }
    fn noise(n: usize, amp: f32) -> Vec<f32> { let mut r = 7u64; (0..n).map(|_| { r ^= r << 13; r ^= r >> 7; r ^= r << 17; ((r >> 40) as f32 / (1u64 << 23) as f32 - 1.0) * amp }).collect() }
    struct Room(std::path::PathBuf);
    impl Drop for Room { fn drop(&mut self) { for f in ["in.raw", "out.wav"] { let _ = std::fs::remove_file(self.0.join(f)); } let _ = std::fs::remove_dir(&self.0); } }
    fn through(name: &str, x: &[f32], how: &How) -> Vec<f32> {
        let r = Room(std::env::temp_dir().join(format!("duocut-voice-{name}{}-{}", x.len(), std::process::id())));
        std::fs::create_dir_all(&r.0).unwrap();
        std::fs::write(r.0.join("in.raw"), x.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>()).unwrap();
        render(&r.0.join("in.raw"), 1, how, &r.0.join("out.wav"), &|_| Ok(())).unwrap();
        assert!(!r.0.join("out.part").exists());
        std::fs::read(r.0.join("out.wav")).unwrap()[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32767.0).collect()
    }
    /// 말하다 쉬는 것처럼 1초마다 났다 멎는 소리
    fn talk(sec: usize) -> Vec<f32> { let mut x = sine(220.0, 0.2, sec as f64); for (a, b) in x.iter_mut().zip(sine(1760.0, 0.05, sec as f64)) { *a += b; } for (i, v) in x.iter_mut().enumerate() { if i / RATE % 2 == 1 { *v = 0.0; } } x }

    #[test]
    fn 크기를_규격대로_잰다() {
        // EBU Tech 3341의 첫 시험: 1kHz, -23dBFS를 두 채널에 넣으면 -23 LUFS.
        let x: Vec<f32> = sine(1000.0, 10f64.powf(-23.0 / 20.0), 20.0).into_iter().flat_map(|v| [v, v]).collect();
        let mut m = Meter::new(2); m.put(&x);
        assert!((m.loudness().unwrap() + 23.0).abs() < 0.1, "{:?}", m.loudness());
        // 뒤에 조용한 곳이 길게 있어도 재는 값은 거의 그대로다(문턱).
        m.put(&vec![0.0; RATE * 2 * 20]);
        assert!((m.loudness().unwrap() + 23.0).abs() < 0.15);
        let mut one = Meter::new(1); one.put(&sine(1000.0, 10f64.powf(-23.0 / 20.0), 5.0));
        assert!((one.loudness().unwrap() + 23.0).abs() < 0.1, "한 채널은 양쪽에서 나오는 것으로 잰다");
        assert_eq!(Meter::new(1).loudness(), None);
    }
    #[test]
    fn 크기를_맞추고_넘치지_않는다() {
        for amp in [0.02, 0.9] {
            let mut x = talk(20); for v in &mut x { *v *= amp as f32 * 4.0; }
            let y = through(&format!("even{amp}"), &x, &How { even: true, ..Default::default() });
            assert_eq!(y.len(), x.len());
            let mut m = Meter::new(1); m.put(&y);
            assert!((m.loudness().unwrap() - TARGET).abs() < 1.0, "{amp}: {:?}", m.loudness());
            assert!(m.peak <= CEILING + 0.001);
        }
        // 꼭대기가 튀는 소리도 넘치지 않는다.
        let mut x = talk(4); x[RATE / 2] = 0.99;
        assert!(through("peak", &x, &How { even: true, ..Default::default() }).iter().all(|v| v.abs() <= CEILING + 0.001));
        assert!(through("mute", &vec![0.0; RATE], &How { even: true, denoise: true, clear: true, effect: Some("robot".into()) }).iter().all(|v| *v == 0.0));
    }
    #[test]
    fn 잡음은_줄고_말은_남는다() {
        let x = talk(40); let n = noise(x.len(), 0.012);
        let y: Vec<f32> = x.iter().zip(&n).map(|(a, b)| a + b).collect();
        let z = through("hiss", &y, &How { denoise: true, ..Default::default() });
        let quiet = |v: &[f32]| rms(&v[RATE * 5 + RATE / 4..RATE * 6 - RATE / 4]);
        let down = 20.0 * (quiet(&y) / quiet(&z)).log10();
        assert!(down > 12.0, "조용한 곳의 잡음이 {down:.1}dB 줄었다");
        let said = |v: &[f32]| has(&v[RATE * 4 + RATE / 4..RATE * 5 - RATE / 4], 220.0);
        assert!((said(&z) / said(&y) - 1.0).abs() < 0.1, "말은 그대로다: {} {}", said(&y), said(&z));
        // 토막이 이어지는 30초 자리에서 튀지 않는다.
        let jump = |v: &[f32]| v.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(jump(&z[CHUNK - 2000..CHUNK + 2000]) < 0.08);
    }
    #[test]
    fn 목소리의_높이를_바꾼다() {
        let x = sine(300.0, 0.3, 32.0);
        for (name, r) in [("deep", 0.8), ("high", 1.28), ("chipmunk", 1.75)] {
            let y = through(name, &x, &How { effect: Some(name.into()), ..Default::default() });
            assert_eq!(y.len(), x.len());
            let y = &y[RATE..RATE * 2];
            // 겹쳐 잇느라 높이가 아주 조금 흔들린다. 둘레의 가장 센 곳을 본다.
            let at = |hz: f64| (-6..=6).map(|k| has(y, hz * (1.0 + k as f64 * 0.003))).fold(0.0, f64::max);
            assert!(at(300.0 * r) > 0.15 && at(300.0) < 0.08, "{name}: {} {}", at(300.0 * r), at(300.0));
        }
    }
    #[test]
    fn 효과마다_소리가_나고_크기가_비슷하다() {
        let x = talk(6);
        let mut was = Meter::new(1); was.put(&x);
        for (name, _) in EFFECTS {
            let y = through(name, &x, &How { effect: Some(name.into()), ..Default::default() });
            assert_eq!(y.len(), x.len());
            let mut m = Meter::new(1); m.put(&y);
            assert!((m.loudness().unwrap() - was.loudness().unwrap()).abs() < 2.0, "{name}: {:?} {:?}", m.loudness(), was.loudness());
            assert!(x.iter().zip(&y).map(|(a, b)| (a - b).abs() as f64).sum::<f64>() / x.len() as f64 > 0.003, "{name}: 바뀐 것이 없다");
        }
        // 메아리는 말이 멎은 뒤에도 들린다.
        let y = through("echo2", &x, &How { effect: Some("echo".into()), ..Default::default() });
        assert!(rms(&y[RATE + RATE / 10..RATE + RATE / 4]) > 0.01);
    }
    #[test]
    fn 높이는_그대로_두고_빨리_읽는다() {
        let d = std::env::temp_dir().join(format!("duocut-voice-fast-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (src, to) = (d.join("a.pcm"), d.join("b.wav"));
        std::fs::write(&src, sine(300.0, 0.3, 3.0).iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        faster(&src, 1, 1.5, &to).unwrap();
        let w = std::fs::read(&to).unwrap();
        let x: Vec<f32> = w[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32767.0).collect();
        assert_eq!(x.len(), RATE * 2);
        assert!(has(&x[4800..91_200], 300.0) > 0.25 && has(&x[4800..91_200], 450.0) < 0.02, "{} {}", has(&x[4800..91_200], 300.0), has(&x[4800..91_200], 450.0));
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn 그만두면_남기지_않는다() {
        let d = std::env::temp_dir().join(format!("duocut-voice-stop-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("in.raw"), vec![0u8; RATE * 4]).unwrap();
        assert_eq!(render(&d.join("in.raw"), 1, &How::default(), &d.join("out.wav"), &|p| if p > 0.5 { Err("멈췄습니다".into()) } else { Ok(()) }), Err("멈췄습니다".into()));
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        std::fs::remove_file(d.join("in.raw")).unwrap(); std::fs::remove_dir(&d).unwrap();
    }
}
