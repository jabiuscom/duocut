//! 앱 안에서 촬영하기. 가짜 장치(DUOCUT_CAPTURE=fake)만 쓴다: 진짜 카메라·마이크·화면을 건드리지 않아서 맥이 허락을 묻지 않는다.
//! 쓰기와 미리보기는 진짜와 같은 길을 지난다. 3초쯤 찍으므로 느려서 따로 둔다.
#![cfg(target_os = "macos")]
use duocut_engine::{Device, Engine, Native, ScreenPick, Setup};
use std::{sync::Mutex, time::Duration};

/// 촬영은 프로그램에 하나뿐이라 시험을 차례로 돌린다. 임시 폴더와, 끝나면 지울 파일 이름들을 준다.
fn room(name: &str) -> (std::sync::MutexGuard<'static, ()>, String) {
    static ONE: Mutex<()> = Mutex::new(());
    let turn = ONE.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("DUOCUT_CAPTURE", "fake");
    let dir = std::env::temp_dir().join(format!("duocut-capture-{}-{name}", std::process::id())).to_string_lossy().to_string();
    std::fs::create_dir_all(&dir).unwrap();
    (turn, dir)
}
fn clear(dir: &str, files: &[String]) { for f in files { let _ = std::fs::remove_file(f); } let _ = std::fs::remove_dir(dir); }
fn setup(screen: bool, system: bool) -> Setup {
    Setup { screens: screen.then(|| ScreenPick { id: "screen:fake".into(), fps: 30, cursor: true }).into_iter().collect(), cameras: vec![Device { id: "fake-cam-1".into(), name: "앞".into() }, Device { id: "fake-cam-2".into(), name: "옆".into() }], mic: Some("fake-mic".into()), system_audio: system, ..Setup::default() }
}
/// 장치마다 새 장면이 올 때까지 기다린다.
fn frames(ids: &[String]) {
    for id in ids {
        let first = (0..100).find_map(|_| Native.capture_frame(id, 0).or_else(|| { std::thread::sleep(Duration::from_millis(30)); None })).unwrap_or_else(|| panic!("{id}: 장면이 오지 않는다"));
        assert!(first.1.starts_with(&[0xff, 0xd8]) && first.1.len() > 500, "{id}: JPEG가 아니다");
        let next = (0..100).find_map(|_| Native.capture_frame(id, first.0).or_else(|| { std::thread::sleep(Duration::from_millis(30)); None })).unwrap_or_else(|| panic!("{id}: 다음 장면이 오지 않는다"));
        assert!(next.0 > first.0);
        let i = image::load_from_memory(&next.1).unwrap();
        assert!(i.height() <= 360 && i.width() >= 320, "{id}: {}x{}", i.width(), i.height());
    }
}

