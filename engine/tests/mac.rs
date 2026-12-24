//! 맥 엔진이 까다로운 파일을 제대로 다루는지 본다: 끊긴 녹화, 돌려 찍은 영상, 소리보다 짧은 영상, 4K보다 큰 화면, 읽지 못하는 소리.
//! 영상은 ffmpeg로 그때그때 만든다(ffmpeg가 없으면 그 시험은 건너뛴다). 미리보기는 stage.rs에서 본다.
#![cfg(target_os = "macos")]
use duocut_core::{Clip, Kind, Layout, Place, Project, Proposal};
use duocut_engine::{call, soft::{ff::Ff, image::Img}, Engine, Native, Res};
use serde_json::json;
use std::{path::Path, process::Command, sync::{mpsc, Mutex, MutexGuard}, time::Duration};

/// 통과한 시험의 글은 감춰지므로(eprintln!) 바로 쓴다.
fn skip(why: &str) { use std::io::Write; let _ = writeln!(std::io::stderr(), "건너뜀: {why}"); }

/// 시험할 때 만드는 파일을 두는 임시 폴더. 끝나면 여기서 이름을 붙인 파일만 하나씩 지운다.
/// 멈춘 일을 가려내는 시험이 있어서(앱이 계산하고 있으면 멈춘 것으로 치지 않는다) 이 폴더를 쓰는 시험은 하나씩 차례로 돌린다.
struct Room { dir: String, made: Mutex<Vec<String>>, _turn: MutexGuard<'static, ()> }
impl Room {
    fn new(name: &str) -> Option<Room> {
        static ONE: Mutex<()> = Mutex::new(());
        if Ff::find().is_none() { skip("ffmpeg가 있어야 하는 시험입니다"); return None; }
        let turn = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("duocut-mac-{}-{name}", std::process::id())).to_string_lossy().to_string();
        std::fs::create_dir_all(format!("{dir}/blank")).unwrap();
        Native.home(&dir);
        Some(Room { dir, made: Mutex::new(vec![]), _turn: turn })
    }
    fn path(&self, name: &str) -> String { let p = format!("{}/{name}", self.dir); self.made.lock().unwrap().push(p.clone()); p }
    fn blank(&self, color: &str) -> String { self.path(&format!("blank/빈 화면 {}.mp4", &color[1..])); Native.blank(color).unwrap() }
}
impl Drop for Room {
    fn drop(&mut self) {
        for f in self.made.lock().unwrap_or_else(|e| e.into_inner()).iter() { let _ = std::fs::remove_file(f); }
        for d in ["/blank", ""] { let _ = std::fs::remove_dir(format!("{}{d}", self.dir)); }   // 비어 있을 때만 지워진다
    }
}

