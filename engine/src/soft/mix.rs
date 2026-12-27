//! 소리를 섞는다. 계획(Plan)의 소리 줄기들을 48kHz 두 채널로 합친다.
//! 파일마다 초당 표본 수가 달라도 되도록, 결과의 표본마다 파일 안의 자리를 구해 그 둘레를 부드럽게 이어 읽는다.
use super::{media::{Audio, Media}, plan::{Plan, Tone}};
use crate::Res;
use std::sync::Arc;

/// 결과 소리의 초당 표본 수.
pub const RATE: f64 = 48000.0;

/// 소리 트랙 하나를 읽으며 아무 자리의 표본이나 내준다. 차례로 읽을 때 빠르고, 멀리 건너뛰면 그 자리로 옮겨 읽는다.
pub struct Voice { audio: Box<dyn Audio>, pub rate: f64, ch: usize, buf: Vec<[f32; 2]>, start: i64, done: bool,
    /// 소리가 없다고 확인된 구간(표본 번호). 소리 트랙이 파일보다 늦게 시작하면, 그 앞을 물을 때마다 파일을 다시 옮겨 읽지 않게 한다.
    gap: Option<(i64, i64)>,
    /// 파일이 끝난 것이 아니라 읽다가 실패해서 멈췄으면 그 까닭
    error: Option<String> }

impl Voice {
    pub fn new(audio: Box<dyn Audio>) -> Voice {
        let (rate, ch) = (audio.rate().max(1.0), audio.channels().max(1));
        Voice { audio, rate, ch, buf: vec![], start: 0, done: false, gap: None, error: None }
    }
    fn end(&self) -> i64 { self.start + self.buf.len() as i64 }
    /// 덩어리를 하나 더 읽어 붙인다. 덩어리에 적힌 시간으로 자리를 맞춘다(빈 곳은 0, 겹친 곳은 버린다).
    fn more(&mut self) {
        let (time, samples) = match self.audio.next() { Ok(Some(x)) => x, r => { (self.done, self.error) = (true, r.err()); return } };
        let first = (time * self.rate).round() as i64;
        let mut skip = 0usize;
        if self.buf.is_empty() { self.start = first; } else {
            let end = self.end();
            if first > end { self.buf.resize(self.buf.len() + ((first - end) as usize).min(self.rate as usize * 30), [0.0; 2]); }
            if first < end { skip = (end - first) as usize; }
        }
        let ch = self.ch;
        // 깨진 파일에는 숫자가 아닌 값(NaN)이나 말이 안 되게 큰 값이 들어 있을 수 있다. 하나만 섞여도 뒤의 계산이 모두 망가진다.
        let v = |x: f32| if x.is_finite() { x.clamp(-16.0, 16.0) } else { 0.0 };
        self.buf.extend(samples.chunks_exact(ch).skip(skip).map(|f| if ch == 1 { [v(f[0]), v(f[0])] } else { [v(f[0]), v(f[1])] }));
    }
    /// idx번째 표본이 읽혀 있게 한다. 파일에 없는 자리면 false.
    fn load(&mut self, idx: i64) -> bool {
        if idx < 0 || self.gap.is_some_and(|(a, b)| idx >= a && idx < b) { return false; }
        if idx < self.start || idx > self.end() + self.rate as i64 {
            // 압축된 소리는 옮긴 직후의 첫 묶음이 깨끗하지 않을 수 있어 조금 앞에서부터 읽는다.
            self.buf.clear();
            self.start = idx;
            self.done = self.audio.seek((idx as f64 / self.rate - 0.1).max(0.0)).is_err();
        }
        while idx >= self.end() && !self.done { self.more(); }
        // 읽기 시작한 자리보다 소리가 늦게 시작한다: 그 사이에는 소리가 없다.
        if idx < self.start { self.gap = Some((idx, self.start)); return false; }
        // 지나간 것은 버린다(바로 앞의 것은 이어 읽는 데와, 빠르기를 바꿀 때 겹쳐 읽는 데 쓴다).
        if self.buf.len() > self.rate as usize * 4 {
            let drop = ((idx - self.start - 16384).max(0) as usize).min(self.buf.len());
            self.buf.drain(..drop);
            self.start += drop as i64;
        }
        idx >= self.start && idx < self.end()
    }
    #[inline]
    pub fn at(&mut self, idx: i64) -> [f32; 2] {
        if idx >= self.start && idx < self.end() { return self.buf[(idx - self.start) as usize]; }
        if self.load(idx) { self.buf[(idx - self.start) as usize] } else { [0.0; 2] }
    }
    /// 자리 p(표본 단위, 소수)의 값. 앞뒤 네 표본을 부드러운 곡선으로 잇는다.
    pub fn sample(&mut self, p: f64) -> [f32; 2] {
        let i = p.floor();
        let (f, i) = ((p - i) as f32, i as i64);
        if f < 1e-4 { return self.at(i); }
        let (a, b, c, d) = (self.at(i - 1), self.at(i), self.at(i + 1), self.at(i + 2));
        let mut o = [0.0; 2];
        for k in 0..2 {
            let (a, b, c, d) = (a[k], b[k], c[k], d[k]);
            o[k] = b + 0.5 * f * (c - a + f * (2.0 * a - 5.0 * b + 4.0 * c - d + f * (3.0 * (b - c) + d - a)));
        }
        o
    }
    /// idx번째 표본을 옮기지 않고 바로 이어 읽을 수 있는가.
    fn near(&self, idx: i64) -> bool { idx >= self.start && idx <= self.end() + self.rate as i64 }
    /// 파일이 idx번째 표본 전에 끝났는가.
    pub fn over(&mut self, idx: i64) -> bool { !self.load(idx) && self.done && idx >= self.end() }
}