#[test]
fn 가짜_장치로_찍으면_파일마다_따로_쓰고_늦은_만큼을_안다() {
    let (_turn, dir) = room("all");
    let s = Native.capture_sources().unwrap();
    assert_eq!((s.screens.len(), s.cameras.len(), s.mics.len()), (2, 2, 1));
    let mut made = vec![];
    for system in [true, false] {
        let files: Vec<String> = ["화면", "얼굴", "카메라2"].iter().map(|n| format!("{dir}/{system} {n}.mov")).collect();
        let o = Native.capture_open(&setup(true, system)).unwrap();
        assert_eq!((o.problems.len(), o.live.as_slice()), (0, ["screen:fake".to_string(), "fake-cam-1".into(), "fake-cam-2".into()].as_slice()));
        frames(&o.live);
        assert!(!Native.capture_state().recording);
        Native.capture_start(&files).unwrap();
        let e = Native.capture_start(&files).unwrap_err();
        assert!(e.contains("이미 촬영하고"), "{e}");
        let e = Native.capture_open(&setup(true, system)).unwrap_err();
        assert!(e.contains("구성을 바꿀 수 없습니다"), "{e}");
        std::thread::sleep(Duration::from_millis(1500));
        let st = Native.capture_state();
        assert!(st.recording && st.seconds > 1.4 && st.seconds < 2.0 && st.level > 0.2 && st.error.is_empty(), "{st:?}");
        std::thread::sleep(Duration::from_millis(1500));
        let t = Native.capture_stop().unwrap();
        let e = Native.capture_stop().unwrap_err();
        assert!(e.contains("촬영하고 있지 않습니다"), "{e}");
        assert!(!Native.capture_state().recording && t.notes.is_empty() && (t.seconds - 3.0).abs() < 0.2, "{t:?}");
        let (screen, cams) = (t.screen.unwrap(), t.cameras);
        assert_eq!((screen.path.as_str(), screen.start, cams.len(), cams[0].path.as_str(), cams[1].path.as_str()), (files[0].as_str(), 0.0, 2, files[1].as_str(), files[2].as_str()));
        // 첫 카메라는 화면과 한 장 안으로 함께 시작하고, 둘째 카메라는 일부러 0.5초 늦게 시작한다.
        assert!(cams[0].start.abs() <= 0.04 && (cams[1].start - 0.5).abs() <= 0.05, "{cams:?}");
        let (a, b, c) = (Native.probe(&files[0]).unwrap(), Native.probe(&files[1]).unwrap(), Native.probe(&files[2]).unwrap());
        assert!((a.duration - 3.0).abs() < 0.3 && (b.duration - 3.0).abs() < 0.3, "{a:?} {b:?}");
        // 늦게 시작한 파일은 정말 그만큼 짧다.
        assert!((a.duration - c.duration - cams[1].start).abs() < 0.1, "{a:?} {c:?} {}", cams[1].start);
        assert_eq!(((a.width, a.height), (b.width, b.height), a.audio, b.audio, c.audio), ((1280.0, 720.0), (640.0, 360.0), if system { 2 } else { 1 }, 1, 1));
        // 마이크 소리가 화면 파일과 카메라 파일에 다 들어 있다.
        for f in &files[..2] { let db = Native.envelopes(f).unwrap(); assert!(db[0].len() > 80 && db[0][20..80].iter().all(|x| *x > -45.0) && db[0][20..80].iter().filter(|x| **x > -20.0).count() > 10, "{f}: {:?}", &db[0][..30]); }
        // 미리보기는 찍은 뒤에도 이어지고, 닫으면 그친다.
        frames(&o.live[..1]);
        Native.capture_close();
        assert!(Native.capture_frame("screen:fake", 0).is_none());
        made.extend(files);
    }
    clear(&dir, &made);
}

#[test]
fn 화면_없이_찍으면_첫_카메라가_중심_영상이다() {
    let (_turn, dir) = room("cams");
    let files: Vec<String> = ["화면", "카메라2"].iter().map(|n| format!("{dir}/{n}.mov")).collect();
    let o = Native.capture_open(&setup(false, true)).unwrap();
    assert_eq!(o.live, ["fake-cam-1", "fake-cam-2"]);
    assert!(Native.capture_start(&files[..1]).unwrap_err().contains("파일의 수"));
    Native.capture_start(&files).unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    let t = Native.capture_stop().unwrap();
    assert!((t.cameras[0].start - 0.5).abs() <= 0.05 && t.screen.as_ref().unwrap().path == files[0], "{t:?}");
    assert_eq!((Native.probe(&files[0]).unwrap().audio, Native.probe(&files[1]).unwrap().audio), (2, 1));
    // 같은 이름의 파일이 있으면 덮어쓰지 않는다.
    assert!(Native.capture_start(&files).unwrap_err().contains("이미 있습니다"));
    Native.capture_close();
    clear(&dir, &files);
}

#[test]
fn 없는_장치는_빼고_열고_열지_않았으면_우리말로_알린다() {
    let (_turn, dir) = room("none");
    Native.capture_close();
    assert!(Native.capture_start(&[format!("{dir}/a.mov")]).unwrap_err().contains("열려 있지 않습니다"));
    assert!(Native.capture_stop().unwrap_err().contains("촬영하고 있지 않습니다"));
    let mut s = setup(true, false);
    (s.cameras[0].id, s.mic) = ("뽑은 카메라".into(), Some("뽑은 마이크".into()));
    let o = Native.capture_open(&s).unwrap();
    assert_eq!(o.live, ["screen:fake", "fake-cam-2"]);
    assert_eq!(o.problems.iter().map(|p| (p.id.as_str(), p.kind.as_str(), p.why.as_str())).collect::<Vec<_>>(), [("뽑은 카메라", "camera", "missing"), ("뽑은 마이크", "mic", "missing")]);
    // 아무것도 고르지 않았으면 찍을 것이 없다.
    Native.capture_open(&Setup::default()).unwrap();
    assert!(Native.capture_start(&[]).unwrap_err().contains("촬영할 화면이나 카메라가 없습니다"));
    Native.capture_close();
    clear(&dir, &[]);
}

