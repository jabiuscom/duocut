//! 시험용 가짜 영상·소리. 그림과 소리 값에 "파일의 몇 초인지"를 담아, 제자리를 읽었는지 숫자로 확인한다.
use super::{image::Img, media::*};
use crate::{Probe, Res};
use std::{collections::HashMap, path::PathBuf, sync::{atomic::{AtomicUsize, Ordering}, Arc, Mutex}};

#[derive(Clone)]
struct File { probe: Probe, seed: u8, rate: f64, channels: usize, noise: Option<(usize, i64)>, gop: f64, broken: Option<(usize, f64)> }
/// 끊긴 소리를 읽으면 나오는 오류
pub const BROKEN: &str = "디스크를 읽지 못했습니다";

pub struct Fake { dir: PathBuf, files: HashMap<String, File>, pub matte: bool, pub opened: Arc<Mutex<Vec<String>>>, pub seeks: Arc<AtomicUsize>,
    /// 0보다 크면 near()가 이 간격(초)의 키프레임만 준다
    pub gop: f64 }

static N: AtomicUsize = AtomicUsize::new(0);

impl Fake {
    pub fn new() -> Fake {
        let dir = std::env::temp_dir().join(format!("duocut-fake-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        Fake { dir, files: HashMap::new(), matte: false, opened: Default::default(), seeks: Default::default(), gop: 0.0 }
    }
    pub fn path(&self, name: &str) -> String { self.dir.join(name).to_string_lossy().to_string() }
    /// 영상(또는 소리) 파일 하나. 소리는 48kHz 두 채널.
    pub fn file(self, name: &str, duration: f64, size: (usize, usize), audio: usize) -> Fake { self.tone(name, duration, size, audio, 48000.0, 2) }
    pub fn tone(mut self, name: &str, duration: f64, size: (usize, usize), audio: usize, rate: f64, channels: usize) -> Fake {
        let path = self.path(name);
        std::fs::write(&path, b"").unwrap();
        let seed = 40 + 30 * self.files.len() as u8;
        self.files.insert(path, File { probe: Probe { duration, width: size.0 as f64, height: size.1 as f64, audio }, seed, rate, channels, noise: None, gop: 0.0, broken: None });
        self
    }
    /// 잡음이 든 소리 파일(48kHz 한 채널). shift만큼 늦게 시작한 같은 잡음이다.
    pub fn noise(mut self, name: &str, duration: f64, shift: f64) -> Fake {
        self = self.tone(name, duration, (0, 0), 1, 48000.0, 1);
        self.files.get_mut(&self.path(name)).unwrap().noise = Some((0, (shift * 48000.0).round() as i64));
        self
    }
    /// 이미 넣은 파일의 track번째 소리 트랙(0부터)에만 잡음을 담는다.
    pub fn voice_at(mut self, name: &str, track: usize) -> Fake { self.files.get_mut(&self.path(name)).unwrap().noise = Some((track, 0)); self }
    /// 이미 넣은 파일의 track번째 소리 트랙은 from초부터 읽히지 않는다. 0이면 열리지도 않는다.
    pub fn broken(mut self, name: &str, track: usize, from: f64) -> Fake { self.files.get_mut(&self.path(name)).unwrap().broken = Some((track, from)); self }
    /// 그 파일의 그림에 칠해지는 초록 값.
    pub fn seed(&self, name: &str) -> u8 { self.files[&self.path(name)].seed }
    fn get(&self, path: &str) -> Res<&File> { self.files.get(path).ok_or_else(|| format!("모르는 파일: {path}")) }
}
impl Drop for Fake { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }

/// 그림에 담긴 시간(0.1초 단위).
pub fn time_code(t: f64) -> u8 { ((t * 10.0 + 1e-6).floor() as i64).rem_euclid(256) as u8 }
/// n번째 표본의 잡음(-0.5~0.5). 시작 전(n < 0)은 조용하다.
pub fn noise(n: i64) -> f32 {
    if n < 0 { return 0.0; }
    // 느리게 변하는 잡음: 30표본마다 새 값(분석용으로 줄여 읽어도 남는다).
    let mut x = (n / 30) as u64 ^ 0x9E37_79B9_7F4A_7C15;
    x ^= x >> 33; x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD); x ^= x >> 33; x = x.wrapping_mul(0xC4CE_B9FE_1A85_EC53); x ^= x >> 33;
    (x % 10_000) as f32 / 10_000.0 - 0.5
}
/// 소리에 담긴 값: 파일의 t초에서 t / 100.
pub fn wave(t: f64) -> f32 { (t / 100.0) as f32 }

impl Media for Fake {
    fn probe(&self, path: &str) -> Res<Probe> { Ok(self.get(path)?.probe.clone()) }
    fn video(&self, path: &str) -> Res<Box<dyn Video>> {
        let mut f = self.get(path)?.clone();
        f.gop = self.gop;
        if f.probe.width < 1.0 { return Err("영상이 없습니다".into()); }
        self.opened.lock().unwrap().push(path.to_string());
        Ok(Box::new(FakeVideo(f)))
    }
    fn audio(&self, path: &str, index: usize) -> Res<Box<dyn Audio>> {
        let f = self.get(path)?.clone();
        if index >= f.probe.audio { return Err("그 소리 트랙이 없습니다".into()); }
        if f.broken == Some((index, 0.0)) { return Err(BROKEN.into()); }
        Ok(Box::new(FakeAudio { f, index, pos: 0, seeks: self.seeks.clone() }))
    }
    /// 왼쪽 절반만 사람이라고 친다.
    fn matte(&self, frame: &Img) -> Option<Vec<u8>> {
        self.matte.then(|| (0..frame.w * frame.h).map(|i| if i % frame.w < frame.w / 2 { 255 } else { 0 }).collect())
    }
    fn can_matte(&self) -> bool { self.matte }
}

struct FakeVideo(File);
impl Video for FakeVideo {
    /// 빨강 = 시간, 초록 = 파일, 파랑 = 왼쪽 0 · 오른쪽 255.
    fn frame(&mut self, time: f64, max: (usize, usize)) -> Res<Arc<Img>> {
        if time < -1e-6 || time > self.0.probe.duration + 1e-6 { return Err(format!("범위를 벗어난 시간: {time}")); }
        let (mut w, mut h) = (self.0.probe.width as usize, self.0.probe.height as usize);
        if w > max.0 || h > max.1 { let k = (max.0 as f64 / w as f64).min(max.1 as f64 / h as f64); w = ((w as f64 * k).round() as usize).max(1); h = ((h as f64 * k).round() as usize).max(1); }
        let mut i = Img::new(w, h);
        for (n, p) in i.px.chunks_exact_mut(4).enumerate() { p.copy_from_slice(&[time_code(time), self.0.seed, if n % w < w / 2 { 0 } else { 255 }, 255]); }
        Ok(Arc::new(i))
    }
    fn near(&mut self, time: f64, max: (usize, usize)) -> Res<(Arc<Img>, f64)> {
        let t = if self.0.gop > 0.0 { (time / self.0.gop).floor() * self.0.gop } else { time };
        self.frame(t, max).map(|i| (i, t))
    }
}

struct FakeAudio { f: File, index: usize, pos: usize, seeks: Arc<AtomicUsize> }
impl Audio for FakeAudio {
    fn rate(&self) -> f64 { self.f.rate }
    fn channels(&self) -> usize { self.f.channels }
    /// 압축된 소리처럼 1024개 묶음의 경계로만 갈 수 있다.
    fn seek(&mut self, time: f64) -> Res<()> { self.pos = ((time.max(0.0) * self.f.rate) as usize) / 1024 * 1024; self.seeks.fetch_add(1, Ordering::Relaxed); Ok(()) }
    /// 값은 시간 / 100(둘째 트랙은 부호가 반대) 또는 잡음. 둘째 채널은 절반 크기.
    fn next(&mut self) -> Res<Option<(f64, Vec<f32>)>> {
        let total = (self.f.probe.duration * self.f.rate).round() as usize;
        if self.pos >= total { return Ok(None); }
        if self.f.broken.is_some_and(|(t, from)| t == self.index && self.pos as f64 >= from * self.f.rate) { return Err(BROKEN.into()); }
        let n = 1024.min(total - self.pos);
        let sign = if self.index == 0 { 1.0 } else { -1.0 };
        let mut out = Vec::with_capacity(n * self.f.channels);
        for i in 0..n { for c in 0..self.f.channels {
            let v = match self.f.noise { Some((t, shift)) if t == self.index => noise((self.pos + i) as i64 - shift), _ => sign * wave((self.pos + i) as f64 / self.f.rate) };
            out.push(v * if c == 0 { 1.0 } else { 0.5 });
        } }
        let t = self.pos as f64 / self.f.rate;
        self.pos += n;
        Ok(Some((t, out)))
    }
}
