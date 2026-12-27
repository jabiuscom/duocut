//! 다 만든 영상을 정한 크기보다 작은 사본으로 만든다(메신저로 보낼 때).
//! 화면 크기와 화질은 모든 운영체제가 여기서 정한 대로 하고, 압축만 저마다의 기능으로 한다.
use super::{image::Img, media::*, mix::Mixer, plan::Tone, run::{self, FPS}};
use crate::{Probe, Progress, Res};
use std::sync::Arc;

/// 사본의 모양: 화면 크기(바로 세운 것)와, 영상·소리에 쓸 양(초당 비트).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rate { pub size: (usize, usize), pub video: u32, pub audio: u32 }

/// 짧은 쪽 360점이 초당 이보다 적으면 무엇이 찍혔는지 알아보기 어렵다.
const FLOOR: f64 = 150_000.0;
/// 장면과 소리의 자리를 적어 두는 데 드는 양.
const INDEX: f64 = 8_000.0;
/// 압축기는 바란 양을 조금 넘기기도 한다.
const MARGIN: f64 = 0.95;

/// 볼 만하게 만드는 데 1초에 드는 가장 적은 양(비트). low는 이 운영체제가 만들 수 있는 가장 적은 소리의 양이다.
fn least(low: f64) -> f64 { (FLOOR + low + INDEX) / MARGIN }
/// 1초에 room비트를 쓸 때의 모양. 짧은 쪽은 side점까지만 줄인다.
fn fit(i: &Probe, room: f64, low: f64, side: f64) -> Rate {
    let room = room * MARGIN - INDEX;
    let audio = if room < 400_000.0 { low } else { 96_000.0 };
    let video = room - audio;
    // 한 점에 0.02비트쯤 쓸 때가 가장 낫다. 글자가 많은 화면은 클수록 잘 보이고, 얼굴처럼 움직이는 그림은 이보다 키우면 뭉개진다(맥에서 재어 본 값).
    let (short, long) = (i.width.min(i.height), i.width.max(i.height));
    // 아무리 자리가 남아도 4K까지만 한다. 그보다 크면 H.264 레벨 6이 되는데(맥에서 확인), 그것을 틀지 못하는 휴대폰이 많다.
    let k = (video.max(0.0) / (FPS * 0.02 * i.width * i.height)).sqrt().max(side / short).min(1.0).min(2160.0 / short).min(3840.0 / long);
    // 짝수로 맞추되 원본보다 크게 하지 않는다(1081점은 1080점으로).
    let even = |v: f64| ((v * k / 2.0).round() as usize).min(v as usize / 2).max(1) * 2;
    Rate { size: (even(i.width), even(i.height)), video: video.clamp(FLOOR, 60e6) as u32, audio: audio as u32 }
}

