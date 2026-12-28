//! 앞을 잘라 낸 영상, 조각으로 저장한 영상, 트랙마다 조금씩 늦게 시작하는 영상도 화면과 소리가 제때 나오는지 진짜 엔진으로 본다. 파일을 만드는 법은 samples.py에 있다.
use duocut_core::{Clip, Project};
use duocut_engine::{Engine, Native};

/// 장면의 회색 밝기로 몇 번째 장면인지 알아낸다(src/soft/round.rs의 which와 같다).
fn which(p: &Project, t: f64, png: &str) -> i64 {
    Native.snapshot(p, t, None, png).unwrap_or_else(|e| panic!("{} {t}초: {e}", p.screen_path));
    let i = image::open(png).unwrap().to_luma8();
    let level = |x: u32| i.get_pixel(i.width() * x / 4, i.height() * 5 / 8).0[0] as f64;
    ((level(1) - 40.0) / 6.0).round().clamp(0.0, 29.0) as i64 + ((level(3) - 40.0) / 20.0).round().max(0.0) as i64 * 30
}

#[test]
fn 화면과_소리가_제때_나온다() {
    let dir = std::env::temp_dir().join(format!("duocut-times-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let png = dir.join("장면.png").to_string_lossy().to_string();
    let mut wrong = vec![];
    // (파일, 길이, 0초에 보이는 장면, 장면이 시작하는 시간, 소리가 나기 시작하는 시간)
    for (name, secs, skip, start, sound) in [("clock.mp4", 2.0, 0, 0.0, 1.0), ("cut.mp4", 1.5, 15, 0.0, 0.5), ("pieces.mp4", 2.0, 0, 0.0, 1.0), ("late.mp4", 2.04, 0, 0.04, 1.01)] {
        let path = format!("{}/tests/{name}", env!("CARGO_MANIFEST_DIR"));
        let info = Native.probe(&path).unwrap();
        if (info.duration - secs).abs() > 0.05 || info.audio != 1 { wrong.push(format!("{name}: 길이 {}초, 소리 트랙 {}개", info.duration, info.audio)); }
        let p = Project::new(&path, None, info.duration, 0.0);
        for n in [0i64, 1, 12, 31, 43].into_iter().filter(|n| skip + n < 60) {
            let got = which(&p, start + (n as f64 + 0.5) / 30.0, &png);
            if got != skip + n { wrong.push(format!("{name}: {}번째 장면이어야 하는데 {got}번째", skip + n)); }
        }
        // 맥의 영상 기능(AVFoundation)은 ffmpeg가 조각으로 저장한 파일의 소리를 0.044초 이르게 읽는다. 다른 맥 앱에서도 그렇다.
        let sound = if cfg!(target_os = "macos") && name == "pieces.mp4" { sound - 0.044 } else { sound };
        // 30ms 간격의 크기에서 소리가 나기 시작하는 칸.
        let db = &Native.envelopes(&path).unwrap()[0];
        let on = db.iter().position(|x| *x > -30.0).map_or(-1.0, |i| i as f64 * 0.03);
        if !(sound - 0.031..=sound + 0.016).contains(&on) { wrong.push(format!("{name}: 소리가 {sound}초가 아니라 {on:.2}초의 칸에서 난다")); }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// 조각이 많아도 길이가 그대로이고, 마지막 조각까지 제 장면이 나온다. 맥에서 조각의 끝을 버림해 영상이 갈수록 짧아진 적이 있다.
#[test]
fn 조각이_많아도_어긋나지_않는다() {
    let dir = std::env::temp_dir().join(format!("duocut-pieces-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (png, out) = (dir.join("장면.png").to_string_lossy().to_string(), dir.join("완성.mp4").to_string_lossy().to_string());
    let path = format!("{}/tests/clock.mp4", env!("CARGO_MANIFEST_DIR"));
    let mut p = Project::new(&path, None, 2.0, 0.0);
    // 7장짜리 조각 여든 개. 조각마다 원본의 다른 곳에서 가져온다
    let from = |i: usize| (i * 11 % 50) as i64;
    p.clips = Some((0..80).map(|i| { let a = from(i); Clip { id: format!("c{i}"), path: path.clone(), face: None, start: a as f64 / 30.0, end: (a + 7) as f64 / 30.0, offset: None, volume: None, voice: None, cams: vec![] } }).collect());
    p.duration = 560.0 / 30.0;
    Native.export(&p, &out, &|_| {}).unwrap();
    let made = Native.probe(&out).unwrap().duration;
    let whole = Project::new(&out, None, made, 0.0);
    // 조각의 첫 장과 끝 장. 뒤로 갈수록 밀리면 끝쪽에서 다른 조각의 장면이 나온다
    let wrong: Vec<String> = [0usize, 39, 40, 78, 79].into_iter().flat_map(|i| [(i, 0i64), (i, 6)]).filter_map(|(i, k)| {
        let got = which(&whole, (i as f64 * 7.0 + k as f64 + 0.5) / 30.0, &png);
        (got != from(i) + k).then(|| format!("{i}번째 조각의 {k}번째 장: {}이어야 하는데 {got}", from(i) + k))
    }).collect();
    let _ = std::fs::remove_dir_all(&dir);
    assert!((made - p.duration).abs() < 0.002 && wrong.is_empty(), "길이 {made}초({}초여야 한다)\n{}", p.duration, wrong.join("\n"));
}