fn make(args: &[&str]) { assert!(Command::new("ffmpeg").args(["-v", "error", "-y"]).args(args).status().expect("ffmpeg 실행").success(), "{args:?}"); }
/// 색이 어느 기준인지까지 적은 H.264 영상을 만든다. 적지 않으면 맥이 크기를 보고 짐작해서, 눕혀 저장한 영상의 색이 달라진다.
fn film(input: &[&str], filter: &str, more: &[&str], to: &str) {
    let vf = format!("{filter}scale=out_color_matrix=bt709:out_range=tv,format=yuv420p");
    make(&[input, &["-vf", &vf, "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-c:v", "libx264", "-preset", "veryfast", "-crf", "14"], more, &[to]].concat());
}
fn plain(color: &str, size: &str, len: f64, to: &str) { film(&["-f", "lavfi", "-i", &format!("color={color}:s={size}:r=30:d={len}")], "", &[], to); }
/// 소리가 든 영상. 장면과 소리의 길이를 따로 정한다.
fn voiced(look: &str, picture: f64, sound: f64, to: &str) {
    film(&["-f", "lavfi", "-i", &format!("{look}:s=640x360:d={picture}"), "-f", "lavfi", "-i", &format!("sine=440:d={sound}")], "", &["-map", "0:v", "-map", "1:a", "-c:a", "aac"], to);
}
/// 움직이는 밝은 무늬.
fn pattern(picture: f64, sound: f64, to: &str) { voiced("testsrc2=r=30", picture, sound, to); }
/// 영상의 모든 장면을 w×h로 줄여 읽는다(점마다 빨강·초록·파랑).
fn frames(path: &str, w: usize, h: usize) -> Vec<Vec<u8>> {
    let o = Command::new("ffmpeg").args(["-v", "error", "-i", path, "-vf", &format!("scale={w}:{h}:flags=area"), "-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]).output().unwrap();
    assert!(o.status.success(), "{path}: {}", String::from_utf8_lossy(&o.stderr));
    o.stdout.chunks_exact(w * h * 3).map(<[u8]>::to_vec).collect()
}
/// 검은 장면의 번호들.
fn black(path: &str) -> Vec<usize> { frames(path, 16, 9).iter().enumerate().filter(|(_, f)| f.iter().map(|x| *x as f64).sum::<f64>() / (f.len() as f64) < 30.0).map(|(i, _)| i).collect() }
/// 빨강이 넓게 보이는 장면의 처음과 끝 번호. 사이에 빠진 것이 있으면 멈춘다.
fn red(path: &str) -> (usize, usize) {
    let r: Vec<usize> = frames(path, 1, 1).iter().enumerate().filter(|(_, c)| c[0] > 120).map(|(i, _)| i).collect();
    let (a, b) = (*r.first().expect("빨강이 없습니다"), *r.last().unwrap());
    assert_eq!(r.len(), b - a + 1, "{path}: 사이에 빠진 장면이 있다");
    (a, b)
}
fn clip(path: &str, start: f64, end: f64) -> Clip { Clip { id: format!("{start}-{end}"), path: path.into(), face: None, start, end, offset: None, volume: None } }
fn joined(clips: Vec<Clip>) -> Project { let mut p = Project::new(&clips[0].path, None, clips.iter().map(|c| c.end - c.start).sum(), 0.0); p.clips = Some(clips); p }
fn over(path: &str, start: f64, end: f64) -> Proposal { Proposal { path: Some(path.into()), place: Some(Place::Center), scale: Some(0.8), ..Proposal::manual(Kind::Image, start, end) } }

/// 따로 돌리고 limit초까지만 기다린다. 맥이 영영 기다리는 일이 생기면 시험도 함께 멈추기 때문이다.
fn within<T: Send + 'static>(limit: u64, what: &str, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || { let _ = tx.send(f()); });
    rx.recv_timeout(Duration::from_secs(limit)).unwrap_or_else(|_| panic!("{what}: {limit}초가 지나도 끝나지 않습니다"))
}
/// 맥은 영상 장치를 다른 앱과 나눠 쓸 때 까닭 없이 멈춰 서기도 한다. 60초 대신 8초만 기다렸다가 다시 하게 해서, 그 때문에 시험이 실패하지 않게 한다.
fn export(what: &str, p: &Project, to: &str) {
    let _ = std::fs::remove_file(to);
    let args = json!({ "project": p, "path": to, "patience": 8.0 });
    within(60, what, move || call("export", args, None)).unwrap_or_else(|e| panic!("{what}: {e}"));
}
fn shot(room: &Room, p: &Project, t: f64, height: Option<f64>) -> Img {
    let (p, f) = (p.clone(), room.path("장면.png"));
    let to = f.clone();
    within(40, "장면", move || Native.snapshot(&p, t, height, &to)).unwrap();
    Img::open(&f).unwrap()
}
/// 두 그림의 차이의 평균(0~255).
fn apart(a: &[u8], b: &[u8]) -> f64 { assert_eq!(a.len(), b.len(), "크기가 다릅니다"); a.iter().zip(b).map(|(x, y)| x.abs_diff(*y) as f64).sum::<f64>() / a.len() as f64 }

/// 휴대폰은 눕힌 장면에 "돌려서 보라"는 표시를 붙여 저장한다(앞 카메라는 "거울처럼 뒤집어서"도). 캠코더에는 점이 정사각형이 아니니 "옆으로 펼쳐서 보라"는 것이 있다.
/// 얼굴·레이어·인트로로 넣어도, 바로 선 채 저장한 같은 영상과 똑같이 나와야 한다.
#[test]
fn 돌려_찍은_영상은_어디에_넣어도_바로_선다() {
    let Some(room) = Room::new("돌림") else { return };
    // 춤추는 사람. 위아래와 왼쪽 오른쪽이 모두 다르고, 맥의 사람 찾기도 사람으로 본다.
    let mut p = Project::new(&room.blank("#8CA6B3"), None, 2.0, 0.0);
    p.canvas = Some(vec![480, 640]);
    p.proposals = vec![Proposal { text: Some("🕺🏻".into()), scale: Some(10.0), ..Proposal::manual(Kind::Text, 0.0, 2.0) }];
    let (still, flat, back) = (room.path("사람.png"), room.path("선 영상.mp4"), room.path("화면.mp4"));
    Native.snapshot(&p, 1.0, None, &still).unwrap();
    film(&["-loop", "1", "-framerate", "30", "-t", "2", "-i", &still], "", &[], &flat);
    plain("0x208040", "640x360", 2.0, &back);
    let face = |film: &str, layout: Layout, cut: bool| { let mut p = Project::new(&back, Some(film), 2.0, 2.0); (p.settings.default_layout, p.settings.remove_background) = (layout, cut); p };
    let looks = |film: &str| -> Vec<(&str, Vec<u8>)> {
        let mut layer = Project::new(&back, None, 2.0, 0.0);
        layer.proposals = vec![over(film, 0.0, 2.0)];
        let mut intro = Project::new(&back, None, 2.0, 0.0);
        intro.settings.intro_path = Some(film.into());
        let out = room.path("인트로.mp4");
        export("인트로", &intro, &out);
        let mut all: Vec<(&str, Vec<u8>)> = [("화면", Project::new(film, None, 2.0, 0.0)), ("큰 얼굴", face(film, Layout::FaceFull, false)), ("작은 얼굴", face(film, Layout::Pip, false)), ("배경을 지운 얼굴", face(film, Layout::FaceFull, true)), ("레이어", layer)]
            .into_iter().map(|(n, p)| (n, shot(&room, &p, 1.0, Some(360.0)).px)).collect();
        all.push(("인트로", frames(&out, 320, 180)[30].clone()));
        all
    };
    let right = looks(&flat);
    // 배경을 지운 얼굴과 지우지 않은 얼굴은 다르다. 같으면 맥이 사람을 찾지 못한 것이라 견줄 것이 없다(가상 컴퓨터에서는 되지 않을 수 있다).
    if apart(&right[1].1, &right[3].1) < 5.0 { skip("이 맥이 사람을 찾지 못해, 배경을 지운 얼굴의 방향은 보지 못했습니다"); }
    for (filter, mark) in [("transpose=1,", &["-display_rotation", "90"][..]), ("transpose=2,", &["-display_rotation", "-90"]), ("hflip,vflip,", &["-display_rotation", "180"]), ("hflip,", &["-display_hflip"]), ("vflip,", &["-display_vflip"]),
        ("transpose=3,", &["-display_rotation", "90", "-display_hflip"]), ("transpose=0,", &["-display_rotation", "90", "-display_vflip"]), ("scale=360:640,setsar=4/3,", &[])] {
        let (lying, turned) = (room.path("누운 영상.mp4"), room.path(&format!("돌린 영상 {}.mp4", mark.concat())));
        film(&["-i", &flat], filter, &[], &lying);
        make(&[mark, &["-i", &lying, "-c", "copy", &turned]].concat());
        assert!(apart(&frames(&flat, 48, 64)[30], &frames(&turned, 48, 64)[30]) < 3.0, "{filter}: 시험 영상을 잘못 만들었다");
        for ((name, a), (_, b)) in right.iter().zip(looks(&turned)) { assert!(apart(a, &b) < 3.0, "{filter} {name}: 차이 {:.1}", apart(a, &b)); }
    }
}

/// 10초 영상과, 그것이 끊긴 두 가지: 1초씩 조각조각 적는 녹화(OBS의 끊겨도 남는 방식)가 꺼진 것과, 앞에 목차가 있는 파일이 9/10만 복사된 것.
fn broken(room: &Room) -> (String, [String; 2]) {
    let (whole, parts, fast) = (room.path("온전.mp4"), room.path("조각.mp4"), room.path("목차.mp4"));
    pattern(10.0, 10.0, &whole);
    make(&["-i", &whole, "-c", "copy", "-movflags", "+empty_moov+default_base_moof", "-frag_duration", "1000000", &parts]);
    make(&["-i", &whole, "-c", "copy", "-movflags", "+faststart", &fast]);
    let (cut, copy) = (room.path("끊긴 녹화.mp4"), room.path("덜 복사된 영상.mp4"));
    // 여덟째 조각(7~8초)의 가운데에서 끊는다.
    let w = std::fs::read(&parts).unwrap();
    let (mut at, mut data) = (0, vec![]);
    while at + 8 <= w.len() { let n = u32::from_be_bytes(w[at..at + 4].try_into().unwrap()) as usize; if &w[at + 4..at + 8] == b"mdat" { data.push((at, n)); } at += n.max(8); }
    std::fs::write(&cut, &w[..data[7].0 + data[7].1 / 2]).unwrap();
    let w = std::fs::read(&fast).unwrap();
    std::fs::write(&copy, &w[..w.len() * 9 / 10]).unwrap();
    (whole, [cut, copy])
}

/// 끊긴 파일은 있는 곳까지만 쓴다. 예전에는 머리글에 적힌 길이를 믿어서 내보내기가 끝나지 않거나 "Invalid sample cursor"로 끝났다.
#[test]
fn 끊긴_파일도_있는_곳까지_내보낸다() {
    let Some(room) = Room::new("끊김") else { return };
    let (whole, files) = broken(&room);
    let out = room.path("결과.mp4");
    for (f, said, real) in [(&files[0], 8.0, 7.5), (&files[1], 10.0, 9.0)] {
        let i = Native.probe(f).unwrap();
        assert!((i.duration - real).abs() < 0.3 && i.duration < said - 0.3, "{f}: {i:?}");
        let g = f.clone();
        assert!(within(20, "띠", move || Native.strip(&g, 8)).unwrap().iter().all(|x| !x.is_empty()), "{f}: 띠에 빈 그림이 있다");
        let base = Project::new(&whole, None, 10.0, 0.0);
        let with = |p: Proposal| { let mut b = base.clone(); b.proposals = vec![p]; b };
        let mut face = Project::new(&whole, Some(f), 10.0, 10.0);
        face.settings.remove_background = false;
        let (mut intro, mut music) = (Project::new(&whole, None, 1.0, 0.0), base.clone());
        (intro.settings.intro_path, music.settings.music_path) = (Some(f.clone()), Some(f.clone()));
        // 화면은 예전에 적힌 길이대로 저장된 편집이다. 없는 끝은 마지막 장면으로 채운다.
        for (what, p, len) in [("화면", Project::new(f, None, said, 0.0), said), ("얼굴", face, 10.0), ("레이어", with(over(f, 0.0, 10.0)), 10.0), ("소리", with(Proposal { kind: Kind::Sound, ..over(f, 0.0, 10.0) }), 10.0),
            ("인트로", intro, 1.0 + i.duration), ("음악", music, 10.0)] {
            export(&format!("{f} {what}"), &p, &out);
            let n = frames(&out, 16, 9).len() as f64;
            assert!((n - len * 30.0).abs() <= 1.0 && black(&out).is_empty(), "{f} {what}: 장면 {n}개, 검은 장면 {:?}", black(&out));
            // 끊긴 곳 뒤의 장면도 바로 나온다.
            shot(&room, &p, len.min(10.0) - 0.1, Some(180.0));
        }
    }
}

/// 소리 트랙은 있는데 쓸 소리가 하나도 없으면 맥은 까닭 없이 내보내기를 그친다("Operation Stopped"). 첫 조각을 적다가 꺼진 녹화에는 장면만 있고, 소리가 먼저 끝난 영상은 뒤만 남겨도 그렇게 된다.
#[test]
fn 소리가_하나도_남지_않아도_내보낸다() {
    let Some(room) = Room::new("빈 소리") else { return };
    let (whole, parts, cut, short, out) = (room.path("온전.mp4"), room.path("조각.mp4"), room.path("첫 조각에서 끊긴 녹화.mp4"), room.path("짧은 소리.mp4"), room.path("결과.mp4"));
    pattern(4.0, 4.0, &whole);
    make(&["-i", &whole, "-c", "copy", "-movflags", "+empty_moov+default_base_moof", "-frag_duration", "1000000", &parts]);
    let w = std::fs::read(&parts).unwrap();
    let at = w.windows(4).position(|x| x == b"mdat").unwrap();
    std::fs::write(&cut, &w[..at + u32::from_be_bytes(w[at - 4..at].try_into().unwrap()) as usize / 2]).unwrap();   // 조각 안에서는 소리가 장면보다 뒤에 있다
    let i = Native.probe(&cut).unwrap();
    assert!(i.audio == 1 && i.duration > 0.2 && Native.envelopes(&cut).is_err(), "{i:?}");
    pattern(4.0, 1.0, &short);
    let (mut intro, mut tail) = (Project::new(&whole, None, 1.0, 0.0), Project::new(&short, None, 4.0, 0.0));
    intro.settings.intro_path = Some(cut.clone());
    tail.proposals = vec![Proposal::manual(Kind::Cut, 0.0, 2.0)];
    for (what, p, len) in [("화면", Project::new(&cut, None, i.duration, 0.0), i.duration), ("인트로", intro, 1.0 + i.duration), ("뒤만 남긴 영상", tail, 2.0)] {
        export(what, &p, &out);
        let n = frames(&out, 16, 9).len() as f64;
        assert!((n - len * 30.0).abs() <= 1.0 && black(&out).is_empty(), "{what}: 장면 {n}개, 검은 장면 {:?}", black(&out));
    }
}

/// 온전한 파일은 어떤 형식이든 길이가 줄지 않는다. 링크로 넣은 파일은 링크가 아니라 진짜 파일의 크기를 보아야 한다.
#[test]
fn 온전한_파일의_길이는_그대로다() {
    let Some(room) = Room::new("온전") else { return };
    let (whole, link) = (room.path("온전.mov"), room.path("링크.mov"));
    pattern(4.0, 4.0, &whole);
    std::os::unix::fs::symlink(&whole, &link).unwrap();
    let mut files = vec![whole.clone(), link];
    for name in ["소리.wav", "소리.mp3", "소리.m4a", "소리.aiff", "소리.flac"] { let f = room.path(name); make(&["-i", &whole, "-vn", &f]); files.push(f); }
    for f in files { let i = Native.probe(&f).unwrap(); assert!((i.duration - 4.0).abs() < 0.1, "{f}: {i:?}"); }
}

/// 영상 장면이 파일의 어디에 있는지 적은 표(첫 stco)의 자리와 칸 수.
fn table(w: &[u8]) -> (usize, usize) { let at = w.windows(4).position(|x| x == b"stco").unwrap() + 12; (at, u32::from_be_bytes(w[at - 4..at].try_into().unwrap()) as usize) }

/// 가운데가 빈 파일은 끝만 보아서는 알 수 없고, 맥은 그곳을 읽으려다 영영 기다린다. 그런 장면은 그만두고, 내보내기는 해독기 탓일 수 있어 한 번 더 해 보고 그만둔다. 잘 나아가는 것은 그만두지 않는다.
#[test]
fn 멈춰_선_내보내기와_장면은_그만둔다() {
    let Some(room) = Room::new("멈춤") else { return };
    let (whole, hole, out) = (room.path("온전.mp4"), room.path("가운데가 빈 영상.mp4"), room.path("결과.mp4"));
    pattern(10.0, 10.0, &whole);
    // 가운데 한 칸이 파일 끝보다 뒤를 가리키게 한다.
    let mut w = std::fs::read(&whole).unwrap();
    let ((at, n), far) = (table(&w), w.len() as u32 + 1000);
    let mid = at + n / 2 * 4;
    w[mid..mid + 4].copy_from_slice(&far.to_be_bytes());
    std::fs::write(&hole, w).unwrap();
    // 결과와, 처음부터 다시 하기 전에 멈춰 선 자리들(진행률이 뒤로 간 것), 마지막 진행률
    let ask = |op: &'static str, p: &Project, to: &str| -> (Res<()>, Vec<f64>, f64) {
        let (args, seen) = (json!({ "project": p, "path": to, "time": 7.0, "height": 180.0, "patience": 4.0 }), std::sync::Arc::new(Mutex::new((vec![], 0.0))));
        let s = seen.clone();
        let r = within(60, op, move || call(op, args, Some(&|v| { let mut s = s.lock().unwrap(); if v < s.1 { let at = s.1; s.0.push(at); } s.1 = v; }))).map(|_| ());
        let s = seen.lock().unwrap().clone();
        (r, s.0, s.1)
    };
    let mut p = Project::new(&whole, Some(&hole), 10.0, 10.0);
    p.settings.remove_background = false;
    let (r, stops, last) = ask("export", &p, &out);
    assert!(r.unwrap_err().starts_with("내보내기가 도중에 멈춰 서서"));
    assert!((stops.last().expect("한 번 더 해 본다") - last).abs() < 0.03, "같은 자리에서 두 번 그쳐야 그만둔다: {stops:?} {last}");
    assert!(!Path::new(&out).exists(), "만들다 만 파일이 남았다");
    assert!(ask("snapshot", &p, &room.path("장면.png")).0.unwrap_err().starts_with("장면이 나오지 않아"));
    // 멀쩡한 것도 아주 드물게 맥 안에서 멈춰 서므로 세 번까지 본다.
    assert!((0..3).any(|_| { let _ = std::fs::remove_file(&out); let (r, stops, _) = ask("export", &Project::new(&whole, None, 10.0, 0.0), &out); r.unwrap(); stops.is_empty() }), "잘 나아가는데 그만두었다");
    assert_eq!(ask("snapshot", &Project::new(&whole, None, 10.0, 0.0), &room.path("장면.png")).0, Ok(()));
}