/// 풀린 소리(PCM) 바이트를 -1~1 값으로 바꾼다. 채널이 셋 이상이면 두 채널로 모은다(가운데 채널의 말소리가 빠지지 않게).
/// 답은 min(채널 수, 2)개 채널이 번갈아 든 값이다.
pub fn pcm(data: &[u8], bits: usize, float: bool, channels: usize) -> Vec<f32> {
    let (bytes, ch) = ((bits / 8).max(1), channels.max(1));
    let one = |b: &[u8]| -> f32 {
        match (float, bytes) {
            (true, 4) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            (true, 8) => f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]) as f32,
            (_, 1) => (b[0] as f32 - 128.0) / 128.0,
            (_, 2) => i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0,
            (_, 3) => (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0,
            (_, 4) => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
            _ => 0.0,
        }
    };
    let mut out = Vec::with_capacity(data.len() / bytes / ch * ch.min(2));
    for f in data.chunks_exact(bytes * ch) {
        let v = |c: usize| one(&f[c * bytes..][..bytes]);
        match ch {
            1 => out.push(v(0)),
            2 => { out.push(v(0)); out.push(v(1)); }
            // 왼쪽·오른쪽·가운데·(낮은 소리)·뒤 순서라고 본다.
            _ => { let c = v(2) * 0.7; out.push((v(0) + c) * 0.7); out.push((v(1) + c) * 0.7); }
        }
    }
    out
}

/// 분석용: 소리 트랙을 16kHz 한 채널로 읽어, 조금씩 모일 때마다 넘겨준다. limit(초)까지만 읽는다.
/// 읽다가 실패하면 거기까지만 넘기고 그 까닭을 준다. 받는 쪽이 끝까지 온 것으로 알면, 못 읽은 곳의 말을 조용한 곳으로 보고 잘라 낸다.
pub fn mono16(audio: Box<dyn Audio>, limit: Option<f64>, mut put: impl FnMut(&[f32])) -> Res<()> {
    let mut v = Voice::new(audio);
    // 두 채널을 하나로 합칠 때는 맥(AVFoundation)과 같이 소리의 힘을 지킨다: (왼쪽 + 오른쪽) / √2. 한 채널짜리는 그대로다.
    let mix = if v.ch == 1 { 0.5 } else { std::f32::consts::FRAC_1_SQRT_2 };
    let step = v.rate / 16000.0;
    let stop = limit.map(|l| (l * 16000.0) as u64);
    let mut out: Vec<f32> = Vec::with_capacity(16384);
    for k in 0u64.. {
        if stop.is_some_and(|s| k >= s) { break; }
        // 결과 표본 하나가 덮는 파일 표본들의 평균(높은 소리가 접혀 들어오지 않게).
        let a = (k as f64 * step).floor() as i64;
        let b = ((((k + 1) as f64) * step).ceil() as i64 - 1).max(a);
        if v.over(a) { break; }
        let mut sum = 0.0;
        for j in a..=b { let f = v.at(j); sum += (f[0] + f[1]) * mix; }
        out.push(sum / (b - a + 1) as f32);
        if out.len() >= 16000 { put(&out); out.clear(); }
    }
    if !out.is_empty() { put(&out); }
    v.error.map_or(Ok(()), Err)
}