/// path의 사본을 bytes보다 작게 to에 만든다. write가 (쓸 파일, 모양, 진행)을 받아 한 번 압축한다.
pub fn shrink(i: &Probe, path: &str, to: &str, bytes: u64, low: f64, progress: Progress, write: &dyn Fn(&str, Rate, Progress) -> Res<()>) -> Res<()> {
    if i.width < 2.0 || i.height < 2.0 || i.duration <= 0.0 { return Err(format!("영상이 아닌 파일입니다: {}", name(path))); }
    // 같은 파일을 다르게 적은 것(대소문자, 바로 가기)도 원본이다.
    if path == to || std::fs::canonicalize(to).is_ok_and(|t| std::fs::canonicalize(path).is_ok_and(|p| p == t)) { return Err("원본 자리에는 작은 사본을 만들 수 없습니다".into()); }
    // 다 만들 때까지는 다른 이름으로 쓴다. to에는 온전한 파일만 놓인다.
    let part = format!("{to}.part.mp4");
    let r = tries(i, path, &part, bytes, low, progress, write).and_then(|_| std::fs::rename(&part, to).map_err(|e| format!("작게 만든 영상을 저장하지 못했습니다: {e}")));
    if r.is_err() { let _ = std::fs::remove_file(&part); }
    r
}
fn tries(i: &Probe, path: &str, part: &str, bytes: u64, low: f64, progress: Progress, write: &dyn Fn(&str, Rate, Progress) -> Res<()>) -> Res<()> {
    let size = |p: &str| std::fs::metadata(p).map(|m| m.len()).map_err(|e| format!("파일을 읽지 못했습니다: {e}"));
    // 이미 작으면 화질을 버릴 까닭이 없다.
    if size(path)? < bytes && path.to_lowercase().ends_with(".mp4") { return std::fs::copy(path, part).map(|_| progress(1.0)).map_err(|e| format!("영상을 복사하지 못했습니다: {e}")); }
    let (mut room, mb) = (bytes as f64 * 8.0 / i.duration, (bytes as f64 / 1e6).round().max(1.0));
    if room < least(low) {
        let span = |secs: f64, round: fn(f64) -> f64| if secs < 60.0 { format!("{}초", round(secs)) } else { format!("{}분", round(secs / 60.0)) };
        return Err(format!("영상이 너무 길어서({}) 보낼 수 있는 크기({mb}MB)로 줄이면 알아볼 수 없습니다. {}쯤까지 보낼 수 있으니, 짧게 나누어 보내 주세요.", span(i.duration, f64::ceil), span(bytes as f64 * 8.0 / least(low), f64::floor)));
    }
    // 모자라면 화면을 줄이되, 처음에는 짧은 쪽을 360점보다 줄이지 않는다.
    let whole = i.width.min(i.height).min(360.0);
    let mut side = whole;
    for (a, b) in [(0.0, 0.8), (0.8, 0.95), (0.95, 1.0)] {   // 다시 하더라도 진행률이 뒤로 가지 않게
        write(part, fit(i, room, low, side), &|f| progress(a + (b - a) * f.clamp(0.0, 1.0)))?;
        let got = size(part)?;
        if got < bytes { progress(1.0); return Ok(()); }
        // 움직임이 많은 영상은 바란 것보다 크게 나온다. 넘친 만큼 더 낮춰 다시 한다.
        // 압축기가 화질을 끝까지 낮춰도 그보다 줄지 않는 영상이 있다. 그때는 화면이 작아져야 줄어들므로 화면도 함께 줄인다(3분의 2까지).
        let k = bytes as f64 / got as f64 * 0.92;
        (room, side) = (room * k, (side * k.sqrt()).max(whole * 2.0 / 3.0));
    }
    Err(format!("움직임이 너무 많은 영상이라 {mb}MB보다 작게 만들지 못했습니다. 짧게 나누어 보내 주세요."))
}