#[test]
fn 화면_둘과_카메라_둘을_찍으면_파일_넷을_쓰고_컴퓨터_소리는_첫_화면에만_든다() {
    let (_turn, dir) = room("screens");
    let files: Vec<String> = ["화면", "화면2", "얼굴", "카메라2"].iter().map(|n| format!("{dir}/{n}.mov")).collect();
    let mut s = setup(true, true);
    // 같은 화면을 두 번 고르거나 없는 화면을 골라도 나머지는 열린다.
    s.screens.extend([ScreenPick { id: "screen:fake-2".into(), fps: 60, cursor: false }, ScreenPick { id: "screen:fake".into(), fps: 30, cursor: true }, ScreenPick { id: "screen:뽑은 모니터".into(), fps: 30, cursor: true }]);
    let o = Native.capture_open(&s).unwrap();
    assert_eq!(o.live, ["screen:fake", "screen:fake-2", "fake-cam-1", "fake-cam-2"]);
    assert_eq!(o.problems.iter().map(|p| (p.id.as_str(), p.kind.as_str(), p.why.as_str())).collect::<Vec<_>>(), [("screen:뽑은 모니터", "screen", "missing")]);
    frames(&o.live[1..2]);
    assert!(Native.capture_start(&files[..3]).unwrap_err().contains("파일의 수"));
    Native.capture_start(&files).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    let st = Native.capture_state();
    assert!(st.recording && st.error.is_empty() && st.drops.values().sum::<u64>() == st.dropped, "{st:?}");
    let t = Native.capture_stop().unwrap();
    assert!(t.notes.is_empty() && (t.seconds - 1.5).abs() < 0.2, "{t:?}");
    // 차례는 화면들, 카메라들이다. 둘째 화면과 첫 카메라는 한 장 안으로 함께 시작하고, 둘째 카메라만 0.5초 늦다.
    let (main, rest) = (t.screen.unwrap(), t.cameras);
    assert_eq!((main.id.as_str(), main.path.as_str(), main.start), ("screen:fake", files[0].as_str(), 0.0));
    assert_eq!(rest.iter().map(|k| (k.id.as_str(), k.path.as_str())).collect::<Vec<_>>(), [("screen:fake-2", files[1].as_str()), ("fake-cam-1", files[2].as_str()), ("fake-cam-2", files[3].as_str())]);
    assert!(rest[0].start.abs() <= 0.04 && rest[1].start.abs() <= 0.04 && (rest[2].start - 0.5).abs() <= 0.05, "{rest:?}");
    let p: Vec<_> = files.iter().map(|f| Native.probe(f).unwrap()).collect();
    assert_eq!(p.iter().map(|x| ((x.width, x.height), x.audio)).collect::<Vec<_>>(), [((1280.0, 720.0), 2), ((960.0, 540.0), 1), ((640.0, 360.0), 1), ((640.0, 360.0), 1)], "컴퓨터 소리는 첫 화면 파일에만");
    assert!((p[0].duration - 1.5).abs() < 0.3 && (p[1].duration - p[0].duration).abs() < 0.1 && (p[0].duration - p[3].duration - rest[2].start).abs() < 0.1, "{p:?}");
    Native.capture_close();
    // 0.11.0이 저장한 구성(화면 하나를 screen으로 적었다)도 읽는다. 새 구성은 screens로 적는다.
    let old: Setup = serde_json::from_str(r#"{"screen":{"id":"screen:fake","fps":60,"cursor":false},"cameras":[{"id":"fake-cam-1","name":"앞"}],"mic":"fake-mic","system_audio":true,"height":1080}"#).unwrap();
    assert_eq!((old.screens.as_slice(), old.cameras.len(), old.height, old.scenes.len(), old.outputs.len()), ([ScreenPick { id: "screen:fake".into(), fps: 60, cursor: false }].as_slice(), 1, Some(1080), 0, 0));
    let v = serde_json::to_value(&old).unwrap();
    assert!(v.get("screen").is_none() && v.get("scenes").is_none() && v.get("outputs").is_none() && serde_json::from_value::<Setup>(v).unwrap() == old);
    clear(&dir, &files);
}
