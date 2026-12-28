//! 맥 엔진이 까다로운 파일을 제대로 다루는지 본다: 끊긴 녹화, 돌려 찍은 영상, 소리보다 짧은 영상, 4K보다 큰 화면, 읽지 못하는 소리.
//! 영상은 ffmpeg로 그때그때 만든다(ffmpeg가 없으면 그 시험은 건너뛴다). 미리보기는 stage.rs에서 본다.
#![cfg(target_os = "macos")]
use duocut_core::{Cam, Clip, Kind, Layout, Place, Project, Proposal, Scene, Window};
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
        for f in std::fs::read_dir(format!("{}/pace", self.dir)).into_iter().flatten().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "caf")) { let _ = std::fs::remove_file(f.path()); }
        for d in ["/blank", "/pace", ""] { let _ = std::fs::remove_dir(format!("{}{d}", self.dir)); }   // 비어 있을 때만 지워진다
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
fn clip(path: &str, start: f64, end: f64) -> Clip { Clip { id: format!("{start}-{end}"), path: path.into(), face: None, start, end, offset: None, volume: None, voice: None, cams: vec![] } }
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
    let ask = |op: &'static str, p: &Project, to: &str| -> Res<()> {
        let args = json!({ "project": p, "path": to, "time": 7.0, "height": 180.0, "patience": 4.0 });
        within(60, op, move || call(op, args, None)).map(|_| ())
    };
    let mut p = Project::new(&whole, Some(&hole), 10.0, 10.0);
    p.settings.remove_background = false;
    assert!(ask("export", &p, &out).unwrap_err().starts_with("내보내기가 도중에 멈춰 서서"));
    assert!(!Path::new(&out).exists(), "만들다 만 파일이 남았다");
    assert!(ask("snapshot", &p, &room.path("장면.png")).unwrap_err().starts_with("장면이 나오지 않아"));
    for op in ["export", "snapshot"] { assert_eq!(ask(op, &Project::new(&whole, None, 10.0, 0.0), &room.path(&format!("온전 {op}"))), Ok(()), "잘 나아가는데 그만두었다"); }
}

/// 멀쩡한 영상도 드물게 맥 안에서 멈춰 선다. 긴 녹화일수록 그러기 쉬우므로 처음부터 다시 하지 않고 그 자리부터 이어 가야 하고, 이은 자리에서 장면이 빠지거나 두 번 나오면 안 된다.
/// 뒤늦게 도착하는 파일로 흉내 낸다: 1/4쯤과 3/5쯤이 비어 있다가, 멈춰 선 다음에 하나씩 도착한다.
#[test]
fn 멈춰_서면_그_자리부터_이어_간다() {
    let Some(room) = Room::new("이어 가기") else { return };
    let (whole, late, want, out) = (room.path("온전.mp4"), room.path("오는 중.mp4"), room.path("바라는 것.mp4"), room.path("결과.mp4"));
    pattern(10.0, 10.0, &whole);
    let mut w = std::fs::read(&whole).unwrap();
    let (at, n) = table(&w);
    let spot = |w: &[u8], k: usize| u32::from_be_bytes(w[at + k * 4..at + k * 4 + 4].try_into().unwrap()) as usize;
    // 두 칸이 가리키는 것을 파일 끝의 뒤로 보내고, 멈춰 설 때마다 하나씩 이어 적는다.
    let (mut end, mut rest) = (w.len(), vec![]);
    for k in [n / 4, n * 3 / 5] {
        rest.push(w[spot(&w, k)..spot(&w, k + 1)].to_vec());
        w[at + k * 4..at + k * 4 + 4].copy_from_slice(&(end as u32).to_be_bytes());
        end += rest.last().unwrap().len();
    }
    std::fs::write(&late, w).unwrap();
    let edit = |f: &str| { let mut p = Project::new(&whole, Some(f), 10.0, 10.0); (p.settings.default_layout, p.settings.remove_background) = (Layout::FaceFull, false); p };
    export("온전한 것", &edit(&whole), &want);
    let (args, seen) = (json!({ "project": edit(&late), "path": out, "patience": 6.0 }), std::sync::Arc::new(Mutex::new((vec![0.0], 0, rest.into_iter()))));
    let s = seen.clone();
    let r = within(60, "내보내기", move || call("export", args, Some(&|v| {
        let mut s = s.lock().unwrap();
        s.1 = if v > 0.0 && v == *s.0.last().unwrap() { s.1 + 1 } else { 0 };
        if s.1 == 2 { if let Some(x) = s.2.next() { use std::io::Write; std::fs::OpenOptions::new().append(true).open(&late).unwrap().write_all(&x).unwrap(); } }
        s.0.push(v);
    })));
    assert_eq!(r.map(|_| ()), Ok(()));
    let s = seen.lock().unwrap();
    assert!(s.2.len() == 0 && s.0.is_sorted(), "두 번 멈춰 서고, 진행률은 뒤로 가지 않는다: {:?}", s.0);
    let (a, b) = (frames(&want, 64, 36), frames(&out, 64, 36));
    assert_eq!((a.len(), b.len()), (300, 300));
    for i in 0..300 {
        assert!(apart(&a[i], &b[i]) < 1.5, "{i}번째 장면이 다르다: {:.2}", apart(&a[i], &b[i]));
        assert!(i == 0 || apart(&a[i - 1], &a[i]) > 2.0, "한 장이 밀려도 모를 영상이다: {i} {:.2}", apart(&a[i - 1], &a[i]));
    }
}