/// 멀쩡한 영상의 내보내기도 드물게 맥 안에서 멈춰 선다. 상한 파일은 늘 같은 자리에서 그치지만 이것은 할 때마다 다르므로, 자리가 달라지면 더 해 본다.
/// 뒤늦게 도착하는 파일로 흉내 낸다: 첫 번째는 1/4쯤에서, 두 번째는 3/5쯤에서 멈추고, 세 번째에는 다 와 있다.
#[test]
fn 멈춰_선_자리가_달라지면_더_해_본다() {
    let Some(room) = Room::new("다른 자리") else { return };
    let (whole, late, out) = (room.path("온전.mp4"), room.path("오는 중.mp4"), room.path("결과.mp4"));
    pattern(10.0, 10.0, &whole);
    let mut w = std::fs::read(&whole).unwrap();
    let (at, n) = table(&w);
    let spot = |w: &[u8], k: usize| u32::from_be_bytes(w[at + k * 4..at + k * 4 + 4].try_into().unwrap()) as usize;
    // 두 칸이 가리키는 것을 파일 끝의 뒤로 보내고, 다시 할 때마다 하나씩 이어 적는다.
    let (mut end, mut rest) = (w.len(), vec![]);
    for k in [n / 4, n * 3 / 5] {
        rest.push(w[spot(&w, k)..spot(&w, k + 1)].to_vec());
        w[at + k * 4..at + k * 4 + 4].copy_from_slice(&(end as u32).to_be_bytes());
        end += rest.last().unwrap().len();
    }
    std::fs::write(&late, w).unwrap();
    let mut p = Project::new(&whole, Some(&late), 10.0, 10.0);
    p.settings.remove_background = false;
    let (args, state) = (json!({ "project": p, "path": out, "patience": 4.0 }), Mutex::new((0.0, rest.into_iter())));
    let r = within(90, "내보내기", move || call("export", args, Some(&|v| {
        let mut s = state.lock().unwrap();
        if v < s.0 { if let Some(x) = s.1.next() { use std::io::Write; std::fs::OpenOptions::new().append(true).open(&late).unwrap().write_all(&x).unwrap(); } }
        s.0 = v;
    })));
    assert_eq!(r.map(|_| ()), Ok(()));
    assert_eq!((frames(&out, 16, 9).len(), black(&out)), (300, vec![]));
}

