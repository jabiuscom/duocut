//! 윈도우용 공통 합성 코드(soft)가 맥 엔진과 같은 장면·소리를 내는지 진짜 영상으로 견준다.
//! 영상은 ffmpeg로 그때그때 만든다(ffmpeg가 없으면 그 시험은 건너뛴다). 다른 편집으로 견주고, 견준 그림을 남기려면:
//!   DUOCUT_SOFT_PROJECT=편집.json DUOCUT_SOFT_OUT=폴더 cargo test -p duocut-engine --test soft -- --nocapture
#![cfg(target_os = "macos")]
use duocut_core::{Clip, Effect, Kind, Layout, Place, Project, Proposal};
use duocut_engine::{soft::{ff::{Ff, FfSink}, image::Img, media::{Media, Sink}, mix::{mono16, Mixer, RATE}, plan::Plan, run}, Engine, Native};
use std::sync::{atomic::{AtomicUsize, Ordering}, Arc, Mutex, Weak};

/// 시험할 때 만드는 파일은 모두 이 임시 폴더에 둔다(빈 화면도). 사용자의 자료 폴더에는 아무것도 쓰지 않는다. 마지막 시험이 끝나면 지워진다.
struct Room(String);
impl Drop for Room { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
fn room() -> Arc<Room> {
    static NOW: Mutex<Weak<Room>> = Mutex::new(Weak::new());
    static N: AtomicUsize = AtomicUsize::new(0);
    let mut now = NOW.lock().unwrap_or_else(|e| e.into_inner());
    now.upgrade().unwrap_or_else(|| {
        let dir = std::env::temp_dir().join(format!("duocut-soft-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))).to_string_lossy().to_string();
        std::fs::create_dir_all(&dir).unwrap();
        Native.home(&dir);
        let r = Arc::new(Room(dir));
        *now = Arc::downgrade(&r);
        r
    })
}
/// 통과한 시험의 글은 감춰지므로(eprintln!) 바로 쓴다.
fn skip(why: &str) { use std::io::Write; let _ = writeln!(std::io::stderr(), "건너뜀: {why}"); }
fn ffmpeg() -> Option<Arc<Ff>> { let f = Ff::find(); if f.is_none() { skip("ffmpeg가 있어야 하는 시험입니다"); } f.map(Arc::new) }
fn make(args: &[&str]) { assert!(std::process::Command::new("ffmpeg").args(["-v", "error", "-y"]).args(args).status().expect("ffmpeg 실행").success(), "{args:?}"); }
/// 말소리처럼 났다 그쳤다 하는 소리. from초부터 들려준다.
fn talk(from: f64, len: f64) -> String { format!("aevalsrc=exprs='0.4*sin(1885*(t+{from}))*gt(sin(2.3*(t+{from}))+sin(5.1*(t+{from})+1)+sin(11.3*(t+{from})+2),0.3)':s=48000:d={len}") }
const HD: [&str; 14] = ["-vf", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-c:v", "libx264", "-preset", "veryfast", "-crf", "14"];

/// 화면 녹화(말소리 + 컴퓨터 소리), 얼굴 영상, 그림, 음악으로 만든 짧은 편집. 구성·효과·글자·그림·빈 화면·자르기를 한 번씩 쓴다.
fn small(dir: &str) -> Project {
    let at = |n: &str| format!("{dir}/{n}");
    let (screen, face, png, song) = (at("a_화면.mp4"), at("a_얼굴.mp4"), at("그림.png"), at("음악.wav"));
    make(&[&["-f", "lavfi", "-i", "testsrc2=s=1280x720:r=30:d=14", "-f", "lavfi", "-i", &talk(0.0, 14.0), "-f", "lavfi", "-i", "sine=1000:d=14", "-map", "0:v", "-map", "1:a", "-map", "2:a"], &HD[..], &["-c:a", "aac", &screen]].concat());
    make(&[&["-f", "lavfi", "-i", "testsrc=s=640x480:r=30:d=14", "-f", "lavfi", "-i", &talk(0.5, 14.0), "-map", "0:v", "-map", "1:a"], &HD[..], &["-c:a", "aac", &face]].concat());
    make(&["-f", "lavfi", "-i", "sine=220:d=3", &song]);
    let mut i = Img::new(300, 200);
    for (n, p) in i.px.chunks_exact_mut(4).enumerate() { let (x, y) = (n % 300, n / 300); let a = if (20..280).contains(&x) && (20..180).contains(&y) { 255 } else { 128 }; p.copy_from_slice(&[(x * a / 300) as u8, (y * a / 200) as u8, (90 * a / 255) as u8, a as u8]); }
    std::fs::write(&png, i.png().unwrap()).unwrap();
    let clip = |id: &str, path: &str, face: Option<&str>, a: f64, b: f64| Clip { id: id.into(), path: path.into(), face: face.map(Into::into), start: a, end: b, offset: None, volume: None, voice: None, cams: vec![] };
    let mut p = Project::new(&screen, Some(&face), 16.0, 14.0);
    p.clips = Some(vec![clip("a", &screen, Some(&face), 0.0, 14.0), clip("b", &Native.blank("#336699").unwrap(), None, 0.0, 2.0)]);
    let new = |k: Kind, a: f64, b: f64| Proposal::manual(k, a, b);
    let effect = |e: Effect, a: f64, b: f64| Proposal { effect: Some(e), scale: Some(1.3), ..new(Kind::Effect, a, b) };
    p.proposals = vec![
        Proposal { offset: Some(-0.5), ..new(Kind::Sync, 0.0, 0.0) }, new(Kind::Cut, 2.0, 3.0),
        Proposal { layout: Some(Layout::FaceFull), ..new(Kind::Layout, 4.0, 6.0) }, Proposal { layout: Some(Layout::ScreenOnly), ..new(Kind::Layout, 6.0, 7.0) },
        effect(Effect::Zoom, 1.0, 2.0), effect(Effect::Mono, 7.0, 8.0), effect(Effect::Warm, 8.0, 9.0), effect(Effect::Vivid, 9.0, 10.0), effect(Effect::Blur, 10.0, 11.0),
        Proposal { text: Some("흰 배경의 제목".into()), style: Some("box".into()), place: Some(Place::Top), ..new(Kind::Text, 4.0, 8.0) },
        Proposal { text: Some("화면 아래에 나오는 자막입니다".into()), ..new(Kind::Caption, 3.0, 7.0) },
        Proposal { path: Some(png), place: Some(Place::TopLeft), scale: Some(0.3), ..new(Kind::Image, 11.0, 13.0) },
        Proposal { path: Some(song.clone()), volume: Some(0.5), ..new(Kind::Sound, 12.0, 15.0) },
    ];
    p.settings.music_path = Some(song);
    p
}

struct Set { p: Project, out: String, ff: Arc<Ff>, times: Vec<f64>, _room: Arc<Room> }
fn setup() -> Option<Set> {
    let (ff, room) = (ffmpeg()?, room());
    let given = std::env::var("DUOCUT_SOFT_PROJECT").ok();
    let out = std::env::var("DUOCUT_SOFT_OUT").unwrap_or_else(|_| format!("{}/{:?}", room.0, std::thread::current().id()));
    std::fs::create_dir_all(&out).unwrap();
    let times = std::env::var("DUOCUT_SOFT_TIMES").ok().map(|t| t.split(',').filter_map(|x| x.parse().ok()).collect())
        .unwrap_or(if given.is_some() { vec![3.5, 4.5, 6.0, 9.0, 14.0, 20.0] } else { vec![0.5, 1.5, 2.5, 4.0, 5.5, 6.5, 7.5, 8.5, 9.5, 11.0, 14.0] });
    let mut p = match given { Some(f) => Project::load(&std::fs::read(f).expect("편집 파일")).expect("편집 파일"), None => small(&out) };
    // 공통 코드에는 배경 지우기가 없다. 나머지를 견주려고 양쪽 모두 끈다.
    p.settings.remove_background = false;
    Some(Set { p, out, ff, times, _room: room })
}

#[test]
fn 맥_엔진과_같은_장면() {
    let Some(Set { p, out, ff, times, _room }) = setup() else { return };
    let mut worst = 0.0f64;
    for t in times {
        let (a, b) = (format!("{out}/mac_{t}.png"), format!("{out}/soft_{t}.png"));
        Native.snapshot(&p, t, Some(540.0), &a).unwrap();
        let began = std::time::Instant::now();
        run::snapshot(ff.clone(), &p, t, Some(540.0), &b).unwrap();
        let (m, s) = (Img::open(&a).unwrap(), Img::open(&b).unwrap());
        assert_eq!((m.w, m.h), (s.w, s.h), "{t}초: 크기가 다릅니다");
        // 색마다 차이의 평균(0~255)과, 많이 다른 점의 비율.
        let diff: Vec<u32> = m.px.chunks_exact(4).zip(s.px.chunks_exact(4)).map(|(x, y)| (0..3).map(|k| (x[k] as i32 - y[k] as i32).unsigned_abs()).max().unwrap()).collect();
        let (mean, far) = (diff.iter().sum::<u32>() as f64 / diff.len() as f64, diff.iter().filter(|d| **d > 40).count() as f64 / diff.len() as f64);
        // 맥은 색을 화면에 맞게 바꿔 그리고(ColorSync), 공통 코드는 영상의 값을 그대로 쓴다. 밝기 곡선만 맞춘 뒤의 차이도 본다.
        let mut lut = [[(0u64, 0u64); 256]; 3];
        for (x, y) in m.px.chunks_exact(4).zip(s.px.chunks_exact(4)) { for k in 0..3 { let e = &mut lut[k][y[k] as usize]; e.0 += x[k] as u64; e.1 += 1; } }
        let fit = |k: usize, v: u8| { let e = lut[k][v as usize]; if e.1 > 0 { (e.0 as f64 / e.1 as f64) as i32 } else { v as i32 } };
        let rest: Vec<u32> = m.px.chunks_exact(4).zip(s.px.chunks_exact(4)).map(|(x, y)| (0..3).map(|k| (x[k] as i32 - fit(k, y[k])).unsigned_abs()).max().unwrap()).collect();
        let (mean2, far2) = (rest.iter().sum::<u32>() as f64 / rest.len() as f64, rest.iter().filter(|d| **d > 40).count() as f64 / rest.len() as f64);
        let shift: Vec<f64> = (0..3).map(|k| m.px.chunks_exact(4).zip(s.px.chunks_exact(4)).map(|(x, y)| x[k] as f64 - y[k] as f64).sum::<f64>() / diff.len() as f64).collect();
        eprintln!("{t:>5}초: 평균 차이 {mean:.2} (많이 다른 점 {:.2}%), 밝기 곡선을 맞추면 {mean2:.2} ({:.2}%), 색별 치우침 {:.1} {:.1} {:.1}  ({:.0}ms)", far * 100.0, far2 * 100.0, shift[0], shift[1], shift[2], began.elapsed().as_secs_f64() * 1000.0);
        if std::env::var_os("DUOCUT_SOFT_CURVE").is_some() { eprintln!("      곡선(초록): {}", (0..=255).step_by(15).map(|v| format!("{v}→{}", fit(1, v as u8))).collect::<Vec<_>>().join(" ")); }
        let mut heat = Img::solid(m.w, m.h, [0, 0, 0, 255]);
        for (i, d) in rest.iter().enumerate() { let v = (*d * 4).min(255) as u8; heat.px[i * 4..i * 4 + 3].copy_from_slice(&[v, v, v]); }
        std::fs::write(format!("{out}/diff_{t}.jpg"), heat.jpeg(85).unwrap()).unwrap();
        let mean = mean.min(mean2);
        // 나란히 놓은 그림(왼쪽 맥, 오른쪽 공통 코드)도 남긴다.
        let mut side = Img::solid(m.w * 2 + 8, m.h, [255, 0, 255, 255]);
        side.over(&m, 0, 0, 1.0);
        side.over(&s, m.w as i64 + 8, 0, 1.0);
        std::fs::write(format!("{out}/side_{t}.jpg"), side.jpeg(85).unwrap()).unwrap();
        worst = worst.max(mean);
    }
    assert!(worst < 6.0, "장면이 많이 다릅니다: {worst}");
}

/// 가로 영상을 세로 화면에 넣는 세 가지(다 보이게, 조금 키워, 꽉 차게)와 왼쪽에 맞춘 여러 줄 글자. 순위 쇼츠가 쓴다.
#[test]
fn 세로_화면에_키워_넣어도_맥_엔진과_같다() {
    let Some(Set { mut p, out, ff, _room, .. }) = setup() else { return };
    p.canvas = Some(vec![1080, 1920]);
    p.proposals = vec![Proposal { text: Some("1.\n2. 둘째\n*3. 세 번째 이름*".into()), style: Some("outline".into()), place: Some(Place::TopLeft), y: Some(0.25), scale: Some(0.38), ..Proposal::manual(Kind::Text, 0.0, 9.0) },
        Proposal { layout: Some(Layout::ScreenOnly), ..Proposal::manual(Kind::Layout, 0.0, 9.0) }];
    let mut seen: Vec<Img> = vec![];
    for fill in [0.0, 0.5, 1.0] {
        p.settings.fill = fill;
        let (a, b) = (format!("{out}/채움-mac-{fill}.png"), format!("{out}/채움-soft-{fill}.png"));
        Native.snapshot(&p, 1.0, Some(960.0), &a).unwrap();
        run::snapshot(ff.clone(), &p, 1.0, Some(960.0), &b).unwrap();
        let (m, s) = (Img::open(&a).unwrap(), Img::open(&b).unwrap());
        assert_eq!((m.w, m.h), (s.w, s.h));
        let mean = m.px.iter().zip(&s.px).map(|(x, y)| x.abs_diff(*y) as f64).sum::<f64>() / m.px.len() as f64;
        eprintln!("채움 {fill}: 평균 차이 {mean:.2}");
        assert!(mean < 6.0, "{fill}: {mean}");
        for x in &seen { assert!(x.px.iter().zip(&m.px).filter(|(a, b)| a.abs_diff(**b) > 24).count() > m.px.len() / 20, "정도를 바꾸면 그림이 달라진다"); }
        seen.push(m);
    }
}

/// 빈 화면만 있는 편집이라 영상을 읽을 일이 없다(ffmpeg가 없어도 돌린다).
struct Nothing;
impl Media for Nothing {
    fn probe(&self, path: &str) -> duocut_engine::Res<duocut_engine::Probe> { Err(path.into()) }
    fn video(&self, path: &str) -> duocut_engine::Res<Box<dyn duocut_engine::soft::media::Video>> { Err(path.into()) }
    fn audio(&self, path: &str, _: usize) -> duocut_engine::Res<Box<dyn duocut_engine::soft::media::Audio>> { Err(path.into()) }
}

/// 색 효과가 두 엔진에서 같은 색을 내는지, 여러 색의 빈 화면으로 견준다.
#[test]
fn 색_효과가_맥_엔진과_같다() {
    let room = room();
    let colors = ["#000000", "#FFFFFF", "#808080", "#FF0000", "#00FF00", "#0000FF", "#FFFF00", "#FF00FF", "#00FFFF", "#C82828", "#E0B090", "#14213D", "#3A7D44"];
    // 색은 파일 이름으로 정해진다. 하나만 만들고(몇 초 걸린다) 나머지는 이름만 바꿔 복사한다.
    let first = Native.blank(colors[0]).unwrap();
    let named = |c: &str| { let f = first.replace(&colors[0][1..], &c[1..]); if f != first { std::fs::copy(&first, &f).unwrap(); } f };
    let clips: Vec<Clip> = colors.iter().map(|c| Clip { id: c[1..].into(), path: named(c), face: None, start: 0.0, end: 2.0, offset: None, volume: None, voice: None, cams: vec![] }).collect();
    let length = colors.len() as f64 * 2.0;
    // 흑백과 선명하게는 양쪽이 같은 식이다. 따뜻하게는 맥이 애플의 색온도 필터를 쓰고 공통 코드가 공개된 식을 써서, 아주 진한 원색에서만 조금 다르다.
    for (effect, most) in [(None, 1), (Some(Effect::Mono), 2), (Some(Effect::Vivid), 2), (Some(Effect::Warm), 18)] {
        let mut p = Project::new(&clips[0].path, None, length, 0.0);
        (p.clips, p.canvas) = (Some(clips.clone()), Some(vec![64, 64]));
        p.proposals = vec![Proposal { effect, ..Proposal::manual(Kind::Effect, 0.0, length) }];
        let mut said = String::new();
        for (n, c) in colors.iter().enumerate() {
            let (a, b, t) = (format!("{}/색-mac.png", room.0), format!("{}/색-soft.png", room.0), n as f64 * 2.0 + 1.0);
            Native.snapshot(&p, t, None, &a).unwrap();
            run::snapshot(Arc::new(Nothing), &p, t, None, &b).unwrap();
            let (m, s) = (Img::open(&a).unwrap().at(32, 32), Img::open(&b).unwrap().at(32, 32));
            let off = (0..3).map(|k| m[k].abs_diff(s[k])).max().unwrap();
            said += &format!(" {c}→{:02x}{:02x}{:02x}/{:02x}{:02x}{:02x}", m[0], m[1], m[2], s[0], s[1], s[2]);
            assert!(off <= most, "{effect:?} {c}: 맥 {m:?} 공통 {s:?}");
            // 흑백은 BT.709의 밝기(빛의 양) 그대로다.
            if effect == Some(Effect::Mono) {
                let v = |i: usize| { let v = u8::from_str_radix(&c[i..i + 2], 16).unwrap() as f64 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
                let l = 0.2126 * v(1) + 0.7152 * v(3) + 0.0722 * v(5);
                let want = (if l <= 0.0031308 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 }) * 255.0;
                for e in [m, s] { assert!((0..3).all(|k| (e[k] as f64 - want).abs() <= 2.0), "{c}: {e:?} ≠ {want:.1}"); }
            }
        }
        println!("{effect:?} (맥/공통){said}");
    }
}

/// 방향이 적힌 휴대폰 사진, 아주 넓은 그림, 움직이는 그림을 두 엔진이 같은 크기, 같은 방향으로 놓는다.
#[test]
fn 사진을_맥_엔진과_같게_놓는다() {
    use image::ImageEncoder;
    let (room, mut files) = (room(), vec![]);
    for (n, (w, h)) in [(1u8, (320u32, 200u32)), (2, (320, 200)), (3, (320, 200)), (4, (320, 200)), (5, (320, 200)), (6, (320, 200)), (7, (320, 200)), (8, (320, 200)), (6, (4400, 600))] {
        // 네 귀퉁이의 색이 다른 그림.
        let i = image::RgbImage::from_fn(w, h, |x, y| image::Rgb(match (x < w / 2, y < h / 2) { (true, true) => [200, 40, 40], (false, true) => [40, 160, 40], (true, false) => [40, 40, 200], _ => [230, 230, 230] }));
        let exif = [b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".as_slice(), &[n, 0, 0, 0, 0, 0, 0, 0]].concat();
        let mut data = vec![];
        let mut e = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 95);
        e.set_exif_metadata(exif).unwrap();
        e.write_image(&i, w, h, image::ExtendedColorType::Rgb8).unwrap();
        files.push((format!("{}/사진{n}-{w}.jpg", room.0), data));
    }
    let mut gif = vec![];
    { let mut e = image::codecs::gif::GifEncoder::new(&mut gif); for c in [[250, 0, 0, 255], [0, 0, 250, 255]] { e.encode_frame(image::Frame::new(image::RgbaImage::from_pixel(100, 60, image::Rgba(c)))).unwrap(); } }
    files.push((format!("{}/움직임.gif", room.0), gif));
    let mut p = Project::new(&Native.blank("#101014").unwrap(), None, 2.0, 0.0);
    p.canvas = Some(vec![640, 360]);
    for (f, data) in files {
        std::fs::write(&f, data).unwrap();
        let (a, b) = (Native.probe(&f).unwrap(), run::probe(&Nothing, &f).unwrap());
        assert_eq!((a.width, a.height), (b.width, b.height), "{f}");
        p.proposals = vec![Proposal { path: Some(f.clone()), place: Some(Place::Center), scale: Some(0.4), ..Proposal::manual(Kind::Image, 0.0, 2.0) }];
        let (x, y) = (format!("{}/사진-mac.png", room.0), format!("{}/사진-soft.png", room.0));
        Native.snapshot(&p, 1.0, None, &x).unwrap();
        run::snapshot(Arc::new(Nothing), &p, 1.0, None, &y).unwrap();
        let (m, s) = (Img::open(&x).unwrap(), Img::open(&y).unwrap());
        let far = m.px.chunks_exact(4).zip(s.px.chunks_exact(4)).filter(|(x, y)| (0..3).any(|k| x[k].abs_diff(y[k]) > 24)).count() as f64 / (m.w * m.h) as f64;
        println!("{} {}x{}: 다른 점 {:.2}%", f.rsplit('/').next().unwrap(), a.width, a.height, far * 100.0);
        assert!((m.w, m.h) == (s.w, s.h) && far < 0.01, "{f}: 다른 점 {:.1}%", far * 100.0);
    }
}

/// 소리를 분석한 시간이 긴 녹화의 끝에서도 맞는지, 만들 때 쓴 식과 견준다. 읽을 때마다 조금씩 밀리면 말의 앞뒤를 자르고 자막이 늦는다.
#[test]
fn 긴_녹화의_끝에서도_시간이_맞다() {
    let (Some(ff), room) = (ffmpeg(), room()) else { return };
    let (f, secs) = (format!("{}/긴 녹화.mov", room.0), 300.0);
    make(&["-f", "lavfi", "-i", "color=0x336699:s=64x36:r=30:d=300", "-f", "lavfi", "-i", &talk(0.0, secs), "-f", "lavfi", "-i", "sine=1000:d=300", "-map", "0:v", "-map", "1:a", "-map", "2:a", "-c:v", "libx264", "-preset", "ultrafast", "-c:a", "aac", "-ar", "48000", "-ac", "2", &f]);
    let talking = |t: f64| (2.3 * t).sin() + (5.1 * t + 1.0).sin() + (11.3 * t + 2.0).sin() > 0.3;   // talk()의 식
    for (who, db) in [("맥", Native.envelopes(&f).unwrap()), ("공통", run::envelopes(&*ff, &f).unwrap())] {
        // 마지막 30초에서, 앞뒤 40ms까지 줄곧 말하거나 줄곧 조용한 칸(30ms)만 본다.
        let (mut seen, mut wrong) = (0, 0);
        for (i, v) in db[0].iter().enumerate().skip(9000) {
            let near: Vec<bool> = (-4..=7).map(|k| talking(i as f64 * 0.03 + k as f64 * 0.01)).collect();
            if near.iter().all(|x| *x == near[0]) { seen += 1; wrong += ((*v > -30.0) != near[0]) as usize; }
        }
        println!("{who}: {seen}칸 중 {wrong}칸이 어긋남");
        assert!(seen > 300 && wrong == 0, "{who}: {seen}칸 중 {wrong}칸이 어긋났다");
    }
}

/// 그림보다 늦게 시작하는 소리(소리를 늦게 켠 녹화). 당겨 읽으면 자막과 자르는 자리가 모두 그만큼 어긋난다.
#[test]
fn 늦게_시작하는_소리도_제때_들린다() {
    let (Some(ff), room) = (ffmpeg(), room()) else { return };
    let f = format!("{}/늦은 소리.mov", room.0);
    make(&["-f", "lavfi", "-i", "color=0x336699:s=64x36:r=30:d=8", "-itsoffset", "1.5", "-f", "lavfi", "-i", &talk(0.0, 6.0), "-map", "0:v", "-map", "1:a", "-c:v", "libx264", "-preset", "ultrafast", "-c:a", "aac", &f]);
    for (who, db) in [("맥", Native.envelopes(&f).unwrap()), ("공통", run::envelopes(&*ff, &f).unwrap())] {
        let first = db[0].iter().position(|v| *v > -30.0).unwrap() as f64 * 0.03;
        assert!((first - 1.5).abs() < 0.07, "{who}: {first}초에 들린다");
    }
}

/// 한 음의 크기(0~1).
fn pitch(v: &[f32], rate: f64, hz: f64) -> f64 {
    let (re, im) = v.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, s)| { let w = std::f64::consts::TAU * hz * i as f64 / rate; (re + *s as f64 * w.cos(), im + *s as f64 * w.sin()) });
    2.0 * f64::sqrt(re * re + im * im) / v.len().max(1) as f64
}

/// 말소리가 2번 트랙에 있는 녹화(설정의 swap_audio). 받아쓸 소리, 싱크, 크기 조절이 모두 그 트랙을 따라간다.
#[test]
fn 말소리_트랙을_바꿔도_맥_엔진과_같다() {
    let (Some(ff), room) = (ffmpeg(), room()) else { return };
    let at = |n: &str| format!("{}/{n}", room.0);
    let (two, one, face) = (at("트랙둘.mp4"), at("트랙하나.mp4"), at("트랙얼굴.mp4"));
    let film = |to: &str, sounds: &[&str]| {
        let mut a = vec!["-f", "lavfi", "-i", "color=0x336699:s=320x180:r=30:d=12", "-map", "0:v"];
        let maps: Vec<String> = (1..=sounds.len()).map(|n| format!("{n}:a")).collect();
        let mut i = vec![]; for s in sounds { i.extend(["-f", "lavfi", "-i", *s]); }
        a.splice(4..4, i); for m in &maps { a.extend(["-map", m]); }
        make(&[&a, &HD[..], &["-c:a", "aac", to]].concat());
    };
    // 컴퓨터 소리는 1000Hz, 말소리는 300Hz. 얼굴 영상은 1.25초 늦게 찍기 시작했다.
    film(&two, &["sine=1000:d=12", &talk(0.0, 12.0)]);
    film(&one, &[&talk(0.0, 12.0)]);
    film(&face, &[&talk(1.25, 12.0)]);
    for (screen, swap, hz) in [(&two, false, 1000.0), (&two, true, 300.0), (&one, false, 300.0), (&one, true, 300.0)] {
        let (what, other) = (format!("{} {swap}", screen.rsplit('/').next().unwrap()), 1300.0 - hz);
        let mut p = Project::new(screen, None, 12.0, 0.0);
        p.settings.swap_audio = swap;
        // 받아쓰기에 넘길 말소리.
        let (a, b) = (at("말-mac.pcm"), at("말-soft.pcm"));
        Native.voice(&p, &a).unwrap();
        run::voice(&*ff, &p, &b).unwrap();
        for f in [&a, &b] {
            let v: Vec<f32> = std::fs::read(f).unwrap().chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32767.0).collect();
            assert!(v.len() == 192_000 && pitch(&v, 16000.0, hz) > 0.05 && pitch(&v, 16000.0, other) < 0.01, "{what} {f}: {} {}", pitch(&v, 16000.0, hz), pitch(&v, 16000.0, other));
        }
        // 말소리끼리 맞춘다.
        let (m, s) = (Native.sync(screen, swap as usize, &face).unwrap(), run::sync(&*ff, screen, swap as usize, &face).unwrap());
        println!("{what}: 싱크 맥 {m:?} 공통 {s:?}");
        if hz == 300.0 {
            let (m, s) = (m.unwrap(), s.unwrap());
            assert!((m.0 + 1.25).abs() < 0.05 && (s.0 + 1.25).abs() < 0.05 && m.1 > 0.6 && s.1 > 0.6, "{what}: {m:?} {s:?}");
        }
        // 마이크 크기를 0으로 하면 말소리만 사라진다.
        p.settings.mic_volume = 0.0;
        let (a, b) = (at("크기-mac.mp4"), at("크기-soft.mp4"));
        let _ = std::fs::remove_file(&a);
        Native.export(&p, &a, &|_| {}).unwrap();
        run::export(ff.clone(), &p, |size| FfSink::open(&ff, &b, size, None).map(|s| Box::new(s) as Box<dyn Sink>), &|_| {}).unwrap();
        for f in [&a, &b] {
            let mut v = vec![];
            mono16(ff.audio(f, 0).unwrap(), None, |x| v.extend_from_slice(x)).unwrap();
            let (voice, computer) = (pitch(&v, 16000.0, hz), pitch(&v, 16000.0, other));
            assert!(voice < 0.002 && (computer > 0.03) == (screen == &two), "{what} {f}: 말소리 {voice}, 컴퓨터 소리 {computer}");
        }
    }
}

/// 첫 트랙의 왼쪽 소리(48kHz). 맥은 재료가 모두 한 채널이면 한 채널로 쓰고 공통 코드는 늘 두 채널로 써서, 섞지 않고 한쪽만 본다.
fn left(ff: &Ff, f: &str) -> Vec<f32> {
    let (mut a, mut out) = (ff.audio(f, 0).unwrap(), vec![]);
    assert_eq!(a.rate(), RATE);
    let ch = a.channels();
    while let Some((_, v)) = a.next().unwrap() { out.extend(v.iter().step_by(ch)); }
    out
}

/// 영상마다, 소리 레이어마다 정한 크기는 그 구간에서만, 처음부터 끝까지 그대로다. 이웃한 것의 크기로 서서히 바뀌지 않는다.
/// 소리 트랙이 둘인 영상과 하나뿐인 영상을 섞어도 말소리와 컴퓨터 소리가 저마다의 크기로 난다.
#[test]
fn 정한_소리_크기는_그_구간에서만_쓴다() {
    let (Some(ff), room) = (ffmpeg(), room()) else { return };
    let at = |n: &str| format!("{}/{n}", room.0);
    // 저마다 다른 음이 고르게 나는 영상.
    let film = |name: &str, hz: &[u32]| {
        let f = at(name);
        let tones: Vec<String> = hz.iter().map(|h| format!("aevalsrc=exprs='0.4*sin({h}*2*PI*t)':s=48000:d=2")).collect();
        let maps: Vec<String> = (0..=hz.len()).map(|n| n.to_string()).collect();
        let mut a = vec!["-f", "lavfi", "-i", "color=0x336699:s=320x180:r=30:d=2"];
        for t in &tones { a.extend(["-f", "lavfi", "-i", t]); }
        for m in &maps { a.extend(["-map", m]); }
        make(&[&a, &HD[..], &["-c:a", "aac", "-b:a", "128k", &f]].concat());
        f
    };
    let (intro, two, one, ding) = (film("크기-인트로.mp4", &[700]), film("크기-둘.mp4", &[1000, 300]), film("크기-하나.mp4", &[500]), at("크기-딩.wav"));
    make(&["-f", "lavfi", "-i", "aevalsrc=exprs='0.4*sin(2000*2*PI*t)':s=48000:d=1", &ding]);
    let clip = |n: usize, path: &str, volume| Clip { id: n.to_string(), path: path.into(), face: None, start: 0.0, end: 2.0, offset: None, volume, voice: None, cams: vec![] };
    let mut p = Project::new(&two, None, 10.0, 0.0);
    p.clips = Some(vec![clip(0, &one, Some(0.0)), clip(1, &two, None), clip(2, &one, Some(1.5)), clip(3, &two, Some(0.5)), clip(4, &one, Some(0.0))]);
    let ring = |a: f64, volume| Proposal { path: Some(ding.clone()), volume: Some(volume), ..Proposal::manual(Kind::Sound, a, a + 1.0) };
    p.proposals = vec![ring(3.0, 1.0), ring(7.0, 0.1)];
    (p.settings.swap_audio, p.settings.mic_volume, p.settings.system_volume, p.settings.intro_path) = (true, 1.0, 0.25, Some(intro));
    let (a, b) = (at("소리크기-mac.mp4"), at("소리크기-soft.mp4"));
    let _ = std::fs::remove_file(&a);
    Native.export(&p, &a, &|_| {}).unwrap();
    run::export(ff.clone(), &p, |size| FfSink::open(&ff, &b, size, None).map(|s| Box::new(s) as Box<dyn Sink>), &|_| {}).unwrap();
    for (who, f) in [("맥", &a), ("공통", &b)] {
        let v = left(&ff, f);
        assert!((v.len() as f64 / RATE - 12.0).abs() < 0.1, "{who}: {}", v.len());
        // 0.5초마다, 이은 자리에서 0.1초 떨어진 곳부터 0.3초 동안의 크기. 인트로 2초 뒤에 2초짜리 영상이 다섯 개 이어진다.
        for i in 0..24 {
            let t = i as f64 * 0.5;
            let x = &v[((t + 0.1) * RATE) as usize..][..(0.3 * RATE) as usize];
            let (voice, computer, single) = match i / 4 { 2 => (1.0, 0.25, 0.0), 3 => (0.0, 0.0, 1.5), 4 => (0.5, 0.125, 0.0), _ => (0.0, 0.0, 0.0) };
            let want = [(700.0, (i < 4) as u8 as f64), (300.0, voice), (1000.0, computer), (500.0, single), (2000.0, match i { 10 | 11 => 1.0, 18 | 19 => 0.1, _ => 0.0 })];
            for (hz, k) in want { let got = pitch(x, RATE, hz) / 0.4; assert!((got - k).abs() < 0.02 + k * 0.03, "{who} {t}초 {hz}Hz: {got:.3} ≠ {k}"); }
        }
        // 꺼 둔 영상은 인트로 바로 뒤에서도 소리가 새지 않고, 큰 소리 뒤에서는 금세 조용해진다.
        let most = |a: f64, b: f64| v[(a * RATE) as usize..(b * RATE) as usize].iter().fold(0f32, |m, x| m.max(x.abs()));
        println!("{who}: 인트로 뒤 {:.4}, 큰 소리 뒤 {:.4}", most(2.03, 3.95), most(10.06, 11.95));
        assert!(most(2.03, 3.95) < 0.01 && most(10.06, 11.95) < 0.01, "{who}: {} {}", most(2.03, 3.95), most(10.06, 11.95));
    }
}

#[test]
fn 소리를_만든다() {
    let Some(Set { p, out, ff, _room, .. }) = setup() else { return };
    let plan = Plan::new(&p, &*ff, None).unwrap();
    let n = (plan.length * RATE) as usize;
    let began = std::time::Instant::now();
    let pcm = Mixer::new(ff.clone(), &plan).read(0, n);
    eprintln!("소리 {:.1}초를 {:.0}ms에 섞었습니다. 줄기 {}개", plan.length, began.elapsed().as_secs_f64() * 1000.0, plan.tones.len());
    // 들어 볼 수 있게 wav로 남긴다(16비트, 두 채널).
    let data: Vec<u8> = pcm.iter().flat_map(|v| ((v * 32767.0) as i16).to_le_bytes()).collect();
    let mut wav = Vec::with_capacity(44 + data.len());
    wav.extend_from_slice(b"RIFF"); wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes()); wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); wav.extend_from_slice(&1u16.to_le_bytes()); wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&48000u32.to_le_bytes()); wav.extend_from_slice(&(48000u32 * 4).to_le_bytes()); wav.extend_from_slice(&4u16.to_le_bytes()); wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data"); wav.extend_from_slice(&(data.len() as u32).to_le_bytes()); wav.extend_from_slice(&data);
    std::fs::write(format!("{out}/soft.wav"), wav).unwrap();
    assert!(pcm.iter().any(|v| v.abs() > 0.01), "소리가 비어 있습니다");
}