/// 1초마다 0.2초씩 하얗게 번쩍이면서 왼쪽 채널에서만 삐 소리가 나는 영상. 잘라 내고 이어 붙여도 번쩍임과 소리가 함께 나와야 하고, 소리의 크기와 방향도 그대로여야 한다.
#[test]
fn 소리와_장면이_함께_간다() {
    let Some(room) = Room::new("함께") else { return };
    let (src, out) = (room.path("번쩍.mp4"), room.path("결과.mp4"));
    film(&["-f", "lavfi", "-i", "color=black:s=640x360:r=30:d=8,drawbox=c=white:t=fill:enable='lt(mod(t,1),0.2)'", "-f", "lavfi", "-i", "aevalsrc='0.5*sin(2*PI*1000*t)*lt(mod(t,1),0.2)|0':s=48000:d=8"], "", &["-map", "0:v", "-map", "1:a", "-c:a", "aac", "-b:a", "192k"], &src);
    let mut p = joined(vec![clip(&src, 0.5, 4.5), clip(&src, 4.8, 8.0)]);
    p.proposals = vec![Proposal::manual(Kind::Cut, 1.0, 1.8)];
    export("번쩍", &p, &out);
    let loud = |c: usize| -> Vec<f64> {   // 0.01초마다 소리의 크기
        let o = Command::new("ffmpeg").args(["-v", "error", "-i", &out, "-af", &format!("pan=mono|c0=c{c}"), "-ar", "48000", "-f", "f32le", "-"]).output().unwrap().stdout;
        o.chunks_exact(4).map(|x| f32::from_le_bytes(x.try_into().unwrap()) as f64).collect::<Vec<_>>().chunks(480).map(|c| (c.iter().map(|v| v * v).sum::<f64>() / c.len() as f64).sqrt()).collect()
    };
    let starts = |on: Vec<bool>, step: f64| -> Vec<f64> { (1..on.len()).filter(|&i| on[i] && !on[i - 1]).map(|i| i as f64 * step).collect() };
    let (left, right) = (loud(0), loud(1));
    let (flash, beep) = (starts(frames(&out, 1, 1).iter().map(|f| f[0] > 128).collect(), 1.0 / 30.0), starts(left.iter().map(|v| *v > 0.17).collect(), 0.01));
    assert_eq!((flash.len(), beep.len()), (6, 6), "{flash:?} {beep:?}");
    for (a, b) in flash.iter().zip(&beep) { assert!((a - b).abs() < 0.045, "번쩍임 {a:.3}초, 소리 {b:.3}초"); }
    let most = left.iter().fold(0.0f64, |a, b| a.max(*b));
    assert!((most - 0.354).abs() < 0.02 && right.iter().all(|v| *v < 0.01), "왼쪽 {most:.3}, 오른쪽 {:.3}", right.iter().fold(0.0f64, |a, b| a.max(*b)));
}