/// 읽다가 탈이 난 소리를 거기서 끝난 것으로 돌려주면, 그 뒤의 말이 모두 무음이 되어 잘려 나간다.
#[test]
fn 읽지_못한_소리는_무음이_아니다() {
    let Some(room) = Room::new("소리") else { return };
    let (whole, files) = broken(&room);
    let hurt = room.path("hurt.mp4");
    // 4~5초의 소리만 못 읽게 만든다.
    let o = Command::new("ffprobe").args(["-v", "error", "-select_streams", "a", "-show_entries", "packet=pts_time,pos,size", "-of", "json", &whole]).output().unwrap();
    let packets: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let mut w = std::fs::read(&whole).unwrap();
    let num = |p: &serde_json::Value, k: &str| p[k].as_str().unwrap().parse::<f64>().unwrap();
    for p in packets["packets"].as_array().unwrap() { if (4.0..5.0).contains(&num(p, "pts_time")) { let a = num(p, "pos") as usize; w[a..a + num(p, "size") as usize].fill(0xFF); } }
    std::fs::write(&hurt, w).unwrap();
    let e = Native.envelopes(&hurt).unwrap_err();
    assert!(e.contains("hurt.mp4"), "어느 파일인지 알려 준다: {e}");
    assert!(Native.voice(&Project::new(&hurt, None, 10.0, 0.0), &room.path("말.pcm")).is_err());
    // 끊긴 녹화는 있는 곳까지 읽는다. 조각은 1초마다 있고, 그 안에서는 소리가 영상보다 뒤에 적힌다.
    for (f, least) in [(&files[0], 6.8), (&files[1], 8.7)] { let db = Native.envelopes(f).unwrap(); assert!(db.len() == 1 && db[0].len() as f64 * 0.03 > least && db[0].iter().skip(5).all(|x| *x > -60.0), "{f}: {:.2}초", db[0].len() as f64 * 0.03); }
    // 소리가 없는 것은 탈이 아니다.
    let (mute, still) = (room.path("소리 없음.mp4"), room.path("그림.png"));
    make(&["-i", &whole, "-an", "-c", "copy", &mute]);
    make(&["-i", &whole, "-frames:v", "1", &still]);
    for f in [&mute, &still] { assert!(Native.envelopes(f).unwrap().is_empty(), "{f}"); }
}