/// 바깥 받아쓰기 서비스에 보낼 말소리 파일을 맥 엔진과 공통 코드가 같게 만드는지 본다.
#[test]
fn 말소리_파일을_견준다() {
    let Some(Set { p, out, ff, _room, .. }) = setup() else { return };
    let (a, b) = (format!("{out}/voice-mac.pcm"), format!("{out}/voice-soft.pcm"));
    Native.voice(&p, &a).unwrap();
    run::voice(&*ff, &p, &b).unwrap();
    let read = |f: &str| -> Vec<f32> { std::fs::read(f).unwrap().chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32767.0).collect() };
    let (x, y) = (read(&a), read(&b));
    assert_eq!(x.len(), y.len(), "길이");
    assert_eq!(x.len(), (p.duration * 16000.0) as usize);
    // 읽는 방식이 달라 표본 하나하나는 조금 다르다. 0.1초 칸마다의 크기를 견준다.
    let level = |v: &[f32]| (v.iter().map(|s| s * s).sum::<f32>() / v.len().max(1) as f32).sqrt();
    let (mut worst, mut mean, n) = (0f32, 0f32, x.len() / 1600);
    for i in 0..n { let (l, m) = (level(&x[i * 1600..(i + 1) * 1600]), level(&y[i * 1600..(i + 1) * 1600])); worst = worst.max((l - m).abs()); mean += l / n as f32; }
    println!("말소리 {:.1}초: 평균 크기 {mean:.4}, 가장 크게 다른 칸 {worst:.4}", x.len() as f64 / 16000.0);
    assert!(mean > 0.001 && worst < mean * 0.25 + 0.002, "두 엔진의 말소리가 다릅니다");
}

