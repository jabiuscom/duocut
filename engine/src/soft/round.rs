//! 시험용: 영상을 진짜 파일로 썼다가 다시 읽어, 제때의 장면·색·소리가 나오는지 본다.
//! 쓰고 읽는 곳마다 같은 시험을 돌린다(윈도우: Media Foundation, 개발용: ffmpeg).
use super::{image::Img, media::{Audio, Media, Sink, Video}, mix::Mixer, plan::Tone, run};
use crate::{Probe, Res};
use duocut_core::Project;
use std::sync::{atomic::{AtomicUsize, Ordering}, Arc};

pub const W: usize = 1280;
pub const H: usize = 720;
pub const RED: [u8; 3] = [200, 40, 40];
pub const BLUE: [u8; 3] = [40, 40, 200];

/// 시험할 곳: 읽는 쪽과, 파일을 쓰는 쪽을 여는 방법(파일, 크기, 영상과 소리에 쓸 양).
pub struct Kit { pub media: Arc<dyn Media>, pub open: Box<dyn Fn(&str, (usize, usize), Option<(u32, u32)>) -> Res<Box<dyn Sink>>> }

/// 시험용 영상(1280×720, 30장/초). 장면마다 밝기가 달라서, 다시 읽었을 때 몇 번째 장면인지 정확히 알 수 있다.
/// 위쪽 띠는 색 확인용(왼쪽 빨강, 오른쪽 파랑)이고, 아래는 회색(왼쪽 = 그 초의 몇 번째 장면, 오른쪽 = 몇 초째)이다.
/// 소리는 처음 1초가 조용하고, 그 뒤로 440Hz 소리가 난다.
struct Clock { secs: f64 }
fn shade_frame(n: usize) -> u8 { 40 + (n % 30) as u8 * 6 }
pub fn shade_sec(n: usize) -> u8 { 40 + (n / 30) as u8 * 20 }