/// 맥이 풀지 못하는 소리 트랙(DTS, 예전 맥에서는 아이폰의 공간 음향)은 빼고 듣고, 빼고 내보낸다. 하나라도 섞이면 내보내기가 통째로 그친다.
#[test]
fn 풀지_못하는_소리_트랙은_빼고_쓴다() {
    let Some(room) = Room::new("모르는 소리") else { return };
    let (whole, two, out) = (room.path("온전.mp4"), room.path("트랙 둘.mp4"), room.path("결과.mp4"));
    pattern(3.0, 3.0, &whole);
    make(&["-i", &whole, "-map", "0:v", "-map", "0:a", "-map", "0:a", "-c", "copy", &two]);
    let w = std::fs::read(&two).unwrap();
    let kinds: Vec<usize> = w.windows(4).enumerate().filter(|(_, x)| *x == b"mp4a").map(|(i, _)| i).collect();
    assert_eq!(kinds.len(), 2);
    // 소리의 종류를 맥이 모르는 것으로 바꿔 적는다.
    let strange = |name: &str, which: &[usize]| { let (f, mut w) = (room.path(name), w.clone()); for i in which { w[kinds[*i]..kinds[*i] + 4].copy_from_slice(b"zzzz"); } std::fs::write(&f, w).unwrap(); f };
    let heard = |f: &str| Native.envelopes(f).map(|x| x.iter().map(|db| db.iter().skip(5).all(|x| *x > -60.0)).collect::<Vec<_>>());
    for f in [strange("둘째.mp4", &[1]), strange("첫째.mp4", &[0])] {
        assert_eq!((Native.probe(&f).unwrap().audio, heard(&f)), (2, Ok(vec![true])), "{f}");
        export(&f, &Project::new(&f, None, 3.0, 0.0), &out);
        assert_eq!(heard(&out), Ok(vec![true]), "{f}");
    }
    // 그런 것뿐이면 조용한 것으로 치지 않고 알린다.
    let e = heard(&strange("둘 다.mp4", &[0, 1])).unwrap_err();
    assert!(e.contains("둘 다.mp4"), "{e}");
}