/// 두 그림의 차이: (평균, 밝기 곡선을 맞춘 뒤의 평균, 색별 치우침의 평균)
fn apart(m: &Img, s: &Img) -> (f64, f64, f64) {
    let n = (m.w * m.h) as f64;
    let mut lut = [[(0u64, 0u64); 256]; 3];
    for (x, y) in m.px.chunks_exact(4).zip(s.px.chunks_exact(4)) { for k in 0..3 { let e = &mut lut[k][y[k] as usize]; e.0 += x[k] as u64; e.1 += 1; } }
    let fit = |k: usize, v: u8| { let e = lut[k][v as usize]; if e.1 > 0 { (e.0 as f64 / e.1 as f64) as i32 } else { v as i32 } };
    let (mut raw, mut rest, mut shift) = (0.0, 0.0, 0.0);
    for (x, y) in m.px.chunks_exact(4).zip(s.px.chunks_exact(4)) {
        raw += (0..3).map(|k| (x[k] as i32 - y[k] as i32).unsigned_abs()).max().unwrap() as f64;
        rest += (0..3).map(|k| (x[k] as i32 - fit(k, y[k])).unsigned_abs()).max().unwrap() as f64;
        shift += (0..3).map(|k| x[k] as f64 - y[k] as f64).sum::<f64>() / 3.0;
    }
    (raw / n, rest / n, shift / n)
}