struct ClockVideo;
impl Video for ClockVideo {
    fn frame(&mut self, time: f64, _: (usize, usize)) -> Res<Arc<Img>> {
        let n = (time * 30.0 + 1e-3).floor().max(0.0) as usize;
        let mut i = Img::new(W, H);
        for (k, p) in i.px.chunks_exact_mut(4).enumerate() {
            let (left, top) = (k % W < W / 2, k / W < H / 4);
            let c = match (top, left) { (true, true) => RED, (true, false) => BLUE, (false, true) => [shade_frame(n); 3], (false, false) => [shade_sec(n); 3] };
            p.copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
        Ok(Arc::new(i))
    }
}
struct ClockAudio { pos: usize, total: usize }
impl Audio for ClockAudio {
    fn rate(&self) -> f64 { 48000.0 }
    fn channels(&self) -> usize { 2 }
    fn seek(&mut self, time: f64) -> Res<()> { self.pos = ((time.max(0.0) * 48000.0) as usize).min(self.total); Ok(()) }
    fn next(&mut self) -> Res<Option<(f64, Vec<f32>)>> {
        if self.pos >= self.total { return Ok(None); }
        let n = 1024.min(self.total - self.pos);
        let one = |i: usize| if i < 48000 { 0.0 } else { ((i as f64 * 440.0 * std::f64::consts::TAU / 48000.0).sin() * 0.25) as f32 };
        let out = (self.pos..self.pos + n).flat_map(|i| [one(i), one(i)]).collect();
        let t = self.pos as f64 / 48000.0;
        self.pos += n;
        Ok(Some((t, out)))
    }
}
impl Media for Clock {
    fn probe(&self, _: &str) -> Res<Probe> { Ok(Probe { duration: self.secs, width: W as f64, height: H as f64, audio: 1 }) }
    fn video(&self, _: &str) -> Res<Box<dyn Video>> { Ok(Box::new(ClockVideo)) }
    fn audio(&self, _: &str, _: usize) -> Res<Box<dyn Audio>> { Ok(Box::new(ClockAudio { pos: 0, total: (self.secs * 48000.0) as usize })) }
}

/// 시험이 끝나면 지워지는 임시 폴더.
pub struct Room(std::path::PathBuf);
impl Room {
    pub fn new() -> Room {
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!("duocut-round-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&d).unwrap();
        Room(d)
    }
    pub fn path(&self, name: &str) -> String { self.0.join(name).to_string_lossy().to_string() }
    /// 시험용 영상 4초를 mp4로 쓴다.
    pub fn film(&self, kit: &Kit, name: &str) -> String {
        let src = self.path("clock.mp4");   // 이름만 쓰인다. 내용은 Clock이 만든다
        std::fs::write(&src, b"").unwrap();
        let out = self.path(name);
        run::export(Arc::new(Clock { secs: 4.0 }), &Project::new(&src, None, 4.0, 0.0), |size| (kit.open)(&out, size, None), &|_| {}).expect("mp4 쓰기");
        out
    }
    /// 카메라의 잡티처럼 장면마다 달라지는 점이 가득해서 잘 눌러지지 않는 영상. 소리는 위의 영상과 같고, 위쪽 띠는 색을 보는 곳이다.
    fn busy(&self, kit: &Kit, name: &str, (w, h): (usize, usize), secs: f64) -> String {
        let out = self.path(name);
        let mut seed = 0x2545_F491u32;
        let noise: Vec<u8> = (0..4099).map(|_| { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; 60 + (seed >> 25) as u8 }).collect();
        // 열 장을 그려 두고 돌려 쓴다(장면마다 그리면 개발용 빌드에서 오래 걸린다).
        let shots: Vec<Img> = (0..10).map(|n| {
            let mut i = Img::new(w, h);
            for (y, row) in i.px.chunks_exact_mut(w * 4).enumerate() { for (x, p) in row.chunks_exact_mut(4).enumerate() {
                let c = if y < h / 4 { if x < w / 2 { RED } else { BLUE } } else { [noise[(x / 8 + n / 2 + y / 8 * 977) % 4099] / 2 + noise[(x + y * 1009 + n * 2003) % 4099] / 12; 3] };
                p.copy_from_slice(&[c[0], c[1], c[2], 255]);
            } }
            i
        }).collect();
        let (tone, mut turn) = (Tone { path: String::new(), track: 0, out: 0.0, len: secs, at: 0.0, speed: 1.0, volume: 1.0, repeat: None, fade: 0.0, duck: vec![] }, shots.iter().cycle());
        run::write((kit.open)(&out, (w, h), None).expect("mp4 열기"), secs, Mixer::with(Arc::new(Clock { secs }), vec![tone]), &|_| {}, |_| Ok(turn.next().unwrap().clone())).expect("mp4 쓰기");
        out
    }
    /// 지금 있는 파일들. 맥은 mp4를 다 쓴 뒤 제 임시 파일(.sb-)을 조금 늦게 지우므로, 그것이 있으면 1초까지 기다려 본다.
    pub fn files(&self) -> Vec<String> {
        for n in 0.. {
            let mut v: Vec<String> = std::fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
            if n < 20 && v.iter().any(|f| f.contains(".sb-")) { std::thread::sleep(std::time::Duration::from_millis(50)); continue; }
            v.sort();
            return v;
        }
        unreachable!()
    }
}
impl Drop for Room { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

/// 장면의 회색 밝기로 몇 번째 장면인지 알아낸다.
pub fn which(f: &Img) -> i64 {
    let level = |x: usize, y: usize| { let p = f.at(x, y); (p[0] as f64 + p[1] as f64 + p[2] as f64) / 3.0 };
    let n = ((level(f.w / 4, f.h * 5 / 8) - 40.0) / 6.0).round().clamp(0.0, 29.0) as i64;
    let s = ((level(f.w * 3 / 4, f.h * 5 / 8) - 40.0) / 20.0).round().max(0.0) as i64;
    s * 30 + n
}
pub fn close(p: [u8; 4], want: [u8; 3], by: u8) -> bool { (0..3).all(|i| p[i].abs_diff(want[i]) <= by) }

pub fn 제때의_장면이_나온다(kit: &Kit) {
    let room = Room::new();
    let out = room.film(kit, "times.mp4");
    let info = kit.media.probe(&out).expect("정보 읽기");
    assert_eq!((info.width, info.height, info.audio), (W as f64, H as f64, 1), "{info:?}");
    assert!((info.duration - 4.0).abs() < 0.2, "길이 {}", info.duration);
    let mut v = kit.media.video(&out).expect("영상 열기");
    // 차례로, 앞으로 건너뛰어, 거꾸로 읽는다. 시간은 그 장면이 보이는 동안의 한가운데다.
    // 한 장이라도 밀려 적히면 안 된다. 화면이 소리와 어긋난다.
    for n in [16i64, 17, 18, 31, 46, 91, 61, 115, 0, 1, 16, 60] {
        let t = (n as f64 + 0.5) / 30.0;
        let f = v.frame(t, (W, H)).unwrap_or_else(|e| panic!("{t:.3}초 읽기: {e}"));
        assert_eq!((f.w, f.h), (W, H), "{t:.3}초의 크기");
        assert_eq!(which(&f), n, "{t:.3}초의 장면");
    }
    // 끝을 넘긴 시간은 마지막 장면이다.
    assert_eq!(which(&v.frame(99.0, (W, H)).expect("끝을 넘긴 시간")), 119, "끝을 넘긴 시간에는 마지막 장면");
    // 대충 찾기는 그 시간이나 그 앞의 장면을 주고, 알려 준 시간이 그 장면과 맞는다.
    let (img, at) = v.near(3.0, (W, H)).expect("대충 찾기");
    assert!((0.0..=3.0 + 1e-3).contains(&at), "대충 찾은 시간 {at}");
    assert_eq!((at * 30.0).round() as i64, which(&img), "대충 찾은 장면과 알려 준 시간({at})이 맞지 않는다");
}

/// 다른 프로그램(ffmpeg)이 만든 파일. OBS처럼 장면의 순서를 바꿔 담은(B 프레임) 2초짜리다. 만드는 법은 tests/samples.py에 있다.
pub fn 다른_곳에서_찍은_영상도_장면이_빠지지_않는다(kit: &Kit) {
    for name in ["clock.mp4", "clock.mkv"] {
        let mut v = kit.media.video(&format!("{}/tests/{name}", env!("CARGO_MANIFEST_DIR"))).expect("영상 열기");
        for n in [0i64, 1, 2, 3, 16, 17, 45, 46, 47, 30, 58, 59] {
            let f = v.frame((n as f64 + 0.5) / 30.0, (W, H)).unwrap_or_else(|e| panic!("{name} {n}번째: {e}"));
            assert_eq!(which(&f), n, "{name}의 장면");
        }
        assert_eq!(which(&v.frame(99.0, (W, H)).expect("끝을 넘긴 시간")), 59, "{name}: 끝을 넘긴 시간에는 마지막 장면");
    }
}

/// 앞을 잘라 낸 영상, 조각으로 저장한 영상, 트랙마다 조금씩 늦게 시작하는 영상(tests/samples.py). 화면도 소리도 제때 나와야 한다.
pub fn 잘라_내거나_늦춘_영상도_제때_나온다(kit: &Kit) {
    // (파일, 길이, 0초에 보이는 장면, 장면이 시작하는 시간, 소리가 나기 시작하는 시간)
    for (name, secs, skip, start, sound) in [("clock.mp4", 2.0, 0, 0.0, 1.0), ("cut.mp4", 1.5, 15, 0.0, 0.5), ("pieces.mp4", 2.0, 0, 0.0, 1.0), ("late.mp4", 2.04, 0, 0.04, 1.01)] {
        let path = format!("{}/tests/{name}", env!("CARGO_MANIFEST_DIR"));
        let info = kit.media.probe(&path).expect("정보 읽기");
        assert!((info.duration - secs).abs() < 0.05, "{name}의 길이 {}", info.duration);
        let mut v = kit.media.video(&path).expect("영상 열기");
        for n in [0i64, 1, 2, 12, 31, 43, 44, 20, 3].into_iter().filter(|n| skip + n < 60) {
            let f = v.frame(start + (n as f64 + 0.5) / 30.0, (W, H)).unwrap_or_else(|e| panic!("{name} {n}번째: {e}"));
            assert_eq!(which(&f), skip + n, "{name}의 장면");
        }
        assert_eq!(which(&v.frame(99.0, (W, H)).expect("끝을 넘긴 시간")), 59, "{name}: 끝을 넘긴 시간에는 마지막 장면");
        // 처음부터 읽을 때와, 옮겨서 읽을 때 모두 소리의 자리가 맞아야 한다.
        for from in [0.0, sound - 0.2] {
            let mut a = kit.media.audio(&path, 0).expect("소리 열기");
            let (rate, ch) = (a.rate(), a.channels());
            if from > 0.0 { a.seek(from).expect("소리 옮기기"); }
            let mut on = None;
            while let Some((t, pcm)) = a.next().expect("소리 읽기") { if let Some(i) = pcm.chunks_exact(ch).position(|s| s[0].abs() > 0.05) { on = Some(t + i as f64 / rate); break; } }
            let on = on.expect("소리가 나야 한다");
            assert!((on - sound).abs() < 0.006, "{name}: 소리가 {sound}초가 아니라 {on:.4}초에 난다(읽기 시작한 곳 {from:.2}초)");
        }
    }
}

pub fn 크기를_바꿔도_같은_장면이다(kit: &Kit) {
    let room = Room::new();
    let out = room.film(kit, "size.mp4");
    // 처음부터 작게 열면 줄여서 준다(바란 크기보다 작지는 않다).
    let mut v = kit.media.video(&out).expect("영상 열기");
    let small = v.frame(61.5 / 30.0, (320, 180)).expect("작은 장면");
    assert!(small.w >= 320 && small.w < W && small.h >= 180 && small.h < H, "{}x{}", small.w, small.h);
    // 같은 영상에서 더 큰 그림을 달라고 하면 받을 크기를 다시 정한다.
    let big = v.frame(61.5 / 30.0, (W, H)).expect("큰 장면");
    assert_eq!((big.w, big.h), (W, H));
    assert_eq!(which(&small), which(&big), "크기만 다르고 같은 장면이어야 한다");
    assert!((which(&big) - 61).abs() <= 2, "61번째 장면이어야 하는데 {}번째", which(&big));
    let c = small.at(small.w / 4, small.h / 8);
    assert!(close(c, RED, 10), "줄인 그림의 빨강이 {RED:?}여야 하는데 {c:?}");
}

pub fn 색과_밝기가_그대로다(kit: &Kit) {
    let room = Room::new();
    let out = room.film(kit, "color.mp4");
    let f = kit.media.video(&out).expect("영상 열기").frame(75.5 / 30.0, (W, H)).expect("장면 읽기");
    // 밝기: 2초대의 장면은 오른쪽 회색이 80이다. 어긋나면 밝기 범위(16~235)를 잘못 적었거나 잘못 읽은 것이다.
    let gray = f.at(W * 3 / 4, H * 5 / 8);
    assert!(close(gray, [shade_sec(75); 3], 4), "회색이 80이어야 하는데 {gray:?}");
    // 색: 어긋나면 색 기준(BT.709)을 잘못 적었거나 잘못 읽은 것이다.
    let (r, b) = (f.at(W / 4, H / 8), f.at(W * 3 / 4, H / 8));
    assert!(close(r, RED, 8), "빨강이 {RED:?}여야 하는데 {r:?}");
    assert!(close(b, BLUE, 8), "파랑이 {BLUE:?}여야 하는데 {b:?}");
}

pub fn 소리가_제때_난다(kit: &Kit) {
    let room = Room::new();
    let out = room.film(kit, "sound.mp4");
    let mut a = kit.media.audio(&out, 0).expect("소리 열기");
    let (rate, ch) = (a.rate(), a.channels());
    assert!(rate >= 8000.0 && (1..=2).contains(&ch), "{rate}Hz {ch}채널");
    // 끝까지 읽어, 알려 준 시간의 자리에 첫 채널을 늘어놓는다.
    let mut line = vec![0f32; (rate * 6.0) as usize];
    let mut end = 0usize;
    while let Some((t, pcm)) = a.next().expect("소리 읽기") {
        assert!(pcm.iter().all(|v| v.is_finite() && v.abs() <= 1.5), "소리 값이 이상하다");
        let at = (t.max(0.0) * rate).round() as usize;
        for (i, s) in pcm.chunks_exact(ch).enumerate() { if let Some(x) = line.get_mut(at + i) { *x = s[0]; } }
        end = end.max(at + pcm.len() / ch);
        assert!(end < line.len(), "소리가 끝나지 않는다");
    }
    let secs = end as f64 / rate;
    assert!((secs - 4.0).abs() < 0.3, "소리 길이 {secs}초");
    let loud = |from: f64, to: f64| { let x = &line[(from * rate) as usize..(to * rate) as usize]; (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt() };
    // 처음 1초는 조용하고 그 뒤로 소리가 난다(크기 0.25인 소리의 평균 크기는 0.18쯤).
    assert!(loud(0.1, 0.9) < 0.02, "조용해야 할 곳의 크기 {}", loud(0.1, 0.9));
    assert!((0.1..0.3).contains(&loud(1.1, 3.8)), "소리가 나야 할 곳의 크기 {}", loud(1.1, 3.8));
    // 옮겼다가 다시 읽을 수 있다.
    a.seek(2.0).expect("소리 옮기기");
    let (t, _) = a.next().expect("옮긴 뒤 읽기").expect("옮긴 뒤에도 소리가 있다");
    assert!((1.5..=2.1).contains(&t), "2초로 옮겼는데 {t}초가 나왔다");
}

/// shrink(원본, 사본, 크기)가 정한 크기보다 작으면서 제대로 보이고 들리는 사본을 만드는지. off는 색이 이만큼까지는 달라도 된다는 값.
pub fn 작은_사본을_만든다(kit: &Kit, shrink: &dyn Fn(&str, &str, u64) -> Res<()>, off: u8) {
    let room = Room::new();
    // 개발용 빌드는 그림 계산이 몇십 배 느려서 짧은 영상으로 한다.
    let secs = if cfg!(debug_assertions) { 6.0 } else { 20.0 };
    let src = room.busy(kit, "src.mp4", (960, 540), secs);
    let (to, limit, size) = (room.path("small.mp4"), secs as u64 * 40_000, |p: &str| std::fs::metadata(p).map_or(0, |m| m.len()));
    assert!(size(&src) > limit * 2, "시험용 영상이 너무 작다: {}", size(&src));
    shrink(&src, &to, limit).expect("작게 만들기");
    assert!(size(&to) > limit / 10 && size(&to) < limit, "사본의 크기 {}", size(&to));
    let (a, b) = (kit.media.probe(&src).expect("원본 정보"), kit.media.probe(&to).expect("사본 정보"));
    assert!((a.duration - b.duration).abs() < 0.1, "길이 {} → {}", a.duration, b.duration);
    assert!(b.width < a.width && b.height >= 360.0 && (b.width / b.height - a.width / a.height).abs() < 0.01, "크기 {}x{} → {}x{}", a.width, a.height, b.width, b.height);
    assert_eq!(b.audio, 1);
    // 처음, 가운데, 끝의 장면이 나오고 색이 제자리에 있다.
    let mut v = kit.media.video(&to).expect("사본 열기");
    for t in [0.5, secs / 2.0, secs - 0.5] {
        let f = v.frame(t, (W, H)).unwrap_or_else(|e| panic!("{t}초 읽기: {e}"));
        let (r, b) = (f.at(f.w / 4, f.h / 8), f.at(f.w * 3 / 4, f.h / 8));
        assert!(close(r, RED, off) && close(b, BLUE, off), "{t}초의 색 {r:?} {b:?}");
    }
    // 소리도 제때 난다(처음 1초만 조용하다).
    let db = run::envelopes(&*kit.media, &to).expect("사본의 소리").remove(0);
    let mean = |from: f64, to: f64| { let x = &db[(from / 0.03) as usize..(to / 0.03) as usize]; x.iter().sum::<f32>() / x.len() as f32 };
    assert!(mean(0.1, 0.9) < -40.0 && mean(1.2, secs - 0.5) > -25.0, "소리 크기 {} {}", mean(0.1, 0.9), mean(1.2, secs - 0.5));
    assert_eq!(room.files(), ["small.mp4", "src.mp4"], "만들다 쓴 파일이 남았다");
    // 볼 만하게 줄일 수 없을 만큼 길면 까닭을 알리고 아무것도 남기지 않는다.
    std::fs::remove_file(&to).unwrap();
    let e = shrink(&src, &to, limit * 3 / 10).unwrap_err();
    assert!(e.contains("너무 길어서"), "{e}");
    assert_eq!(room.files(), ["src.mp4"]);
}

/// 시험을 건너뛸 때 알린다. 통과한 시험의 글은 감춰지므로(eprintln!) 바로 쓴다.
pub fn skip(why: &str) { use std::io::Write; let _ = writeln!(std::io::stderr(), "건너뜀: {why}"); }