/// 0.5초도 안 되는 영상에서는 견줄 장면이 없다. 한 장도 부탁하지 않으면 맥의 그림 뽑기는 영영 답하지 않는다.
#[test]
fn 아주_짧은_영상의_화면_변화도_금세_본다() {
    let Some(room) = Room::new("짧음") else { return };
    let f = room.path("짧은 영상.mp4");
    pattern(0.4, 0.4, &f);
    assert!(within(20, "화면 변화", move || Native.activity(&f, 0.4)).unwrap().values.is_empty());
}

/// 빈 화면은 64×64짜리 파일이다. 그 크기가 결과의 크기가 되면 안 된다.
#[test]
fn 빈_화면_파일의_크기를_따르지_않는다() {
    let Some(room) = Room::new("크기") else { return };
    let (film, tall, blank) = (room.path("영상.mp4"), room.path("세로.mp4"), room.blank("#336699"));
    plain("red", "640x360", 1.0, &film);
    plain("red", "180x320", 1.0, &tall);
    let size = |own: &str, clips: Vec<Clip>| { let mut p = joined(clips); p.screen_path = own.into(); let i = shot(&room, &p, 0.5, None); (i.w, i.h) };
    let (b, f, t) = (clip(&blank, 0.0, 1.0), clip(&film, 0.0, 1.0), clip(&tall, 0.0, 1.0));
    assert_eq!(size("project-1", vec![b.clone(), f.clone()]), (640, 360), "빈 화면이 앞에 있어도 첫 영상의 크기다");
    for own in ["project-1", &blank] { assert_eq!(size(own, vec![b.clone()]), (1920, 1080), "빈 화면뿐이다"); }
    assert_eq!(size(&film, vec![b, t.clone(), f]), (640, 360), "처음 연 녹화가 타임라인에 있으면 그것을 따른다");
    assert_eq!(size(&film, vec![t]), (180, 320), "처음 연 녹화를 빼냈다");
}

/// 4K보다 큰 화면을 그대로 맡기면 맥의 H.264가 크기를 제멋대로 줄이거나 초당 장수를 반으로 떨어뜨린다.
#[test]
fn 큰_화면도_비율대로_줄이고_초당_30장으로_낸다() {
    let Some(room) = Room::new("4K") else { return };
    for (w, h, to) in [(3840, 2400, (3642, 2276)), (4096, 2160, (3840, 2026)), (2880, 5120, (2160, 3840)), (3456, 2234, (3456, 2234))] {
        let (f, out) = (room.path("큰 화면.mov"), room.path("결과.mp4"));
        make(&["-f", "lavfi", "-i", &format!("testsrc2=s={w}x{h}:r=30:d=1"), "-pix_fmt", "yuvj420p", "-c:v", "mjpeg", "-q:v", "5", &f]);
        export(&format!("{w}x{h}"), &Project::new(&f, None, 1.0, 0.0), &out);
        let i = Native.probe(&out).unwrap();
        assert_eq!((i.width as i32, i.height as i32, frames(&out, 16, 9).len()), (to.0, to.1, 30), "{w}×{h}");
    }
}