/// 맥 엔진과 공통 코드로 같은 편집을 각각 내보내서 장면·길이·소리를 견준다:
///   DUOCUT_SOFT_OUT=폴더 cargo test --release -p duocut-engine --test soft 내보내기 -- --ignored --nocapture
#[test]
#[ignore = "오래 걸려서 따로 돌린다(--release)"]
fn 내보내기를_견준다() {
    let Some(Set { p, out, ff, _room, .. }) = setup() else { return };
    let (mac, soft) = (format!("{out}/export_mac.mp4"), format!("{out}/export_soft.mp4"));
    let _ = (std::fs::remove_file(&mac), std::fs::remove_file(&soft));   // 맥은 있는 파일에 덮어쓰지 않는다
    let began = std::time::Instant::now();
    Native.export(&p, &mac, &|_| {}).unwrap();
    let mac_time = began.elapsed().as_secs_f64();
    let began = std::time::Instant::now();
    let f2 = ff.clone();
    run::export(ff.clone(), &p, |size| FfSink::open(&f2, &soft, size, None).map(|s| Box::new(s) as Box<dyn Sink>), &|_| {}).unwrap();
    let soft_time = began.elapsed().as_secs_f64();
    let (a, b) = (ff.probe(&mac).unwrap(), ff.probe(&soft).unwrap());
    eprintln!("맥: {:.2}초 길이 {}x{} ({mac_time:.1}초 걸림) / 공통 코드: {:.2}초 길이 {}x{} ({soft_time:.1}초 걸림)", a.duration, a.width, a.height, b.duration, b.width, b.height);
    assert_eq!((a.width, a.height), (b.width, b.height));
    assert!((a.duration - b.duration).abs() < 0.08, "길이가 다릅니다");
    // 장면: 0.5초부터 1초마다 견준다.
    let (mut va, mut vb) = (ff.video(&mac).unwrap(), ff.video(&soft).unwrap());
    let size = (a.width as usize, a.height as usize);
    let times: Vec<f64> = std::env::var("DUOCUT_SOFT_TIMES").ok().map(|t| t.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_else(|| (0..).map(|i| 0.5 + i as f64).take_while(|t| *t < a.duration - 0.1).collect());
    let mut worst = (0.0f64, 0.0);
    for t in times {
        let (x, y) = (va.frame(t, size).unwrap(), vb.frame(t, size).unwrap());
        let (raw, rest, shift) = apart(&x, &y);
        let far = x.px.chunks_exact(4).zip(y.px.chunks_exact(4)).filter(|(p, q)| (0..3).any(|k| (p[k] as i32 - q[k] as i32).abs() > 24)).count() as f64 / (x.w * x.h) as f64;
        eprintln!("{t:>6.2}초: 평균 차이 {raw:.2}, 많이 다른 점 {:.2}%, 밝기 곡선을 맞추면 {rest:.2}, 치우침 {shift:+.2}", far * 100.0);
        if raw.min(rest) > worst.0 { worst = (raw.min(rest), t); }   // 위의 장면 견주기와 같은 잣대
        // 왼쪽 맥, 가운데 공통 코드, 오른쪽은 차이(4배로 밝게).
        let mut side = Img::solid(x.w * 3 + 16, x.h, [255, 0, 255, 255]);
        side.over(&x, 0, 0, 1.0);
        side.over(&y, x.w as i64 + 8, 0, 1.0);
        let mut heat = Img::solid(x.w, x.h, [0, 0, 0, 255]);
        for (o, (p, q)) in heat.px.chunks_exact_mut(4).zip(x.px.chunks_exact(4).zip(y.px.chunks_exact(4))) { for k in 0..3 { o[k] = ((p[k] as i32 - q[k] as i32).unsigned_abs() * 4).min(255) as u8; } }
        side.over(&heat, x.w as i64 * 2 + 16, 0, 1.0);
        std::fs::write(format!("{out}/export_{t:.2}.jpg"), side.scaled(side.w / 2, side.h / 2).jpeg(88).unwrap()).unwrap();
    }
    // 소리: 0.1초마다의 크기를 견준다. 소리가 모두 한 채널이면 맥은 결과도 한 채널로 쓴다. mono16은 두 채널을 √2배로 합치므로, 한 채널의 크기로 맞춰 견준다.
    let level = |path: &str| -> Vec<f32> {
        let (a, mut all) = (ff.audio(path, 0).unwrap(), vec![]);
        let k = if a.channels() == 1 { 1.0 } else { std::f32::consts::FRAC_1_SQRT_2 };
        mono16(a, None, |x| all.extend(x.iter().map(|v| v * k))).unwrap();
        all.chunks(1600).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect()
    };
    let (la, lb) = (level(&mac), level(&soft));
    let n = la.len().min(lb.len());
    let diff = la[..n].iter().zip(&lb[..n]).map(|(x, y)| (x - y).abs()).sum::<f32>() / n as f32;
    let loud = la[..n].iter().sum::<f32>() / n as f32;
    eprintln!("소리: 0.1초 칸 {}개 / {}개, 평균 크기 {loud:.4}, 크기 차이의 평균 {diff:.4}", la.len(), lb.len());
    assert!(worst.0 < 6.0, "장면이 많이 다릅니다: {}초에 {}", worst.1, worst.0);
    assert!(diff < loud * 0.15 + 0.002, "소리가 다릅니다");
}

/// 공통 코드의 내보내기에서 시간이 어디에 드는지 잰다(파일은 쓰지 않는다).
#[test]
#[ignore = "속도를 볼 때만 쓴다(--release)"]
fn 속도를_잰다() {
    use duocut_engine::soft::media::{Audio, Video};
    use std::{sync::atomic::{AtomicU64, Ordering::Relaxed}, time::Instant};
    static READ: AtomicU64 = AtomicU64::new(0);
    static PACK: AtomicU64 = AtomicU64::new(0);
    struct Timed(Arc<Ff>);
    struct TimedVideo(Box<dyn Video>);
    impl Video for TimedVideo {
        fn frame(&mut self, time: f64, max: (usize, usize)) -> duocut_engine::Res<Arc<Img>> { let t = Instant::now(); let r = self.0.frame(time, max); READ.fetch_add(t.elapsed().as_micros() as u64, Relaxed); r }
    }
    impl Media for Timed {
        fn probe(&self, path: &str) -> duocut_engine::Res<duocut_engine::Probe> { self.0.probe(path) }
        fn video(&self, path: &str) -> duocut_engine::Res<Box<dyn Video>> { Ok(Box::new(TimedVideo(self.0.video(path)?))) }
        fn audio(&self, path: &str, index: usize) -> duocut_engine::Res<Box<dyn Audio>> { self.0.audio(path, index) }
    }
    struct Null(u64);
    impl Sink for Null {
        fn video(&mut self, f: &Img) -> duocut_engine::Res<()> { let t = Instant::now(); let n = f.nv12(); PACK.fetch_add(t.elapsed().as_micros() as u64, Relaxed); self.0 += n.len() as u64; Ok(()) }
        fn audio(&mut self, _: &[f32]) -> duocut_engine::Res<()> { Ok(()) }
        fn finish(self: Box<Self>) -> duocut_engine::Res<()> { Ok(()) }
    }
    let Some(Set { p, ff, _room, .. }) = setup() else { return };
    let began = Instant::now();
    let frames = AtomicU64::new(0);
    run::export(Arc::new(Timed(ff)), &p, |_| Ok(Box::new(Null(0))), &|_| { frames.fetch_add(1, Relaxed); }).unwrap();
    let (all, n) = (began.elapsed().as_secs_f64() * 1000.0, frames.load(Relaxed).max(1) as f64);
    let (read, pack) = (READ.load(Relaxed) as f64 / 1000.0, PACK.load(Relaxed) as f64 / 1000.0);
    println!("{n:.0}장, 한 장에 {:.1}ms = 읽기 {:.1} + 그리기 {:.1} + 압축기에 넘길 모양으로 바꾸기 {:.1}", all / n, read / n, (all - read - pack) / n, pack / n);
}