/// 소리 트랙을 48kHz로 읽어 차례로 넘겨준다(채널이 번갈아 든다). 채널 수(1이나 2)를 준다. 끝까지 읽지 못했으면 그 까닭을 준다.
pub fn pcm48(audio: Box<dyn Audio>, mut put: impl FnMut(&[f32]) -> Res<()>) -> Res<usize> {
    let mut v = Voice::new(audio);
    let (ch, step) = (v.ch.min(2), v.rate / RATE);
    let mut out: Vec<f32> = Vec::with_capacity(65536);
    for k in 0u64.. {
        let p = k as f64 * step;
        if v.over(p.floor() as i64) { break; }
        let f = v.sample(p);
        out.extend_from_slice(&f[..ch]);
        if out.len() >= 65536 { put(&out)?; out.clear(); }
    }
    if !out.is_empty() { put(&out)?; }
    v.error.map_or(Ok(ch), Err)
}

/// 열어 둔 소리 파일. used·until: 마지막으로 쓴 차례와, 그 차례에 어디까지 썼는지.
struct Slot { path: String, track: usize, voice: Option<Voice>, used: u64, until: i64 }

/// 높낮이는 그대로 두고 빠르기만 바꾼다(WSOLA). 소리를 0.04초씩 떼어 반씩 겹쳐 놓되, 앞에 놓은 것과 물결이 가장 잘 맞는 자리에서 뗀다.
/// 맞추지 않고 떼면 말소리가 떨리고, 그냥 빨리 읽으면 목소리가 가늘어진다. 앞에서부터 차례로 부르면 어떻게 나눠 불러도 같은 소리가 난다.
struct Stretch { tone: usize, hop: i64, start: i64, out: Vec<[f32; 2]> }
const HOP: usize = 960;
const SEEK: i64 = 600;
impl Stretch {
    fn new(tone: usize) -> Stretch { Stretch { tone, hop: i64::MIN, start: 0, out: vec![] } }
    /// 줄기가 시작한 뒤 q번째 표본. 파일에서 읽는 자리도 결과와 같은 초당 표본 수로 센다.
    fn at(&mut self, v: &mut Voice, t: &Tone, q: i64) -> [f32; 2] {
        let k = q.div_euclid(HOP as i64);
        if k != self.hop { self.go(v, t, k); }
        self.out[q.rem_euclid(HOP as i64) as usize]
    }
    fn go(&mut self, v: &mut Voice, t: &Tone, k: i64) {
        let step = v.rate / RATE;
        let mut read = |from: i64, n: usize| (0..n as i64).map(|i| v.sample((from + i) as f64 * step)).collect::<Vec<_>>();
        let want = (t.at * RATE + k as f64 * HOP as f64 * t.speed).round() as i64;
        // 처음이거나 다른 데로 옮겼으면 그 자리의 소리를 그대로 낸다.
        if self.hop == i64::MIN || k != self.hop + 1 { (self.out, self.start) = (read(want, HOP), want); self.hop = k; return; }
        let tail = read(self.start + HOP as i64, HOP);   // 앞에 놓은 것이 그대로 이어졌다면 났을 소리
        let near = read(want - SEEK, HOP + 2 * SEEK as usize);
        let one = |l: &[[f32; 2]]| l.iter().map(|x| x[0] + x[1]).collect::<Vec<f32>>();
        let (a, b) = (one(&tail), one(&near));
        let fit = |d: usize, skip: usize| { let (mut xy, mut yy) = (0f32, 1e-6f32); for i in (0..HOP).step_by(skip) { let y = b[d + i]; xy += a[i] * y; yy += y * y; } xy / yy.sqrt() };
        let best = |l: &mut dyn Iterator<Item = usize>, skip: usize, first: usize| l.fold((first, fit(first, skip)), |m, d| { let x = fit(d, skip); if x > m.1 { (d, x) } else { m } }).0;
        let rough = best(&mut (0..=2 * SEEK as usize).step_by(4), 4, SEEK as usize);   // 성기게 찾고 그 둘레만 자세히 본다
        let d = best(&mut (rough.saturating_sub(4)..=(rough + 4).min(2 * SEEK as usize)), 1, rough);
        self.out = (0..HOP).map(|i| { let w = 0.5 - 0.5 * (std::f32::consts::PI * (i as f32 + 0.5) / HOP as f32).cos(); let (x, y) = (tail[i], near[d + i]); [x[0] + (y[0] - x[0]) * w, x[1] + (y[1] - x[1]) * w] }).collect();
        (self.start, self.hop) = (want - SEEK + d as i64, k);
    }
}