/// 녹화는 소리가 장면보다 조금 긴 것이 보통이고, 장면이 늦게 시작하는 것도 있다. 그 자리는 가장 가까운 장면으로 채운다(비워 두면 이어 붙인 곳마다 검게 번쩍인다).
#[test]
fn 장면이_소리보다_짧아도_검은_장면이_없다() {
    let Some(room) = Room::new("이음") else { return };
    let out = room.path("결과.mp4");
    for sound in [3.06, 3.5] {
        let f = room.path(&format!("소리 {sound}.mp4"));
        pattern(3.0, sound, &f);
        export("이음", &joined(vec![clip(&f, 0.0, sound), clip(&f, 0.0, sound)]), &out);
        let n = frames(&out, 16, 9).len() as f64;
        assert!((n - sound * 60.0).abs() <= 1.0 && black(&out).is_empty(), "소리 {sound}초: 장면 {n}개, 검은 장면 {:?}", black(&out));
        // 장면이 끝난 뒤에는 마지막 장면이 그대로 있다.
        let p = Project::new(&f, None, sound, 0.0);
        assert!(apart(&shot(&room, &p, 2.98, Some(180.0)).px, &shot(&room, &p, sound - 0.05, Some(180.0)).px) < 1.0, "마지막 장면이 아니다");
    }
    // 늦게 시작하는 영상. 없는 앞부분을 해독기 탓으로 여겨 처음부터 다시 내보내지도 않는다(진행률이 뒤로 가지 않는다).
    let (base, late, parts) = (room.path("장면.mp4"), room.path("늦음.mov"), room.path("조각.mp4"));
    pattern(20.0, 20.0, &base);
    make(&["-itsoffset", "0.4", "-i", &base, "-i", &base, "-map", "0:v", "-map", "1:a", "-c", "copy", &late]);
    make(&["-i", &base, "-t", "5", "-c", "copy", "-movflags", "+empty_moov+default_base_moof", "-frag_duration", "1000000", &parts]);
    for (f, len) in [(&late, 20.0), (&parts, 5.0)] {
        let at_once = || {
            let last = std::sync::Arc::new(Mutex::new((0.0, false)));
            let (args, l) = (json!({ "project": Project::new(f, None, len, 0.0), "path": out, "patience": 8.0 }), last.clone());
            let _ = std::fs::remove_file(&out);
            within(60, f, move || call("export", args, Some(&|v| { let mut l = l.lock().unwrap(); *l = (v, l.1 || v < l.0); }))).unwrap();
            let again = last.lock().unwrap().1;
            !again
        };
        assert!((0..3).any(|_| at_once()), "{f}: 늘 두 번 내보낸다");   // 맥이 멈춰 서서 다시 하는 일도 드물게 있다
        assert!(black(&out).is_empty(), "{f}: 검은 장면 {:?}", black(&out));
    }
}

/// 프레임의 경계에서 자르면 잘라 낸 장면은 한 장도 나오지 않고 남긴 장면은 빠지지 않는다. 조각의 처음으로 가면 그 조각의 첫 장면이 보인다.
#[test]
fn 잘라_낸_장면은_한_장도_나오지_않는다() {
    let Some(room) = Room::new("자름") else { return };
    let (f, out) = (room.path("화면.mp4"), room.path("결과.mp4"));
    // 잘라 낼 장면은 빨강, 그 뒤 조각의 첫 장면은 파랑. 뒤의 번호들은 초로 바꾸어 셈하면 딱 떨어지지 않고 아주 조금 모자라는 곳이다.
    let cuts = [(30, 44), (60, 73), (120, 131), (140, 146), (150, 161), (170, 176)];
    let when = |f: &dyn Fn((usize, usize)) -> String| cuts.map(f).join("+");
    let look = format!("drawbox=color=red:t=fill:enable='{}',drawbox=color=blue:t=fill:enable='{}',", when(&|(a, b)| format!("between(n,{a},{})", b - 1)), when(&|(_, b)| format!("eq(n,{b})")));
    film(&["-f", "lavfi", "-i", "color=0x208040:s=640x360:r=30:d=7"], &look, &[], &f);
    let at = |n: usize| n as f64 / 30.0 - 0.7;
    let mut p = joined(vec![clip(&f, 0.7, 7.0)]);
    p.proposals = cuts.iter().map(|&(a, b)| Proposal::manual(Kind::Cut, at(a), at(b))).collect();
    export("자름", &p, &out);
    let all = frames(&out, 1, 1);
    let of = |k: usize| all.iter().enumerate().filter(|(_, c)| c[k] > 120).map(|(i, _)| i).collect::<Vec<_>>();
    assert_eq!((all.len(), of(0), of(2)), (128, vec![], vec![9, 25, 72, 81, 85, 94]), "장면의 수, 잘라 낸 장면, 조각의 첫 장면");
    for (_, b) in cuts { let c = shot(&room, &p, at(b), Some(180.0)).at(160, 90); assert!(c[2] > 120, "{b}번째 장면이어야 한다: {c:?}"); }
}

/// 영상 레이어도 화면이나 얼굴처럼, 장면이 늦게 시작하거나 소리보다 먼저 끝난 자리를 가까운 장면으로 채우고, 파일이 끝나면 사라진다. 자른 자리에서 끊기지도 않는다. 미리보기와 내보낸 영상이 같고, 윈도우 엔진과도 같다.
#[test]
fn 레이어는_파일이_끝나면_사라진다() {
    let Some(room) = Room::new("레이어") else { return };
    let (back, mute, long, late, out) = (room.path("화면.mp4"), room.path("소리 없음.mp4"), room.path("긴 소리.mp4"), room.path("늦은 장면.mp4"), room.path("결과.mp4"));
    plain("0x208040", "640x360", 6.0, &back);
    plain("red", "640x360", 2.0, &mute);
    voiced("color=red:r=30", 2.0, 3.0, &long);
    make(&["-itsoffset", "0.6", "-i", &mute, "-i", &long, "-map", "0:v", "-map", "1:a", "-c", "copy", &late]);
    for (f, end) in [(&mute, 3.0), (&long, 4.0), (&late, 4.0)] {
        let mut p = Project::new(&back, None, 6.0, 0.0);
        p.proposals = vec![over(f, 1.0, 6.0)];
        for t in [0.5, 1.2, 2.0, 2.9, 3.1, 3.9, 4.1, 5.0] { let c = shot(&room, &p, t, Some(180.0)).at(160, 90); assert_eq!(c[0] > 150 && c[1] < 60, t > 1.0 && t < end, "{f} {t}초: {c:?}"); }
        export("레이어", &p, &out);
        let (a, b) = red(&out);
        assert!((30..36).contains(&a) && b == end as usize * 30 - 1, "{f}: 빨강이 보이는 장면 {a}~{b}");   // 처음 몇 장은 서서히 나타난다
    }
    // 자른 자리를 지나가는 레이어는 끊기지 않는다. 맥은 시간을 1/600초로 적는데, 이 숫자들은 레이어의 길이를 따로 적으면 정확히 1초인 장면에서 비는 자리가 생기는 것들이다.
    let mut p = Project::new(&back, None, 6.0, 0.0);
    p.proposals = vec![Proposal::manual(Kind::Cut, 1.0025, 1.5), over(&long, 0.201, 2.1)];
    export("이음매", &p, &out);
    let (a, b) = red(&out);
    assert!((6..12).contains(&a) && (42..48).contains(&b), "빨강이 보이는 장면 {a}~{b}");
}

