//! 앱 안에서 촬영하기. 가짜 장치(DUOCUT_CAPTURE=fake)만 쓴다: 진짜 카메라·마이크·화면을 건드리지 않아서 맥이 허락을 묻지 않는다.
use super::*;
use crate::capture;
use duocut_engine::{Device, Engine, ScreenPick, Setup};

/// 촬영은 프로그램에 하나뿐이라 시험을 차례로 돌린다.
fn fake(name: &str) -> (std::sync::MutexGuard<'static, ()>, Arc<Core>, Dir) {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let turn = ONE.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("DUOCUT_CAPTURE", "fake");
    let (c, d) = core(name);
    (turn, c, d)
}
fn setup() -> Setup {
    Setup { screen: Some(ScreenPick { id: "screen:fake".into(), fps: 30, cursor: true }), cameras: vec![Device { id: "fake-cam-1".into(), name: "앞".into() }, Device { id: "fake-cam-2".into(), name: " 옆 ".into() }], mic: Some("fake-mic".into()), system_audio: false, height: None }
}
fn names(files: &[String]) -> Vec<String> { files.iter().map(|f| file_name(f)).collect() }

#[test]
fn 찍고_나면_화면과_얼굴과_카메라가_한_편집으로_열린다() {
    let (_turn, c, dir) = fake("capture");
    let s = capture::sources(&c).unwrap();
    assert_eq!((s["sources"]["screens"][0]["id"].as_str(), s["sources"]["cameras"].as_array().unwrap().len(), s["sources"]["mics"].as_array().unwrap().len(), s["last"].is_null()), (Some("screen:fake"), 2, 1, true));
    assert!(capture::start(&c).unwrap_err().contains("열려 있지 않습니다"));
    let o = capture::open(&c, setup()).unwrap();
    assert_eq!((o["live"].as_array().unwrap().len(), o["problems"].as_array().unwrap().len()), (3, 0));
    let seen = wait("미리보기", || c.engine.capture_frame("fake-cam-2", 0)).0;
    // 카메라의 이름만 바꾸면 장치를 다시 열지 않는다(장면 번호가 이어진다). 바꾼 이름은 편집에 붙는 카메라의 이름이 된다.
    let mut named = setup();
    named.cameras[1].name = "천장".into();
    assert_eq!(capture::open(&c, named).unwrap(), o);
    assert!(wait("이어지는 미리보기", || c.engine.capture_frame("fake-cam-2", seen)).0 > seen);
    capture::open(&c, setup()).unwrap();
    // 나레이션을 녹음하는 동안에는 시작하지 않는다.
    *lock(&c.taking) = Some((dir.join("rec.wav"), String::new()));
    assert!(capture::start(&c).unwrap_err().contains("나레이션을 녹음하고"));
    *lock(&c.taking) = None;
    let files = capture::start(&c).unwrap();
    // 이름은 녹화 폴더의 약속대로다: "2026-01-02 03-04-05 화면.mov"
    let n = names(&files);
    assert!(files.iter().all(|f| f.starts_with(&*dir.join("recordings").to_string_lossy())) && n[0].ends_with(" 화면.mov") && n[1].ends_with(" 얼굴.mov") && n[2].ends_with(" 카메라2.mov") && n.iter().all(|x| x.len() > 20 && x[..19] == n[0][..19] && x.as_bytes()[4] == b'-' && x.as_bytes()[10] == b' '), "{n:?}");
    assert!(capture::start(&c).unwrap_err().contains("이미 촬영하고") && capture::open(&c, setup()).unwrap_err().contains("구성을 바꿀 수 없습니다"));
    std::thread::sleep(Duration::from_millis(3000));
    let st = capture::state(&c);
    assert!(st["recording"] == true && st["seconds"].as_f64().unwrap() > 2.9 && st["stopped"].is_null(), "{st}");
    let r = capture::stop(&c).unwrap();
    assert!(r["opened"] == true && r["notes"].as_array().unwrap().is_empty() && r["files"] == json!(files), "{r}");
    assert!(capture::stop(&c).unwrap_err().contains("촬영하고 있지 않습니다"));
    // 화면이 중심 영상, 첫 카메라가 얼굴, 둘째 카메라가 1번 카메라다. 싱크는 파일이 시작한 시각의 차이 그대로다(둘째 카메라는 0.5초 늦게 시작한다).
    let p = c.project().unwrap();
    assert_eq!((p.screen_path.as_str(), p.face_path.as_deref()), (files[0].as_str(), Some(files[1].as_str())));
    let k = &p.track()[0];
    assert_eq!((k.cams.len(), k.cams[0].path.as_str(), k.cams[0].name.as_deref()), (1, files[2].as_str(), Some("옆")));
    assert!(p.sync_offset().abs() <= 0.04 && (k.cams[0].offset + 0.5).abs() <= 0.05, "{} {}", p.sync_offset(), k.cams[0].offset);
    assert!((p.duration - 3.0).abs() < 0.3 && c.probe(&files[0]).unwrap().audio == 1, "{}", p.duration);
    // 한꺼번에 다듬어도 정확히 아는 싱크를 소리로 다시 맞추지 않는다.
    assert!(p.proposals.iter().any(|q| q.kind == duocut_core::Kind::Sync && q.origin == "manual"));
    // 녹화 목록에는 하나로 보인다.
    let list = c.scan();
    let key = |v: &Value| key_of(v.as_str().unwrap_or(""));   // 폴더에서 읽은 이름은 한글이 풀려 있다
    assert_eq!((list.len(), key(&list[0]["screen"]), key(&list[0]["face"]), &list[0]["cameras"]), (1, key_of(&files[0]), key_of(&files[1]), &json!(1)), "{list:?}");
    // 촬영하는 동안에는 나레이션을 녹음하지 않는다(진짜 마이크에는 닿지 않는다).
    capture::start(&c).unwrap();
    assert!(crate::voices::record(&c).unwrap_err().contains("촬영하고 있습니다"));
    // 닫으면 찍던 파일을 마무리한다.
    std::thread::sleep(Duration::from_millis(600));
    capture::close(&c);
    assert!(!c.engine.capture_state().recording && c.scan().len() == 2 && c.scan().iter().all(|r| c.probe(r["screen"].as_str().unwrap()).is_ok_and(|x| x.duration > 0.3)));

    // 다른 컴퓨터처럼, 찍은 결과를 모르는 채로 녹화 목록에서 열면 카메라를 찾아 붙이고 싱크는 소리로 맞춘다.
    let rec = dir.join("recordings");
    let (c2, _d2) = build("capture-again", |c| lock(&c.prefs).recordings = Some(rec.clone()));
    let said = ok(&c2, "open_recording", json!({ "screen": files[0] }));
    let p = c2.project().unwrap();
    assert_eq!((p.face_path.as_deref().map(key_of), p.track()[0].cams.len(), key_of(&p.track()[0].cams[0].path)), (Some(key_of(&files[1])), 1, key_of(&files[2])), "{said}");
    eprintln!("소리로 맞춘 카메라 싱크: {} / {said}", p.track()[0].cams[0].offset);
    let off = p.track()[0].cams[0].offset;
    assert!((off + 0.5).abs() < 0.06 || off == 0.0 && said.contains("맞추지 못해"), "{off} {said}");
}