/// 공통 코드로 한 번 압축한다: 장면을 차례로 줄이고, 소리 트랙은 모두 하나로 섞어 sink에 쓴다.
pub fn copy(media: Arc<dyn Media>, i: &Probe, path: &str, (w, h): (usize, usize), sink: Box<dyn Sink>, progress: Progress) -> Res<()> {
    let mut video = media.video(path)?;
    let tones = (0..i.audio).map(|track| Tone { path: path.into(), track, out: 0.0, len: i.duration, at: 0.0, speed: 1.0, volume: 1.0, repeat: None, fade: 0.0, duck: vec![] }).collect();
    run::write(sink, i.duration, Mixer::with(media, tones), progress, |t| -> Res<Img> { video.frame(t, (w, h)).map(|f| f.scaled(w, h)) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn film(secs: f64, w: f64, h: f64) -> Probe { Probe { duration: secs, width: w, height: h, audio: 1 } }

    #[test]
    fn 길이에_맞는_크기와_화질을_고른다() {
        let pick = |i: &Probe, mb: f64, low: f64| { let room = mb * 8e6 / i.duration; (room >= least(low)).then(|| fit(i, room, low, 360.0)) };
        // 짧으면 원래 크기 그대로, 길면 화면을 줄이고, 비율은 지킨다.
        let short = pick(&film(60.0, 1920.0, 1080.0), 49.0, 64e3).unwrap();
        assert_eq!((short.size, short.audio), ((1920, 1080), 96_000));
        let ten = pick(&film(600.0, 1920.0, 1080.0), 49.0, 64e3).unwrap();
        assert!(ten.size.1 >= 360 && ten.size.1 < 720 && ten.audio == 96_000, "{ten:?}");
        let long = pick(&film(1650.0, 1920.0, 1080.0), 49.0, 64e3).unwrap();
        assert_eq!((long.size, long.audio), ((674, 380), 64_000));
        assert_eq!(pick(&film(1650.0, 3440.0, 1440.0), 49.0, 64e3).unwrap().size, (860, 360), "짧은 쪽은 360점까지만 줄인다");
        // 세로 영상, 원래 작은 영상.
        assert_eq!(pick(&film(1650.0, 1080.0, 1920.0), 49.0, 64e3).unwrap().size, (380, 674));
        assert_eq!(pick(&film(1500.0, 320.0, 180.0), 49.0, 64e3).unwrap().size, (320, 180));
        // 가로·세로가 홀수인 영상도 원본보다 커지지 않는다.
        assert_eq!(pick(&film(2.0, 1081.0, 721.0), 49.0, 64e3).unwrap().size, (1080, 720));
        // 아주 큰 영상은 짧아도 4K까지.
        for (w, h, want) in [(3840.0, 2160.0, (3840, 2160)), (7680.0, 4320.0, (3840, 2160)), (4320.0, 7680.0, (2160, 3840)), (4096.0, 4096.0, (2160, 2160)), (8192.0, 1024.0, (3840, 480))] { assert_eq!(pick(&film(2.0, w, h), 49.0, 64e3).unwrap().size, want); }
        for secs in [1.0, 20.0, 61.0, 333.0, 901.0, 1400.0] { for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (886.0, 1920.0), (3440.0, 1440.0)] {
            let r = pick(&film(secs, w, h), 49.0, 64e3).unwrap();
            assert!(r.size.0 % 2 == 0 && r.size.1 % 2 == 0 && r.size.0 as f64 <= w && r.size.1 as f64 <= h, "{r:?}");
            assert!((r.size.0 as f64 / r.size.1 as f64 / (w / h) - 1.0).abs() < 0.01, "{w}x{h} → {r:?}");
            // 정한 양을 다 써도 자리가 남는다.
            assert!((r.video + r.audio) as f64 / 8.0 * secs < 49e6 * 0.96, "{r:?}");
        } }
        // 너무 길면 만들지 않는다.
        assert!(pick(&film(1800.0, 1920.0, 1080.0), 49.0, 64e3).is_none());
        assert!(pick(&film(1600.0, 1920.0, 1080.0), 49.0, 96e3).is_none(), "소리를 더 줄이지 못하는 운영체제");
    }

    #[test]
    fn 넘치면_낮춰서_다시_하고_실패하면_남기지_않는다() {
        let dir = std::env::temp_dir().join(format!("duocut-small-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let at = |n: &str| dir.join(n).to_string_lossy().to_string();
        let (src, to) = (at("큰 영상.mp4"), at("작은 영상.mp4"));
        std::fs::write(&src, vec![7u8; 3_000_000]).unwrap();
        let i = film(10.0, 640.0, 360.0);
        let left = || { let mut v: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect(); v.sort(); v };
        // 첫 번째는 넘치고 두 번째는 들어간다.
        let (asked, seen) = (Mutex::new(vec![]), Mutex::new(vec![]));
        let rates = || std::mem::take(&mut *asked.lock().unwrap());
        let over = |by: f64| { let asked = &asked; move |p: &str, r: Rate, f: Progress| { asked.lock().unwrap().push(r); f(0.5); std::fs::write(p, vec![0u8; ((r.video + r.audio) as f64 / 8.0 * 10.0 * by) as usize]).map_err(|e| e.to_string()) } };
        shrink(&i, &src, &to, 1_000_000, 64e3, &|f| seen.lock().unwrap().push(f), &over(1.1)).unwrap();
        assert!(std::fs::metadata(&to).unwrap().len() < 1_000_000);
        let r = rates();
        assert!(r.len() == 2 && r[1].video < r[0].video, "{r:?}");
        let seen = seen.into_inner().unwrap();
        assert!(seen.is_sorted() && seen.last() == Some(&1.0), "진행률은 뒤로 가지 않는다: {seen:?}");
        assert_eq!(left(), ["작은 영상.mp4", "큰 영상.mp4"].map(String::from));
        std::fs::remove_file(&to).unwrap();
        // 압축기가 이 크기의 화면에서는 더 줄이지 못하는 영상(한 점에 0.04비트는 드는 것). 화면을 줄여서 다시 한다.
        let stiff = |p: &str, r: Rate, _: Progress| { asked.lock().unwrap().push(r); let v = f64::max(r.video as f64, (r.size.0 * r.size.1) as f64 * 30.0 * 0.04); std::fs::write(p, vec![0u8; ((v + r.audio as f64) / 8.0 * 10.0) as usize]).map_err(|e| e.to_string()) };
        shrink(&film(10.0, 1920.0, 1080.0), &src, &to, 300_000, 64e3, &|_| {}, &stiff).unwrap();
        let r = rates();
        assert!(r.len() == 2 && r[0].size.1 >= 360 && (240..360).contains(&r[1].size.1) && r[1].video == 150_000, "{r:?}");
        assert!(std::fs::metadata(&to).unwrap().len() < 300_000);
        std::fs::remove_file(&to).unwrap();
        // 세 번 해도 넘치면, 또는 쓰다가 실패하면 아무것도 남기지 않는다. 길이 탓이 아니므로 길다고 말하지 않는다.
        let same = |p: &str, r: Rate, _: Progress| { asked.lock().unwrap().push(r); std::fs::write(p, vec![0u8; 1_000_000]).map_err(|e| e.to_string()) };
        for bytes in [1_000_000, 295_000] {
            let e = shrink(&i, &src, &to, bytes, 64e3, &|_| {}, &same).unwrap_err();
            assert!(e.contains("작게 만들지 못했습니다") && !e.contains("길어서"), "{e}");
            assert_eq!(rates().len(), 3);
        }
        assert!(shrink(&i, &src, &to, 1_000_000, 64e3, &|_| {}, &|p, _, _| { std::fs::write(p, b"half").unwrap(); Err("디스크가 가득 찼습니다".into()) }).unwrap_err().contains("디스크"));
        assert!(shrink(&film(3600.0, 640.0, 360.0), &src, &to, 1_000_000, 64e3, &|_| {}, &|_, _, _| panic!("부르면 안 된다")).unwrap_err().contains("너무 길어서(60분)"));
        // 한도를 조금 넘긴 영상에서도 두 숫자가 같아 보이지 않게, 영상의 길이는 올리고 한도는 내려 적는다.
        let e = shrink(&film(1690.0, 640.0, 360.0), &src, &to, 2_999_999, 64e3, &|_| {}, &|_, _, _| panic!("부르면 안 된다")).unwrap_err();
        assert!(e.contains("너무 길어서(29분)") && e.contains("(3MB)") && e.contains("1분쯤까지"), "{e}");
        assert!(shrink(&film(0.0, 0.0, 0.0), &src, &to, 1_000_000, 64e3, &|_| {}, &same).unwrap_err().contains("영상이 아닌 파일"));
        // 원본을 다르게 적어도 알아본다(대소문자를 가리지 않는 디스크에서는 그것까지).
        for own in [at("큰 영상.mp4"), at("./큰 영상.mp4"), at("큰 영상.MP4")] { if std::path::Path::new(&own).exists() { assert!(shrink(&i, &src, &own, 1_000_000, 64e3, &|_| {}, &same).unwrap_err().contains("원본 자리"), "{own}"); } }
        assert_eq!(left(), ["큰 영상.mp4"]);
        assert_eq!(std::fs::metadata(&src).unwrap().len(), 3_000_000, "원본은 그대로다");
        // 이미 작은 mp4는 그대로 복사한다.
        shrink(&i, &src, &to, 3_000_001, 64e3, &|_| {}, &|_, _, _| panic!("부르면 안 된다")).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), std::fs::read(&src).unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