/// 얼굴 녹화가 화면보다 먼저 끝나는 일은 흔하다. 조금(0.5초까지) 먼저 끝난 것은 끝까지 채우고, 많이 남았으면 사라진다. 미리보기와 내보낸 영상이 같다.
#[test]
fn 먼저_끝난_얼굴은_깜빡이지도_굳은_채_남지도_않는다() {
    let Some(room) = Room::new("얼굴끝") else { return };
    let (mute, long, out) = (room.path("소리 없음.mp4"), room.path("긴 소리.mp4"), room.path("결과.mp4"));
    plain("red", "640x360", 3.0, &mute);
    voiced("color=red:r=30", 3.0, 3.06, &long);
    // (화면의 길이, 얼굴이 마지막으로 보이는 장면)
    for (f, own, cases) in [(&mute, 3.0, [(3.4, 101), (6.0, 89)]), (&long, 3.06, [(3.4, 101), (6.0, 91)])] {
        for (len, last) in cases {
            let back = room.path(&format!("화면 {len}.mp4"));
            plain("0x208040", "640x360", len, &back);
            let mut p = Project::new(&back, Some(f), len, own);
            (p.settings.default_layout, p.settings.remove_background) = (Layout::FaceFull, false);
            export("얼굴", &p, &out);
            assert_eq!(red(&out), (0, last), "{f}, 화면 {len}초");
            for t in [2.9, 3.03, 3.3, len - 0.05] { let c = shot(&room, &p, t, Some(180.0)).at(160, 90); assert_eq!(c[0] > 150 && c[1] < 60, (t * 30.0).ceil() as usize <= last, "{f}, 화면 {len}초의 {t}초: {c:?}"); }
        }
    }
}

/// 화면보다 큰 그림도 끌어 놓은 자리에 놓인다. 예전에는 한 번 옮기면 한쪽 끝에 붙어 움직이지 않았다.
#[test]
fn 화면보다_큰_그림도_옮긴_자리에_놓인다() {
    let Some(room) = Room::new("큰그림") else { return };
    let (back, tall, wide, dot) = (room.path("화면.mp4"), room.path("세로.png"), room.path("가로.png"), room.path("점.png"));
    plain("0x208040", "640x360", 1.0, &back);
    // 위(왼쪽) 절반은 빨강, 나머지는 하양.
    make(&["-f", "lavfi", "-i", "color=red:s=640x360", "-f", "lavfi", "-i", "color=white:s=640x360", "-filter_complex", "vstack", "-frames:v", "1", &tall]);
    make(&["-f", "lavfi", "-i", "color=red:s=640x360", "-f", "lavfi", "-i", "color=white:s=640x360", "-filter_complex", "hstack", "-frames:v", "1", &wide]);
    make(&["-f", "lavfi", "-i", "color=red:s=100x100", "-frames:v", "1", &dot]);
    let see = |path: &str, scale: f64, x: Option<f64>, y: Option<f64>| { let mut p = Project::new(&back, None, 1.0, 0.0); p.proposals = vec![Proposal { x, y, scale: Some(scale), ..over(path, 0.0, 1.0) }]; shot(&room, &p, 0.5, None) };
    let red = |c: [u8; 4]| c[0] > 150 && c[1] < 80;   // 하양이 아니다
    // 가운데(빨강과 하양의 경계)가 놓은 자리에 온다. 끝까지 끌어도 빈 곳이 생기지 않는다.
    for (y, edge) in [(0.4, 144), (0.5, 180), (0.6, 216), (0.1, 36), (0.9, 324)] {
        let i = see(&tall, 2.0, None, Some(y));
        assert!(red(i.at(320, edge - 10)) && !red(i.at(320, edge + 10)), "세로 {y}: {:?} {:?}", i.at(320, edge - 10), i.at(320, edge + 10));
    }
    for (x, edge) in [(0.4, 256), (0.6, 384)] {
        let i = see(&wide, 1.0, Some(x), None);
        assert!(red(i.at(edge - 10, 180)) && !red(i.at(edge + 10, 180)), "가로 {x}: {:?} {:?}", i.at(edge - 10, 180), i.at(edge + 10, 180));
    }
    // 작은 그림은 지금처럼 화면을 벗어나지 않는다.
    let i = see(&dot, 0.2, Some(0.0), Some(1.0));
    assert!(red(i.at(3, 356)) && red(i.at(68, 292)) && !red(i.at(76, 356)) && !red(i.at(3, 284)));
}