#[test]
fn 구성을_저장하고_없는_장치는_빼고_연다() {
    let (_turn, c, dir) = fake("capture-setups");
    assert!(capture::save(&c, "  ", setup()).unwrap_err().contains("이름"));
    let mut wide = setup();
    (wide.screen.as_mut().unwrap().fps, wide.height, wide.system_audio) = (60, Some(1080), true);
    capture::save(&c, " 책상 ", setup()).unwrap();
    capture::save(&c, "강의", wide.clone()).unwrap();
    let all = capture::save(&c, "책상", wide.clone()).unwrap();   // 같은 이름은 바꾼다
    let mut tidy = wide.clone();
    tidy.cameras[1].name = "옆".into();
    assert_eq!(all, [capture::Saved { name: "책상".into(), setup: tidy.clone() }, capture::Saved { name: "강의".into(), setup: tidy.clone() }]);
    // 껐다 켜도 남아 있다.
    let again = Core::new(dir.join("data"), Box::new(|_, _| {}));
    assert_eq!(serde_json::from_value::<Vec<capture::Saved>>(capture::sources(&again).unwrap()["setups"].clone()).unwrap(), all);
    assert_eq!(capture::delete(&c, "책상").unwrap().len(), 1);
    // 저장한 구성의 카메라와 마이크를 뽑았으면, 그것을 알리고 나머지로 연다.
    let mut gone = tidy.clone();
    (gone.cameras[0].id, gone.mic, gone.system_audio) = ("뽑은 카메라".into(), Some("뽑은 마이크".into()), false);
    let o = capture::open(&c, gone.clone()).unwrap();
    assert_eq!(o["live"], json!(["screen:fake", "fake-cam-2"]));
    assert_eq!(o["problems"].as_array().unwrap().iter().map(|p| (p["id"].as_str().unwrap(), p["why"].as_str().unwrap())).collect::<Vec<_>>(), [("뽑은 카메라", "missing"), ("뽑은 마이크", "missing")]);
    assert_eq!(serde_json::from_value::<Setup>(capture::sources(&c).unwrap()["last"].clone()).unwrap(), gone, "마지막으로 쓴 구성");
    // 남은 카메라가 얼굴이 된다. 빈 자리가 2GB보다 적으면 시작하지 않고, 찍다가 모자라면 스스로 멈추고 저장한다.
    lock(&c.capture).free = Some(1 << 30);
    let e = capture::start(&c).unwrap_err();
    assert!(e.contains("1.0GB") && e.contains("2GB"), "{e}");
    lock(&c.capture).free = Some(10 << 30);
    let files = capture::start(&c).unwrap();
    assert!(names(&files)[1].ends_with(" 얼굴.mov") && files.len() == 2);
    std::thread::sleep(Duration::from_millis(900));
    lock(&c.capture).free = Some(100 << 20);
    let r = wait("스스로 멈추기", || Some(capture::state(&c)["stopped"].take()).filter(|s| !s.is_null()));
    assert!(r["why"].as_str().unwrap().contains("빈 자리") && r["opened"] == true && r["files"] == json!(files), "{r}");
    assert!(capture::state(&c)["stopped"].is_null() && !c.engine.capture_state().recording);
    let p = c.project().unwrap();
    assert!(p.screen_path == files[0] && p.face_path.as_deref() == Some(files[1].as_str()) && (p.sync_offset() + 0.5).abs() <= 0.05 && p.track()[0].cams.is_empty(), "{}", p.sync_offset());
    // 화면 없이 찍으면 첫 카메라가 중심 영상("화면")이고 나머지는 카메라다.
    lock(&c.capture).free = None;
    capture::open(&c, Setup { screen: None, ..setup() }).unwrap();
    wait("미리보기", || c.engine.capture_frame("fake-cam-1", 0));
    let files = capture::start(&c).unwrap();
    assert!(names(&files)[0].ends_with(" 화면.mov") && names(&files)[1].ends_with(" 카메라2.mov"), "{files:?}");
    std::thread::sleep(Duration::from_millis(900));
    capture::stop(&c).unwrap();
    let p = c.project().unwrap();
    assert!(p.screen_path == files[0] && p.face_path.is_none() && p.track()[0].cams.len() == 1 && (p.track()[0].cams[0].offset + 0.5).abs() <= 0.05);
    capture::quit(&c);
    // 카메라는 아홉 대까지다(편집에서 영상 하나에 붙일 수 있는 수).
    assert!(capture::open(&c, Setup { cameras: (0..10).map(|i| Device { id: format!("c{i}"), name: String::new() }).collect(), ..Setup::default() }).unwrap_err().contains("9대까지"));
}