/// 결과 영상의 소리를 아무 자리부터나 만들어 준다.
pub struct Mixer { media: Arc<dyn Media>, tones: Vec<Tone>, slots: Vec<Slot>, turn: u64, paced: Vec<Stretch> }

impl Mixer {
    pub fn new(media: Arc<dyn Media>, plan: &Plan) -> Mixer { Mixer::with(media, plan.tones.clone()) }
    pub fn with(media: Arc<dyn Media>, tones: Vec<Tone>) -> Mixer { Mixer { media, tones, slots: vec![], turn: 0, paced: vec![] } }

    /// 결과의 first번째 표본부터 n개. 왼쪽·오른쪽이 번갈아 든다.
    pub fn read(&mut self, first: u64, n: usize) -> Vec<f32> {
        let mut out = vec![0f32; n * 2];
        self.turn += 1;
        let (first, last) = (first as i64, first as i64 + n as i64);
        for (n, t) in self.tones.iter().enumerate() {
            let (lo, hi) = (((t.out * RATE).ceil() as i64).max(first), (((t.out + t.len) * RATE).ceil() as i64).min(last));
            if hi <= lo || t.volume <= 0.0 { continue; }
            // 같은 파일을 읽던 것이 있으면 이어 쓴다(자를 때마다 파일을 새로 열지 않게). 같은 때 겹쳐 쓰는 것은 따로 연다.
            let turn = self.turn;
            // 줄기 안에서 흐른 시간 → 파일 안의 시간.
            let place = |s: i64| { let local = s as f64 / RATE - t.out; t.at + match t.repeat.filter(|r| *r > 0.0) { Some(r) => local % r, None => local * t.speed } };
            let free = |s: &Slot| s.path == t.path && s.track == t.track && (s.used != turn || s.until <= lo);
            let want = place(lo);
            let found = self.slots.iter().position(|s| free(s) && s.voice.as_ref().is_some_and(|v| v.near((want * v.rate) as i64))).or_else(|| self.slots.iter().position(|s| free(s)));
            let i = match found {
                Some(i) => i,
                None => { self.slots.push(Slot { path: t.path.clone(), track: t.track, voice: self.media.audio(&t.path, t.track).ok().map(Voice::new), used: 0, until: 0 }); self.slots.len() - 1 }
            };
            (self.slots[i].used, self.slots[i].until) = (turn, hi);
            let Some(v) = self.slots[i].voice.as_mut() else { continue };
            // 빠르기를 바꾸는 줄기. 어디까지 했는지를 적어 두고 이어 간다.
            let mut paced = (t.speed != 1.0).then(|| self.paced.iter().position(|x| x.tone == n).map_or_else(|| Stretch::new(n), |i| self.paced.swap_remove(i)));
            let base = (t.out * RATE).ceil() as i64;
            for s in lo..hi {
                let mut gain = t.volume;
                if !t.duck.is_empty() { gain *= duocut_core::Project::duck_at(&t.duck, s as f64 / RATE); }
                if t.fade > 0.0 { gain *= ((t.len - (s as f64 / RATE - t.out)) / t.fade).clamp(0.0, 1.0); }
                let y = match &mut paced { Some(x) => x.at(v, t, s - base), None => v.sample(place(s) * v.rate) };
                let o = (s - first) as usize * 2;
                out[o] += y[0] * gain as f32;
                out[o + 1] += y[1] * gain as f32;
            }
            if hi < ((t.out + t.len) * RATE).ceil() as i64 { self.paced.extend(paced); }
        }
        // 오래 쓰지 않은 파일은 닫는다.
        let turn = self.turn;
        self.slots.retain(|s| turn - s.used < 200);
        for v in &mut out { *v = v.clamp(-1.0, 1.0); }
        out
    }
    /// 열려 있는 소리 파일 수.
    pub fn open(&self) -> usize { self.slots.len() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::soft::fake::{wave, Fake};
    use duocut_core::{Kind, Project, Proposal};
    use std::sync::atomic::Ordering;

    fn close(a: f32, b: f64) -> bool { (a as f64 - b).abs() < 2e-5 }

    /// 깨진 파일에 든 숫자가 아닌 값과 말이 안 되게 큰 값.
    #[test]
    fn 깨진_소리는_걸러_낸다() {
        struct Bad(Option<Vec<f32>>);
        impl Audio for Bad {
            fn rate(&self) -> f64 { 48000.0 }
            fn channels(&self) -> usize { 1 }
            fn seek(&mut self, _: f64) -> crate::Res<()> { Ok(()) }
            fn next(&mut self) -> crate::Res<Option<(f64, Vec<f32>)>> { Ok(self.0.take().map(|v| (0.0, v))) }
        }
        let mut v = Voice::new(Box::new(Bad(Some(vec![0.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -0.25]))));
        assert_eq!((0..6).map(|i| v.at(i)[0]).collect::<Vec<_>>(), [0.5, 0.0, 0.0, 0.0, 16.0, -0.25]);
    }

    /// 440Hz 소리를 여러 빠르기로 돌린다. 높낮이와 크기가 그대로이고, 나눠 불러도 같다.
    #[test]
    fn 빠르게_돌려도_높낮이는_그대로다() {
        struct Sine(usize);
        impl Audio for Sine {
            fn rate(&self) -> f64 { 44100.0 }
            fn channels(&self) -> usize { 1 }
            fn seek(&mut self, t: f64) -> crate::Res<()> { self.0 = (t * 44100.0) as usize; Ok(()) }
            fn next(&mut self) -> crate::Res<Option<(f64, Vec<f32>)>> {
                if self.0 >= 44100 * 20 { return Ok(None); }
                let a = self.0; self.0 += 4096;
                Ok(Some((a as f64 / 44100.0, (a..a + 4096).map(|i| 0.5 * (i as f32 / 44100.0 * 440.0 * std::f32::consts::TAU % std::f32::consts::TAU).sin()).collect())))
            }
        }
        for speed in [0.25, 0.5, 1.5, 2.0, 4.0, 8.0] {
            let t = Tone { path: String::new(), track: 0, out: 0.0, len: 2.0, at: 1.0, speed, volume: 1.0, repeat: None, fade: 0.0, duck: vec![] };
            let run = || { let (mut v, mut s) = (Voice::new(Box::new(Sine(0))), Stretch::new(0)); (0..96000).map(|q| s.at(&mut v, &t, q)[0]).collect::<Vec<f32>>() };
            let y = run();
            let ups = y.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
            assert!((878..=882).contains(&ups), "{speed}배: {ups}번 떨렸다");
            for (i, c) in y.chunks(480).enumerate() { let top = c.iter().fold(0f32, |m, x| m.max(x.abs())); assert!((0.46..0.52).contains(&top), "{speed}배 {i}: {top}"); }
        }
    }

    /// 빠르게 돌린 조각이 파일의 맞는 자리를 읽고, 그 뒤도 어긋나지 않는다. 잘게 나눠 읽어도 같다.
    #[test]
    fn 빠르게_돌린_조각도_제자리의_소리를_낸다() {
        let fake = Arc::new(Fake::new().file("s.mp4", 20.0, (640, 360), 1));
        let mut p = Project::new(&fake.path("s.mp4"), None, 20.0, 0.0);
        p.set_speed(4.0, 12.0, 4.0, false);
        let plan = Plan::new(&p, &*fake, None).unwrap();
        assert_eq!(plan.length, 14.0);
        let all = Mixer::new(fake.clone(), &plan).read(0, (14.0 * RATE) as usize);
        for (t, file) in [(1.0, 1.0), (4.5, 6.0), (5.5, 10.0), (7.0, 13.0), (13.5, 19.5)] { let y = all[(t * RATE) as usize * 2] as f64 * 100.0; assert!((y - file).abs() < 0.12, "{t}초에 파일의 {file}초 대신 {y}초"); }
        let mut m = Mixer::new(fake.clone(), &plan);
        let bits: Vec<f32> = (0..14 * 48).flat_map(|i| m.read(i * 1000, 1000)).collect();
        assert_eq!(all, bits);
        p.set_speed(4.0, 12.0, 4.0, true);
        let plan = Plan::new(&p, &*fake, None).unwrap();
        let all = Mixer::new(fake.clone(), &plan).read(0, (14.0 * RATE) as usize);
        assert!(all[4 * 96000 + 200..6 * 96000 - 200].iter().all(|x| *x == 0.0) && all[7 * 96000] > 0.1);
    }

    #[test]
    fn 자른_곳을_건너뛰며_트랙을_섞는다() {
        let fake = Arc::new(Fake::new().file("s.mp4", 20.0, (640, 360), 2));
        let mut p = Project::new(&fake.path("s.mp4"), None, 20.0, 0.0);
        p.proposals = vec![Proposal::manual(Kind::Cut, 0.0, 3.0), Proposal::manual(Kind::Cut, 10.0, 12.0)];
        p.settings.system_volume = 0.25;
        let plan = Plan::new(&p, &*fake, None).unwrap();
        let mut m = Mixer::new(fake.clone(), &plan);
        let all = m.read(0, (15.0 * RATE) as usize);
        assert_eq!(all.len(), 15 * 48000 * 2);
        // 결과 t초 = 파일 (t + 3)초. 마이크(1배) − 컴퓨터 소리(0.25배, 가짜는 부호가 반대).
        let at = |t: f64| (all[(t * RATE) as usize * 2], all[(t * RATE) as usize * 2 + 1]);
        assert!(close(at(1.0).0, wave(4.0) as f64 * 0.75), "{:?}", at(1.0));
        assert!(close(at(1.0).1, wave(4.0) as f64 * 0.75 * 0.5), "오른쪽은 절반 크기");
        // 7초부터는 둘째 조각: 파일 12초부터.
        assert!(close(at(6.999).0, wave(9.999) as f64 * 0.75));
        assert!(close(at(7.0).0, wave(12.0) as f64 * 0.75));
        assert!(close(at(14.5).0, wave(19.5) as f64 * 0.75));
        assert_eq!(m.open(), 2, "조각이 둘이어도 트랙마다 한 번만 연다");
        // 나눠 읽어도, 거꾸로 돌아가 읽어도 같은 값.
        let mut m = Mixer::new(fake.clone(), &plan);
        let mut parts = vec![];
        let mut pos = 0u64;
        for n in [1usize, 479, 4800, 100_000, 7, 300_000, 314_713] { parts.extend(m.read(pos, n)); pos += n as u64; }
        assert_eq!(pos, 15 * 48000);
        assert!(parts.iter().zip(&all).all(|(a, b)| (a - b).abs() < 1e-6));
        let again = m.read(48000, 4800);
        assert!(again.iter().zip(&all[48000 * 2..]).all(|(a, b)| (a - b).abs() < 1e-6));
        // 끝을 넘어가면 소리가 없다.
        assert!(m.read(15 * 48000, 100).iter().all(|v| *v == 0.0));
    }

    #[test]
    fn 표본_수가_다른_파일도_제_속도로_낸다() {
        let fake = Arc::new(Fake::new().tone("a.mp4", 10.0, (640, 360), 1, 44100.0, 1).tone("ding.wav", 1.0, (0, 0), 1, 22050.0, 2).tone("bgm.wav", 6.0, (0, 0), 1, 32000.0, 2));
        let mut p = Project::new(&fake.path("a.mp4"), None, 10.0, 0.0);
        p.settings.mic_volume = 0.0;
        p.proposals = vec![Proposal { path: Some(fake.path("ding.wav")), volume: Some(0.5), ..Proposal::manual(Kind::Sound, 2.0, 9.0) }];
        let plan = Plan::new(&p, &*fake, None).unwrap();
        let mut m = Mixer::new(fake.clone(), &plan);
        let all = m.read(0, 10 * 48000);
        let at = |t: f64| all[(t * RATE).round() as usize * 2];
        // 효과음: 2초에 시작해 파일 길이(1초)만큼만.
        assert_eq!(at(1.99), 0.0);
        assert!(close(at(2.5), wave(0.5) as f64 * 0.5), "{}", at(2.5));
        assert!(close(at(2.9), wave(0.9) as f64 * 0.5));
        assert_eq!(at(3.2), 0.0);
        // 마이크만(44.1kHz, 한 채널): 양쪽에 같은 소리.
        p.settings.mic_volume = 1.0;
        p.proposals.clear();
        let plan = Plan::new(&p, &*fake, None).unwrap();
        let all = Mixer::new(fake.clone(), &plan).read(0, 10 * 48000);
        for t in [0.0101, 1.2345, 5.0, 9.9] {
            let i = (t * RATE).round() as usize;
            assert!(close(all[i * 2], wave(i as f64 / RATE) as f64) && all[i * 2] == all[i * 2 + 1], "{t}: {}", all[i * 2]);
        }
        // 배경 음악(32kHz, 6초): 되풀이하고 끝 2초에서 줄어든다.
        p.settings.mic_volume = 0.0;
        p.settings.music_path = Some(fake.path("bgm.wav"));
        p.settings.music_volume = 0.5;
        let plan = Plan::new(&p, &*fake, None).unwrap();
        let before = fake.seeks.load(Ordering::Relaxed);
        let all = Mixer::new(fake.clone(), &plan).read(0, 10 * 48000);
        let at = |t: f64| all[(t * RATE).round() as usize * 2];
        assert!(close(at(1.0), wave(1.0) as f64 * 0.5));
        assert!(close(at(5.9), wave(5.9) as f64 * 0.5));
        assert!(close(at(7.0), wave(1.0) as f64 * 0.5), "6초마다 처음으로: {}", at(7.0));
        assert!(close(at(9.0), wave(3.0) as f64 * 0.5 * 0.5), "끝 2초에서 줄어든다");
        assert!(close(at(9.5), wave(3.5) as f64 * 0.5 * 0.25), "{}", at(9.5));
        assert_eq!(fake.seeks.load(Ordering::Relaxed) - before, 1, "되풀이할 때만 처음으로 옮긴다");
    }

    #[test]
    fn 같은_파일을_겹쳐_쓰면_따로_읽는다() {
        let fake = Arc::new(Fake::new().file("a.mp4", 10.0, (640, 360), 0).file("ding.wav", 2.0, (0, 0), 1));
        let mut p = Project::new(&fake.path("a.mp4"), None, 10.0, 0.0);
        let ding = |a: f64| Proposal { path: Some(fake.path("ding.wav")), ..Proposal::manual(Kind::Sound, a, a + 2.0) };
        p.proposals = vec![ding(1.0), ding(2.0), ding(6.0)];
        let plan = Plan::new(&p, &*fake, None).unwrap();
        let mut m = Mixer::new(fake.clone(), &plan);
        let all = m.read(0, 10 * 48000);
        let at = |t: f64| all[(t * RATE).round() as usize * 2];
        assert!(close(at(1.5), wave(0.5) as f64));
        assert!(close(at(2.5), (wave(1.5) + wave(0.5)) as f64), "겹친 곳은 더해진다");
        assert!(close(at(7.0), wave(1.0) as f64));
        assert_eq!(m.open(), 2);
        // 큰 소리가 겹쳐도 범위를 넘지 않는다.
        p.proposals = (0..4).map(|_| Proposal { volume: Some(40.0), ..ding(1.0) }).collect();
        let plan = Plan::new(&p, &*fake, None).unwrap();
        let loud = Mixer::new(fake.clone(), &plan).read(0, 4 * 48000);
        assert!(loud.iter().all(|v| v.abs() <= 1.0) && loud.iter().any(|v| *v == 1.0));
        // 열 수 없는 파일은 조용히 건너뛴다.
        std::fs::write(fake.path("x.wav"), b"").unwrap();
        let mut plan = plan;
        plan.tones.push(Tone { path: fake.path("x.wav"), track: 0, out: 0.0, len: 1.0, at: 0.0, speed: 1.0, volume: 1.0, repeat: None, fade: 0.0, duck: vec![] });
        assert!(Mixer::new(fake.clone(), &plan).read(0, 100).iter().all(|v| *v == 0.0));
    }

    /// 파일보다 늦게 시작하는 소리 트랙(한 채널). 값은 시간 / 100.
    struct Late { rate: f64, from: usize, total: usize, pos: usize, seeks: Arc<std::sync::atomic::AtomicUsize> }
    impl Audio for Late {
        fn rate(&self) -> f64 { self.rate }
        fn channels(&self) -> usize { 1 }
        fn seek(&mut self, time: f64) -> crate::Res<()> { self.pos = (time.max(0.0) * self.rate) as usize / 1024 * 1024; self.seeks.fetch_add(1, Ordering::Relaxed); Ok(()) }
        fn next(&mut self) -> crate::Res<Option<(f64, Vec<f32>)>> {
            self.pos = self.pos.max(self.from);
            if self.pos >= self.total { return Ok(None); }
            let n = 1024.min(self.total - self.pos);
            let out = (0..n).map(|i| wave((self.pos + i) as f64 / self.rate)).collect();
            self.pos += n;
            Ok(Some(((self.pos - n) as f64 / self.rate, out)))
        }
    }

    #[test]
    fn 늦게_시작하는_소리의_앞은_조용하고_다시_옮기지_않는다() {
        let seeks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let late = || Voice::new(Box::new(Late { rate: 48000.0, from: 24000, total: 48000 * 4, pos: 0, seeks: seeks.clone() }));
        // 처음부터 차례로: 0.5초까지는 조용하고, 그 뒤는 제값이다.
        let mut v = late();
        assert!((0..24000).all(|i| v.at(i) == [0.0; 2]));
        assert_eq!(seeks.load(Ordering::Relaxed), 0, "빈 곳을 물을 때마다 파일을 옮기면 안 된다");
        assert_eq!(v.at(24000), [wave(0.5); 2]);
        assert_eq!(v.at(30000), [wave(30000.0 / 48000.0); 2]);
        assert!(!v.over(10) && v.at(10) == [0.0; 2]);
        // 뒤에서 읽다가 빈 곳으로 돌아와도 한 번만 옮긴다.
        let mut v = late();
        assert_eq!(v.at(48000 * 3), [wave(3.0); 2]);
        let before = seeks.load(Ordering::Relaxed);
        assert!((100..24000).all(|i| v.at(i) == [0.0; 2]));
        assert_eq!(seeks.load(Ordering::Relaxed) - before, 1);
        assert_eq!(v.at(24001), [wave(24001.0 / 48000.0); 2]);
        // 끝은 끝으로 안다.
        assert!(v.over(48000 * 4) && !v.over(48000 * 4 - 1));
    }

    #[test]
    fn 바이트를_소리_값으로() {
        let i16s: Vec<u8> = [0i16, 16384, -32768, 32767].iter().flat_map(|v| v.to_le_bytes()).collect();
        assert_eq!(pcm(&i16s, 16, false, 2), vec![0.0, 0.5, -1.0, 32767.0 / 32768.0]);
        let f32s: Vec<u8> = [0.25f32, -0.5].iter().flat_map(|v| v.to_le_bytes()).collect();
        assert_eq!(pcm(&f32s, 32, true, 1), vec![0.25, -0.5]);
        assert_eq!(pcm(&[0, 0, 64, 0, 0, 192], 24, false, 2), vec![0.5, -0.5]);
        assert_eq!(pcm(&[0, 0, 0, 64], 32, false, 1), vec![0.5]);
        assert_eq!(pcm(&[128, 255], 8, false, 2), vec![0.0, 127.0 / 128.0]);
        // 여섯 채널: 가운데(셋째)의 소리가 양쪽에 섞인다.
        let six: Vec<u8> = [0.5f32, 0.0, 1.0, 0.9, 0.9, 0.9].iter().flat_map(|v| v.to_le_bytes()).collect();
        let s = pcm(&six, 32, true, 6);
        assert_eq!(s.len(), 2);
        assert!((s[0] - 0.84).abs() < 1e-6 && (s[1] - 0.49).abs() < 1e-6, "{s:?}");
        // 남는 바이트와 모르는 모양은 조용히 버린다.
        assert_eq!(pcm(&[1, 2, 3], 16, false, 1).len(), 1);
        assert_eq!(pcm(&[1, 2, 3, 4, 5], 40, false, 1), vec![0.0]);
    }

    #[test]
    fn 분석용으로_줄여_읽는다() {
        let fake = Fake::new().tone("a.wav", 3.0, (0, 0), 1, 48000.0, 2).tone("b.wav", 3.0, (0, 0), 1, 44100.0, 1).tone("c.wav", 2.0, (0, 0), 1, 8000.0, 1);
        let read = |name: &str, limit| { let mut out = vec![]; let mut calls = 0; mono16(fake.audio(&fake.path(name), 0).unwrap(), limit, |x| { out.extend_from_slice(x); calls += 1; }).unwrap(); (out, calls) };
        let (a, calls) = read("a.wav", None);
        assert_eq!((a.len(), calls), (48000, 3));
        // 두 채널(1배, 0.5배)을 힘을 지키며 합친 것((왼쪽 + 오른쪽) / √2), 세 표본의 평균. 한 채널짜리(b, c)는 그대로다.
        assert!(close(a[16000], (wave(1.0) as f64 + 1.0 / 48000.0 / 100.0) * 1.5 * std::f64::consts::FRAC_1_SQRT_2), "{}", a[16000]);
        let (b, _) = read("b.wav", None);
        assert!((b.len() as i64 - 48000).abs() <= 1, "{}", b.len());
        assert!((b[32000] as f64 - wave(2.0) as f64).abs() < 1e-5);
        let (c, _) = read("c.wav", None);
        assert_eq!(c.len(), 32000, "낮은 표본 수는 늘려서");
        assert!((c[16000] as f64 - wave(1.0) as f64).abs() < 1e-5);
        assert_eq!(read("a.wav", Some(1.5)).0.len(), 24000);
    }
}