/// 맥이 풀지 못하는 영상(모르는 형식, 몇 점짜리)은 오류로 알린다. 검은 영상을 만들어 놓고 완성했다고 하면 안 된다.
#[test]
fn 풀지_못하는_영상을_검게_내보내지_않는다() {
    let Some(room) = Room::new("모르는 영상") else { return };
    let (src, odd, dot, out) = (room.path("원본.mp4"), room.path("모르는 형식.mp4"), room.path("8x8.mp4"), room.path("결과.mp4"));
    plain("red", "640x360", 2.0, &src);
    let mut w = std::fs::read(&src).unwrap();
    let i = w.windows(4).rposition(|x| x == b"avc1").unwrap();   // 목차에 적힌 형식의 이름
    w[i..i + 4].copy_from_slice(b"zzz1");
    std::fs::write(&odd, w).unwrap();
    plain("red", "8x8", 2.0, &dot);
    for f in [&odd, &dot] {
        let args = json!({ "project": Project::new(f, None, 2.0, 0.0), "path": out });
        match within(60, f, move || call("export", args, None)) {
            Err(e) => assert!(e.contains("재생되는지") && !Path::new(&out).exists(), "{f}: {e}"),
            Ok(_) => { let c = frames(&out, 1, 1)[30].clone(); assert!(c[0] > 150 && c[1] < 100, "{f}: {c:?}"); std::fs::remove_file(&out).unwrap(); }   // 푸는 맥도 있을 수 있다
        }
    }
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
    // 고른 해상도로 키우고 줄인다.
    for (w, h, q, to) in [(1280, 720, 2160, (3840, 2160)), (720, 1280, 2160, (2160, 3840)), (3840, 2160, 1080, (1920, 1080))] {
        let (f, out) = (room.path("고른 화면.mov"), room.path("고른 결과.mp4"));
        make(&["-f", "lavfi", "-i", &format!("testsrc2=s={w}x{h}:r=30:d=1"), "-pix_fmt", "yuvj420p", "-c:v", "mjpeg", "-q:v", "5", &f]);
        let mut p = Project::new(&f, None, 1.0, 0.0); p.quality = Some(q);
        export(&format!("{w}x{h} {q}"), &p, &out);
        let i = Native.probe(&out).unwrap();
        assert_eq!((i.width as i32, i.height as i32, frames(&out, 16, 9).len()), (to.0, to.1, 30), "{w}×{h} {q}");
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
    // 늦게 시작하는 영상.
    let (base, late, parts) = (room.path("장면.mp4"), room.path("늦음.mov"), room.path("조각.mp4"));
    pattern(20.0, 20.0, &base);
    make(&["-itsoffset", "0.4", "-i", &base, "-i", &base, "-map", "0:v", "-map", "1:a", "-c", "copy", &late]);
    make(&["-i", &base, "-t", "5", "-c", "copy", "-movflags", "+empty_moov+default_base_moof", "-frag_duration", "1000000", &parts]);
    for (f, len) in [(&late, 20.0), (&parts, 5.0)] {
        export(f, &Project::new(f, None, len, 0.0), &out);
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

/// 다듬은 목소리와 말할 때 줄어드는 음악이 맥 엔진과 공통 엔진에서 똑같이 나온다.
#[test]
fn 목소리와_음악_줄이기가_두_엔진에서_같다() {
    use duocut_core::{voice, Voiced};
    let Some(room) = Room::new("voiced") else { return };
    let ff = Ff::find().unwrap();
    let dir = std::path::PathBuf::from(&room.dir);
    let at = |n: &str| room.path(n);
    let e = Native;
    let tone = |n: &str, hz: f64, amp: f64| { let mut w = voice::Wav::new(&dir.join(n), 1, voice::RATE * 8).unwrap(); for i in 0..voice::RATE * 8 { w.put(((i as f64 * hz * std::f64::consts::TAU / 48000.0).sin() * amp) as f32).unwrap(); } w.done().unwrap(); };
    tone("mic.wav", 440.0, 0.2); tone("new.wav", 880.0, 0.2); tone("music.wav", 200.0, 0.4);
    // 440Hz가 말소리로 든 영상
    let mut p = Project::new("project-a", None, 8.0, 0.0);
    p.canvas = Some(vec![128, 72]);
    p.clips = Some(vec![Clip { id: "a".into(), path: room.blank("#336699"), face: None, start: 0.0, end: 8.0, offset: None, volume: None, voice: None, cams: vec![] }]);
    let mut q = Proposal::manual(Kind::Sound, 0.0, 8.0); q.path = Some(at("mic.wav")); p.proposals.push(q);
    e.export(&p, &at("film.mp4"), &|_| {}).unwrap();
    // 그 영상의 목소리를 880Hz로 바꾸고, 2~4초에 말한 것으로 하고, 200Hz 음악을 깐다. 앞 1초는 잘라 낸다.
    let mut p = Project::new("project-b", None, 8.0, 0.0);
    p.canvas = Some(vec![128, 72]);
    p.clips = Some(vec![Clip { id: "a".into(), path: at("film.mp4"), face: None, start: 0.0, end: 8.0, offset: None, volume: None, voice: Some(Voiced { path: at("new.wav"), even: true, ..Default::default() }), cams: vec![] }]);
    p.proposals = vec![Proposal::manual(Kind::Cut, 0.0, 1.0)];
    p.speech = Some([(at("film.mp4"), vec![(3.0, 4.0)])].into());
    (p.settings.music_path, p.settings.music_volume, p.settings.music_duck) = (Some(at("music.wav")), 0.5, true);
    let hear = |f: &str| -> Vec<f32> { let ch = e.pcm(f, 0, &at("x.raw")).unwrap(); std::fs::read(dir.join("x.raw")).unwrap().chunks_exact(4 * ch).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect() };
    let has = |x: &[f32], hz: f64, t: f64| { let x = &x[(t * 48000.0) as usize..][..9600]; let (mut a, mut b) = (0.0, 0.0); for (i, v) in x.iter().enumerate() { let w = std::f64::consts::TAU * hz * i as f64 / 48000.0; a += *v as f64 * w.cos(); b += *v as f64 * w.sin(); } 2.0 * (a * a + b * b).sqrt() / x.len() as f64 };
    e.export(&p, &at("mac.mp4"), &|_| {}).unwrap();
    let mac = hear(&at("mac.mp4"));
    let media: std::sync::Arc<dyn duocut_engine::soft::media::Media> = std::sync::Arc::new(ff);
    let plan = duocut_engine::soft::plan::Plan::new(&p, &*media, None).unwrap();
    let soft: Vec<f32> = duocut_engine::soft::mix::Mixer::new(media, &plan).read(0, 48000 * 7).chunks_exact(2).map(|f| f[0]).collect();
    for (name, x) in [("맥", &mac), ("공통", &soft)] {
        assert!((has(x, 880.0, 0.3) - 0.2).abs() < 0.03 && has(x, 440.0, 0.3) < 0.01, "{name}: 새 목소리가 나온다 {} {}", has(x, 880.0, 0.3), has(x, 440.0, 0.3));
        assert!((has(x, 200.0, 0.3) - 0.2).abs() < 0.02 && (has(x, 200.0, 2.4) - 0.06).abs() < 0.01 && (has(x, 200.0, 4.5) - 0.2).abs() < 0.02, "{name}: 말하는 동안만 음악이 준다 {} {} {}", has(x, 200.0, 0.3), has(x, 200.0, 2.4), has(x, 200.0, 4.5));
        assert!((has(x, 200.0, 5.9) - 0.1).abs() < 0.03, "{name}: 끝에서 줄어든다 {}", has(x, 200.0, 5.9));
    }
    // 만들어 둔 목소리 파일이 없어지면 원래 소리가 난다.
    std::fs::remove_file(dir.join("new.wav")).unwrap();
    e.export(&p, &at("lost.mp4"), &|_| {}).unwrap();
    assert!((has(&hear(&at("lost.mp4")), 440.0, 0.3) - 0.2).abs() < 0.03);
    // 소리 꺼내기: 길이와 높이가 그대로다. 두 엔진이 같은 값을 준다.
    let a = hear(&at("film.mp4"));
    let ch = duocut_engine::soft::run::pcm(&duocut_engine::soft::ff::Ff::find().unwrap(), &at("film.mp4"), 0, &at("y.raw")).unwrap();
    let b: Vec<f32> = std::fs::read(dir.join("y.raw")).unwrap().chunks_exact(4 * ch).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    for x in [&a, &b] { assert!((x.len() as f64 / 48000.0 - 8.0).abs() < 0.1 && (has(x, 440.0, 4.0) - 0.2).abs() < 0.02, "{} {}", x.len(), has(x, 440.0, 4.0)); }
    assert_eq!(e.recording(), None);
    assert!(e.record_stop().is_err());
}

/// 카메라 여러 대로 찍은 녹화: 구간마다 고른 카메라가 얼굴 자리에 나온다. 그 시간을 덮지 못하는 카메라면 화면만 나온다. 두 엔진이 같다.
#[test]
fn 구간마다_고른_카메라가_나온다() {
    let Some(room) = Room::new("카메라") else { return };
    let (back, face, two, three, out) = (room.path("화면.mp4"), room.path("얼굴.mp4"), room.path("카메라2.mp4"), room.path("카메라3.mp4"), room.path("결과.mp4"));
    // 화면은 어둡고, 얼굴은 빨강, 2번 카메라는 초록, 3번 카메라는 파랑(3초에서 끝난다).
    for (color, len, to) in [("0x202020", 8.0, &back), ("red", 8.0, &face), ("0x00FF00", 8.0, &two), ("blue", 3.0, &three)] { plain(color, "640x360", len, to); }
    let mut p = Project::new(&back, Some(&face), 8.0, 8.0);
    p.clips = Some(vec![Clip { face: Some(face.clone()), cams: vec![Cam::new(two.clone(), 0.0, None), Cam::new(three.clone(), 0.0, Some("옆".into()))], ..clip(&back, 0.0, 8.0) }]);
    (p.settings.remove_background, p.settings.layout_transition) = (false, 0.0);
    p.set_layout(1.0, 2.0, Layout::Pip, Some(2));
    p.set_layout(2.0, 4.0, Layout::Pip, Some(1));
    p.set_layout(4.0, 6.0, Layout::FaceFull, Some(1));
    p.set_layout(6.0, 8.0, Layout::Pip, Some(2));
    export("카메라", &p, &out);
    // (작은 얼굴 자리, 왼쪽 위)에 보일 것: r 빨강, g 초록, b 파랑, k 화면
    let want = |t: f64| if t < 1.0 { "rk" } else if t < 2.0 { "bk" } else if t < 4.0 { "gk" } else if t < 6.0 { "gg" } else { "kk" };
    let name = |c: &[u8]| match (c[0] > 150, c[1] > 150, c[2] > 150) { (true, false, false) => 'r', (false, true, false) => 'g', (false, false, true) => 'b', _ if c.iter().all(|x| *x < 90) => 'k', _ => '?' };
    let shots = frames(&out, 32, 18);
    assert!((shots.len() as f64 / 30.0 - 8.0).abs() < 0.07, "{}장", shots.len());
    for (i, f) in shots.iter().enumerate() {
        let t = (i as f64 + 0.5) / 30.0;
        if [1.0, 2.0, 4.0, 6.0, 8.0].iter().any(|b: &f64| (b - t).abs() < 0.07) { continue; }   // 바뀌는 곳의 한두 장은 압축 때문에 색이 섞인다
        let got: String = [(15 * 32 + 27) * 3, (2 * 32 + 2) * 3].iter().map(|&at| name(&f[at..at + 3])).collect();
        assert_eq!(got, want(t), "맥 {i}번째 장면({t:.2}초): {:?} {:?}", &f[(15 * 32 + 27) * 3..][..3], &f[(2 * 32 + 2) * 3..][..3]);
    }
    let media: std::sync::Arc<dyn duocut_engine::soft::media::Media> = std::sync::Arc::new(Ff::find().unwrap());
    let plan = duocut_engine::soft::plan::Plan::new(&p, &*media, None).unwrap();
    let mut painter = duocut_engine::soft::paint::Painter::new(media);
    for t in [0.5, 1.5, 2.5, 3.5, 5.0, 6.5, 7.5] {
        let img = painter.frame(&plan, t).unwrap().0;
        let got: String = [(540, 300), (40, 40)].iter().map(|&(x, y)| name(&img.at(x, y)[..3])).collect();
        assert_eq!(got, want(t), "공통 {t}초");
    }
}

/// 소스가 여럿인 녹화: 구간마다 화면을 채울 소스와 작은 화면의 소스, 그 자리를 따로 고른다. 내보낸 영상과 윈도우 엔진이 같다.
#[test]
fn 구간마다_고른_소스가_화면을_채우고_작은_화면이_제자리에_놓인다() {
    let Some(room) = Room::new("소스") else { return };
    let (back, face, mon, cam, short, out) = (room.path("화면.mp4"), room.path("얼굴.mp4"), room.path("모니터2.mp4"), room.path("카메라2.mp4"), room.path("카메라3.mp4"), room.path("결과.mp4"));
    // 화면은 어둡고, 얼굴은 빨강, 둘째 모니터(1번)는 노랑, 2번 카메라는 초록, 3번 카메라는 파랑(3초에서 끝난다).
    for (color, len, to) in [("0x202020", 8.0, &back), ("red", 8.0, &face), ("yellow", 8.0, &mon), ("0x00FF00", 8.0, &cam), ("blue", 3.0, &short)] { plain(color, "640x360", len, to); }
    let mut p = Project::new(&back, Some(&face), 8.0, 8.0);
    p.clips = Some(vec![Clip { face: Some(face.clone()), cams: vec![Cam { screen: true, ..Cam::new(mon.clone(), 0.0, None) }, Cam::new(cam.clone(), 0.0, None), Cam::new(short.clone(), 0.0, None)], ..clip(&back, 0.0, 8.0) }]);
    (p.settings.remove_background, p.settings.layout_transition) = (false, 0.0);
    let scene = |l, main, cam| Scene::new("", l, main, cam);
    p.apply_scene(&scene(Layout::Pip, Some(1), None), 1.0, 2.0);
    p.apply_scene(&Scene { place: Some(Place::TopLeft), scale: Some(0.3), ..scene(Layout::Pip, Some(1), Some(2)) }, 2.0, 3.0);
    p.apply_scene(&scene(Layout::ScreenOnly, Some(2), None), 3.0, 4.0);
    p.apply_scene(&Scene { x: Some(0.5), y: Some(0.5), ..scene(Layout::Pip, Some(3), None) }, 4.0, 5.0);   // 3번은 이미 끝났다: 영상 자신이 깔린다
    p.apply_scene(&scene(Layout::FaceFull, None, Some(1)), 5.0, 6.0);
    p.apply_scene(&Scene { place: Some(Place::BottomLeft), ..scene(Layout::Pip, Some(0), Some(2)) }, 6.0, 7.0);
    p.apply_scene(&scene(Layout::Pip, Some(2), Some(2)), 7.0, 8.0);   // 채운 소스를 작게 또 얹으면 그 소스만 나온다
    export("소스", &p, &out);
    // (오른쪽 아래, 왼쪽 위, 가운데, 왼쪽 아래)에 보일 것: r 빨강, g 초록, b 파랑, y 노랑, k 화면
    let want = |t: f64| ["rkkk", "ryyy", "ygyy", "gggg", "kkrk", "yyyy", "rrrg", "gggg"][(t as usize).min(7)];
    let name = |c: &[u8]| match (c[0] > 150, c[1] > 150, c[2] > 150) { (true, false, false) => 'r', (false, true, false) => 'g', (false, false, true) => 'b', (true, true, false) => 'y', _ if c.iter().all(|x| *x < 90) => 'k', _ => '?' };
    let shots = frames(&out, 32, 18);
    assert!((shots.len() as f64 / 30.0 - 8.0).abs() < 0.07, "{}장", shots.len());
    for (i, f) in shots.iter().enumerate() {
        let t = (i as f64 + 0.5) / 30.0;
        if (t - t.round()).abs() < 0.07 { continue; }   // 바뀌는 곳의 한두 장은 압축 때문에 색이 섞인다
        let got: String = [(27, 15), (2, 2), (16, 9), (4, 15)].iter().map(|&(x, y)| name(&f[(y * 32 + x) * 3..][..3])).collect();
        assert_eq!(got, want(t), "맥 {i}번째 장면({t:.2}초)");
    }
    let media: std::sync::Arc<dyn duocut_engine::soft::media::Media> = std::sync::Arc::new(Ff::find().unwrap());
    let plan = duocut_engine::soft::plan::Plan::new(&p, &*media, None).unwrap();
    let mut painter = duocut_engine::soft::paint::Painter::new(media);
    for t in [0.5, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5] {
        let img = painter.frame(&plan, t).unwrap().0;
        let got: String = [(540, 300), (40, 40), (320, 180), (80, 300)].iter().map(|&(x, y)| name(&img.at(x, y)[..3])).collect();
        assert_eq!(got, want(t), "공통 {t}초");
    }
}

/// 작은 화면이 여럿인 구간: 저마다 제자리에 놓이고, 뒤의 것이 위에 오고, 그림이 끝난 소스는 빠진다. 내보낸 영상과 윈도우 엔진이 같다.
#[test]
fn 작은_화면_여럿이_제자리에_놓인다() {
    let Some(room) = Room::new("작은 화면들") else { return };
    let (back, face, mon, cam, short, out) = (room.path("화면.mp4"), room.path("얼굴.mp4"), room.path("모니터2.mp4"), room.path("카메라2.mp4"), room.path("카메라3.mp4"), room.path("결과.mp4"));
    for (color, len, to) in [("0x202020", 8.0, &back), ("red", 8.0, &face), ("yellow", 8.0, &mon), ("0x00FF00", 8.0, &cam), ("blue", 3.0, &short)] { plain(color, "640x360", len, to); }
    let mut p = Project::new(&back, Some(&face), 8.0, 8.0);
    p.clips = Some(vec![Clip { face: Some(face.clone()), cams: vec![Cam { screen: true, ..Cam::new(mon.clone(), 0.0, None) }, Cam::new(cam.clone(), 0.0, None), Cam::new(short.clone(), 0.0, None)], ..clip(&back, 0.0, 8.0) }]);
    (p.settings.remove_background, p.settings.layout_transition) = (false, 0.0);
    let win = |src, place| Window { src, place, ..Window::default() };
    p.apply_scene(&Scene { windows: vec![win(Some(1), Some(Place::BottomLeft)), win(Some(2), Some(Place::TopLeft))], ..Scene::new("", Layout::Pip, None, None) }, 0.0, 2.0);
    p.apply_scene(&Scene { windows: vec![win(None, Some(Place::TopLeft)), win(Some(2), None)], ..Scene::new("", Layout::ScreenOnly, Some(1), None) }, 2.0, 4.0);
    p.apply_scene(&Scene { windows: vec![win(Some(3), None), win(Some(2), None)], ..Scene::new("", Layout::FaceFull, None, None) }, 4.0, 6.0);
    p.apply_scene(&Scene { windows: vec![win(Some(2), Some(Place::TopLeft)), win(Some(1), Some(Place::TopLeft))], ..Scene::new("", Layout::Pip, None, None) }, 6.0, 8.0);
    export("작은 화면들", &p, &out);
    // (오른쪽 아래, 왼쪽 위, 가운데, 왼쪽 아래)에 보일 것: r 빨강, g 초록, y 노랑, k 화면
    let want = |t: f64| ["rgky", "gkyy", "rrrg", "rykk"][((t / 2.0) as usize).min(3)];
    let name = |c: &[u8]| match (c[0] > 150, c[1] > 150, c[2] > 150) { (true, false, false) => 'r', (false, true, false) => 'g', (false, false, true) => 'b', (true, true, false) => 'y', _ if c.iter().all(|x| *x < 90) => 'k', _ => '?' };
    let shots = frames(&out, 32, 18);
    assert!((shots.len() as f64 / 30.0 - 8.0).abs() < 0.07, "{}장", shots.len());
    for (i, f) in shots.iter().enumerate() {
        let t = (i as f64 + 0.5) / 30.0;
        if (t - t.round()).abs() < 0.07 { continue; }
        let got: String = [(27, 15), (4, 3), (16, 9), (4, 15)].iter().map(|&(x, y)| name(&f[(y * 32 + x) * 3..][..3])).collect();
        assert_eq!(got, want(t), "맥 {i}번째 장면({t:.2}초)");
    }
    let media: std::sync::Arc<dyn duocut_engine::soft::media::Media> = std::sync::Arc::new(Ff::find().unwrap());
    let soft = |p: &Project, t: f64| { let plan = duocut_engine::soft::plan::Plan::new(p, &*media, Some(360.0)).unwrap(); duocut_engine::soft::paint::Painter::new(media.clone()).frame(&plan, t).unwrap().0 };
    for t in [1.0, 3.0, 5.0, 7.0] {
        let img = soft(&p, t);
        let got: String = [(540, 300), (90, 70), (320, 180), (90, 300)].iter().map(|&(x, y)| name(&img.at(x, y)[..3])).collect();
        assert_eq!(got, want(t), "공통 {t}초");
    }
    // 창이 움직이는 가운데(소스는 같고 자리만 다르다)와, 창의 소스가 달라 그림째로 넘어가는 가운데도 두 엔진이 같다.
    p.proposals.clear();
    p.settings.layout_transition = 1.0;
    p.apply_scene(&Scene { windows: vec![win(Some(1), Some(Place::BottomLeft)), win(Some(2), Some(Place::TopLeft))], ..Scene::new("", Layout::Pip, None, None) }, 0.0, 2.0);
    p.apply_scene(&Scene { windows: vec![win(Some(1), Some(Place::TopLeft)), Window { scale: Some(0.5), ..win(Some(2), Some(Place::TopRight)) }], ..Scene::new("", Layout::Pip, None, None) }, 2.0, 5.0);
    p.apply_scene(&Scene { windows: vec![win(None, Some(Place::TopLeft)), win(Some(1), Some(Place::Center))], ..Scene::new("", Layout::FaceFull, None, None) }, 5.0, 8.0);
    for t in [1.5, 2.3, 2.5, 4.5, 5.3, 5.5, 7.0] {
        let (a, b) = (shot(&room, &p, t, Some(360.0)), soft(&p, t));
        let d = apart(&a.px, &b.px);
        assert!(d < 1.5, "{t}초: 두 엔진의 차이 {d:.2}");
    }
}

/// 보여 주는 소스가 바뀌는 곳: 겹치기·검게·밀기·끊기. 그동안 앞 그림은 멈추지 않고 계속 흐른다. 내보낸 영상과 윈도우 엔진이 같다.
#[test]
fn 소스가_바뀌는_곳은_그림째로_넘어간다() {
    let Some(room) = Room::new("전환") else { return };
    let (back, face, mon, out) = (room.path("화면.mp4"), room.path("얼굴.mp4"), room.path("모니터2.mp4"), room.path("결과.mp4"));
    // 화면은 2초까지 하양, 그 뒤로 빨강이다. 앞 그림이 멈춘 채 섞이면 하양이 남고, 계속 흐르면 빨강이 섞인다. 둘째 모니터(1번)는 파랑, 얼굴은 초록.
    film(&["-f", "lavfi", "-i", "color=white:s=640x360:r=30:d=2[a];color=red:s=640x360:r=30:d=8[b];[a][b]concat=n=2:v=1:a=0"], "", &[], &back);
    for (color, to) in [("blue", &mon), ("0x00FF00", &face)] { plain(color, "640x360", 10.0, to); }
    let media: std::sync::Arc<dyn duocut_engine::soft::media::Media> = std::sync::Arc::new(Ff::find().unwrap());
    // 내보낸 영상의 장면마다 왼쪽·오른쪽 아래의 색을 윈도우 엔진이 그린 것과 견준다. 바뀌는 순간의 한두 장은 압축 때문에 섞여서 뺀다.
    let check = |what: &str, p: &Project, length: f64, skip: &[f64]| -> Vec<Vec<u8>> {
        export(what, p, &out);
        let shots = frames(&out, 32, 18);
        assert!((shots.len() as f64 / 30.0 - length).abs() < 0.07, "{what}: {}장", shots.len());
        let plan = duocut_engine::soft::plan::Plan::new(p, &*media, None).unwrap();
        let mut painter = duocut_engine::soft::paint::Painter::new(media.clone());
        for (i, f) in shots.iter().enumerate() {
            let t = i as f64 / 30.0;
            if skip.iter().any(|b| (b - t).abs() < 0.07) { continue; }
            let img = painter.frame(&plan, t + 1e-4).unwrap().0;
            for (x, y) in [(6, 4), (27, 15)] {
                let (got, want) = (&f[(y * 32 + x) * 3..][..3], img.at(x * 20 + 10, y * 20 + 10));
                if img.at(x * 20 - 40, y * 20 + 10) != img.at(x * 20 + 60, y * 20 + 10) { continue; }   // 밀려 가는 경계가 이 점 가까이를 지나는 장면은 줄인 그림에서 두 색이 섞인다(내보낸 영상의 경계는 또렷하다)
                assert!(got.iter().zip(&want[..3]).all(|(a, b)| a.abs_diff(*b) <= 24), "{what} {i}번째 장면({t:.2}초) ({x},{y}): 맥 {got:?} 공통 {:?}", &want[..3]);
            }
        }
        shots
    };
    let at = |shots: &[Vec<u8>], t: f64, x: usize| { let f = &shots[(t * 30.0).round() as usize]; [f[(9 * 32 + x) * 3], f[(9 * 32 + x) * 3 + 1], f[(9 * 32 + x) * 3 + 2]] };
    let near = |c: [u8; 3], want: [u8; 3]| c.iter().zip(&want).all(|(a, b)| a.abs_diff(*b) <= 30);
    let mut p = Project::new(&back, None, 10.0, 0.0);
    p.clips = Some(vec![Clip { cams: vec![Cam { screen: true, ..Cam::new(mon.clone(), 0.0, None) }], ..clip(&back, 0.0, 10.0) }]);
    (p.settings.remove_background, p.settings.layout_transition, p.settings.default_layout) = (false, 0.0, Layout::ScreenOnly);
    let scene = |main, how: Option<&str>| Scene { fade: Some(1.0), transition: how.map(Into::into), ..Scene::new("", Layout::ScreenOnly, main, None) };
    p.apply_scene(&scene(Some(1), None), 2.0, 4.0);            // 고르지 않으면 겹치기
    p.apply_scene(&scene(None, Some("dip")), 4.0, 6.0);
    p.apply_scene(&scene(Some(1), Some("cut")), 6.0, 8.0);
    p.apply_scene(&scene(None, Some("slide")), 8.0, 10.0);
    let shots = check("전환", &p, 10.0, &[2.0, 6.0]);
    // 빛의 양으로 반씩 섞으면 255는 188이 된다.
    assert!(near(at(&shots, 1.5, 8), [255, 255, 255]) && near(at(&shots, 3.5, 8), [0, 0, 255]), "넘어가기 전과 뒤: {:?} {:?}", at(&shots, 1.5, 8), at(&shots, 3.5, 8));
    assert!(near(at(&shots, 2.5, 8), [188, 0, 188]), "겹치기의 한가운데는 흐르고 있는 앞 그림(빨강)과 새 그림(파랑)의 사이다. 앞 그림이 멈췄으면 하양이 섞인다: {:?}", at(&shots, 2.5, 8));
    assert!(near(at(&shots, 4.5, 8), [0, 0, 0]) && near(at(&shots, 4.25, 8), [0, 0, 188]) && near(at(&shots, 4.75, 8), [188, 0, 0]), "검게: {:?} {:?} {:?}", at(&shots, 4.25, 8), at(&shots, 4.5, 8), at(&shots, 4.75, 8));
    assert!(near(at(&shots, 5.9, 8), [255, 0, 0]) && near(at(&shots, 6.1, 8), [0, 0, 255]) && near(at(&shots, 6.5, 8), [0, 0, 255]), "끊기는 섞이지 않는다: {:?} {:?}", at(&shots, 5.9, 8), at(&shots, 6.1, 8));
    assert!(near(at(&shots, 8.5, 8), [0, 0, 255]) && near(at(&shots, 8.5, 24), [255, 0, 0]) && near(at(&shots, 9.5, 8), [255, 0, 0]), "밀기: 절반 지났을 때 왼쪽은 밀려 나가는 앞 그림, 오른쪽은 들어오는 새 그림이다: {:?} {:?}", at(&shots, 8.5, 8), at(&shots, 8.5, 24));
    // 미리보기가 쓰는 길로 뽑은 한 장면도 같다.
    let c = shot(&room, &p, 2.5, Some(360.0)).at(160, 180);
    assert!(near([c[0], c[1], c[2]], [188, 0, 188]), "미리보기의 한가운데: {c:?}");
    // 앞 조각의 빠르기가 다르고 작은 얼굴이 있던 때: 앞 그림의 화면과 얼굴을 따로 이어 놓는다. 0~2초를 2배로 돌리면 결과의 1초에서 바뀌고, 시간은 짧은 조각(1초)의 절반까지다.
    let mut p = Project::new(&back, Some(&face), 10.0, 10.0);
    p.clips = Some(vec![Clip { face: Some(face.clone()), cams: vec![Cam { screen: true, ..Cam::new(mon.clone(), 0.0, None) }], ..clip(&back, 0.0, 10.0) }]);
    (p.settings.remove_background, p.settings.layout_transition) = (false, 0.0);
    p.apply_scene(&scene(Some(1), None), 2.0, 10.0);
    p.set_speed(0.0, 2.0, 2.0, false);
    let shots = check("전환과 빠르기", &p, 9.0, &[1.0]);
    let small = |t: f64| { let f = &shots[(t * 30.0).round() as usize]; [f[(15 * 32 + 27) * 3], f[(15 * 32 + 27) * 3 + 1], f[(15 * 32 + 27) * 3 + 2]] };
    assert!(near(at(&shots, 0.5, 8), [255, 255, 255]) && near(small(0.5), [0, 255, 0]) && near(at(&shots, 2.0, 8), [0, 0, 255]) && near(small(2.0), [0, 0, 255]), "넘어가기 전과 뒤");
    assert!(near(at(&shots, 1.25, 8), [188, 0, 188]) && near(small(1.25), [0, 188, 188]), "한가운데(1.25초): 앞 그림의 화면은 파일의 2.5초(빨강)까지 흘렀고 작은 얼굴(초록)도 함께 흐려진다: {:?} {:?}", at(&shots, 1.25, 8), small(1.25));
    // 모습을 고른 구간의 한가운데(5~8초를 2배)에서 빠르기만 바뀌면 거기서 또 검게 닫히지 않는다.
    let mut p = Project::new(&back, None, 10.0, 0.0);
    p.clips = Some(vec![Clip { cams: vec![Cam { screen: true, ..Cam::new(mon.clone(), 0.0, None) }], ..clip(&back, 0.0, 10.0) }]);
    (p.settings.remove_background, p.settings.layout_transition, p.settings.default_layout) = (false, 0.0, Layout::ScreenOnly);
    p.apply_scene(&scene(Some(1), Some("dip")), 2.0, 10.0);
    p.set_speed(5.0, 8.0, 2.0, false);
    let shots = check("한 구간 안의 빠르기", &p, 8.5, &[]);
    assert!(near(at(&shots, 2.5, 8), [0, 0, 0]) && [5.1, 5.4, 6.6, 6.9].iter().all(|&t| near(at(&shots, t, 8), [0, 0, 255])), "{:?} {:?}", at(&shots, 2.5, 8), at(&shots, 5.4, 8));
}

/// 속도를 바꾼 구간에서도 장면과 소리가 함께 가고, 목소리의 높낮이는 그대로이고, 그 뒤가 밀리지 않는다. 두 엔진이 같다.
#[test]
fn 빠르기를_바꿔도_소리와_장면이_함께_간다() {
    let Some(room) = Room::new("속도") else { return };
    let (src, face, out) = (room.path("번쩍.mp4"), room.path("얼굴.mp4"), room.path("결과.mp4"));
    // 2초마다 0.5초씩 하얗게 번쩍이면서 삐 소리가 난다. 얼굴 쪽은 같은 때에 빨갛다.
    film(&["-f", "lavfi", "-i", "color=black:s=640x360:r=30:d=16,drawbox=c=white:t=fill:enable='lt(mod(t,2),0.5)'", "-f", "lavfi", "-i", "aevalsrc='0.5*sin(2*PI*1000*t)*lt(mod(t,2),0.5)':s=48000:d=16"], "", &["-map", "0:v", "-map", "1:a", "-c:a", "aac", "-b:a", "192k"], &src);
    film(&["-f", "lavfi", "-i", "color=blue:s=640x360:r=30:d=16,drawbox=c=red:t=fill:enable='lt(mod(t,2),0.5)'"], "", &[], &face);
    let mut p = Project::new(&src, Some(&face), 16.0, 16.0);
    p.set_layout(12.0, 16.0, Layout::ScreenOnly, None);
    p.settings.remove_background = false;
    p.proposals.push(Proposal::manual(Kind::Cut, 0.0, 1.0));
    p.set_speed(3.0, 11.0, 2.0, false);
    p.set_speed(11.0, 13.0, 0.5, false);
    export("속도", &p, &out);
    let segs = p.segments();
    let want: Vec<f64> = [2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0].iter().map(|t| Project::out_time(&segs, *t)).collect();
    assert_eq!(want, [1.0, 2.5, 3.5, 4.5, 5.5, 8.0, 11.0]);
    let starts = |on: Vec<bool>, step: f64| -> Vec<f64> { (1..on.len()).filter(|&i| on[i] && !on[i - 1]).map(|i| i as f64 * step).collect() };
    let same = |what: &str, got: Vec<f64>, slack: f64| { assert_eq!(got.len(), want.len(), "{what}: {got:?}"); for (a, b) in got.iter().zip(&want) { assert!((a - b).abs() < slack, "{what}: {b}초 대신 {a:.3}초"); } };
    let shots = frames(&out, 32, 18);
    assert!((shots.len() as f64 / 30.0 - 13.0).abs() < 0.07, "{}장", shots.len());
    same("장면", starts(shots.iter().map(|f| f[0] > 128).collect(), 1.0 / 30.0), 0.04);
    // 얼굴은 오른쪽 아래에 있다. 화면이 하얄 때 얼굴은 빨갛다(초록이 없다).
    for (i, f) in shots.iter().enumerate().filter(|(i, _)| (*i as f64) < 7.0 * 30.0) { let c = &f[(15 * 32 + 27) * 3..][..3]; assert!(if f[0] > 128 { c[0] > 150 && c[2] < 100 } else { c[2] > 150 && c[0] < 100 } , "{i}번째 장면: {c:?}, 화면 {}", f[0]); }
    let o = Command::new("ffmpeg").args(["-v", "error", "-i", &out, "-ac", "1", "-ar", "48000", "-f", "f32le", "-"]).output().unwrap().stdout;
    let mac: Vec<f32> = o.chunks_exact(4).map(|x| f32::from_le_bytes(x.try_into().unwrap())).collect();
    let media: std::sync::Arc<dyn duocut_engine::soft::media::Media> = std::sync::Arc::new(Ff::find().unwrap());
    let plan = duocut_engine::soft::plan::Plan::new(&p, &*media, None).unwrap();
    assert!((plan.length - 13.0).abs() < 1e-6);
    let soft: Vec<f32> = duocut_engine::soft::mix::Mixer::new(media, &plan).read(0, 48000 * 13).chunks_exact(2).map(|f| f[0]).collect();
    for (name, x) in [("맥", &mac), ("공통", &soft)] {
        let loud: Vec<bool> = x.chunks(480).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt() > 0.12).collect();
        same(name, starts(loud, 0.01), 0.05);
        for t in [1.1, 2.55, 4.55, 8.2, 11.1] { let c = &x[(t * 48000.0) as usize..][..7200]; let n = c.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count(); assert!((147..=153).contains(&n), "{name} {t}초: 높낮이가 바뀌었다 {n}"); }
    }
    // 소리를 끈 구간은 조용하고, 그 뒤의 소리는 그대로다.
    p.set_speed(3.0, 11.0, 4.0, true);
    export("소리 끔", &p, &out);
    let o = Command::new("ffmpeg").args(["-v", "error", "-i", &out, "-ac", "1", "-ar", "48000", "-f", "f32le", "-"]).output().unwrap().stdout;
    let x: Vec<f32> = o.chunks_exact(4).map(|x| f32::from_le_bytes(x.try_into().unwrap())).collect();
    let top = |a: f64, b: f64| x[(a * 48000.0) as usize..(b * 48000.0) as usize].iter().fold(0f32, |m, v| m.max(v.abs()));
    assert!((x.len() as f64 / 48000.0 - 11.0).abs() < 0.07 && top(2.05, 3.95) < 0.01 && top(1.1, 1.4) > 0.4 && top(6.1, 6.8) > 0.4, "{} {} {} {}", x.len(), top(2.05, 3.95), top(1.1, 1.4), top(6.1, 6.8));
}