/// 촬영은 사람만 한다. AI와 메신저가 쓰는 도구에는 시작·멈춤·미리보기가 없다(카메라와 화면을 남이 볼 수 없게).
#[test]
fn 도구_목록에는_촬영이_없다() {
    let (c, _dir) = core("capture-tools");
    for t in list() { assert!(!["capture", "preview", "webcam", "screen_record"].iter().any(|w| t.name.contains(w)), "{}", t.name); }
    for n in ["capture_start", "capture_stop", "capture_open", "capture_frame", "capture_state", "capture_sources"] { assert!(run(&c, Who::Ai, n, &json!({})).is_err() && run(&c, Who::Outside, n, &json!({})).is_err() && run(&c, Who::User, n, &json!({})).is_err(), "{n}"); }
    // 다른 말로 쓰면 파일 이름을 영어로 짓는다. 얼굴과 카메라 번호가 녹화 목록의 약속과 맞는다.
    let live: Vec<String> = ["screen:1", "a", "b", "c"].map(String::from).to_vec();
    assert_eq!(capture::names("2026-01-02 03-04-05", &live), ["2026-01-02 03-04-05 화면.mov", "2026-01-02 03-04-05 얼굴.mov", "2026-01-02 03-04-05 카메라2.mov", "2026-01-02 03-04-05 카메라3.mov"]);
    assert_eq!(capture::names("t", &live[1..]), ["t 화면.mov", "t 카메라2.mov", "t 카메라3.mov"]);
}
