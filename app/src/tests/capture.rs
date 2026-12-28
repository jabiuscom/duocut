//! 앱 안에서 촬영하기. 가짜 장치(DUOCUT_CAPTURE=fake)만 쓴다: 진짜 카메라·마이크·화면을 건드리지 않아서 맥이 허락을 묻지 않는다.
use super::*;
use crate::capture;
use duocut_core::{Layout, Project, Scene, Window};
use duocut_engine::{Device, Engine, Output, ScreenPick, Setup};
use unicode_normalization::UnicodeNormalization;

/// 촬영은 프로그램에 하나뿐이라 시험을 차례로 돌린다.
fn fake(name: &str) -> (std::sync::MutexGuard<'static, ()>, Arc<Core>, Dir) {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let turn = ONE.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("DUOCUT_CAPTURE", "fake");
    let (c, d) = core(name);
    (turn, c, d)
}
fn setup() -> Setup {
    Setup { screens: vec![ScreenPick { id: "screen:fake".into(), fps: 30, cursor: true }], cameras: vec![Device { id: "fake-cam-1".into(), name: "앞".into() }, Device { id: "fake-cam-2".into(), name: " 옆 ".into() }], mic: Some("fake-mic".into()), ..Setup::default() }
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
    (wide.screens[0].fps, wide.height, wide.system_audio) = (60, Some(1080), true);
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
    capture::open(&c, Setup { screens: vec![], ..setup() }).unwrap();
    wait("미리보기", || c.engine.capture_frame("fake-cam-1", 0));
    let files = capture::start(&c).unwrap();
    assert!(names(&files)[0].ends_with(" 화면.mov") && names(&files)[1].ends_with(" 카메라2.mov"), "{files:?}");
    std::thread::sleep(Duration::from_millis(900));
    capture::stop(&c).unwrap();
    let p = c.project().unwrap();
    assert!(p.screen_path == files[0] && p.face_path.is_none() && p.track()[0].cams.len() == 1 && (p.track()[0].cams[0].offset + 0.5).abs() <= 0.05);
    capture::quit(&c);
    // 카메라는 아홉 대까지다(편집에서 영상 하나에 붙일 수 있는 수).
    let many = |n: usize| (0..n).map(|i| Device { id: format!("c{i}"), name: String::new() }).collect::<Vec<_>>();
    assert!(capture::open(&c, Setup { cameras: many(10), ..Setup::default() }).unwrap_err().contains("9대까지"));
    // 화면은 넷까지, 화면이 있으면 화면과 카메라를 합쳐 열 개까지다(중심 영상과 아홉 개).
    let screens = |n: usize| (0..n).map(|i| ScreenPick { id: format!("screen:{i}"), ..ScreenPick::default() }).collect::<Vec<_>>();
    assert!(capture::open(&c, Setup { screens: screens(5), ..Setup::default() }).unwrap_err().contains("4개까지"));
    assert!(capture::open(&c, Setup { screens: screens(2), cameras: many(9), ..Setup::default() }).unwrap_err().contains("10개까지"));
    assert!(capture::open(&c, Setup { screens: screens(1), cameras: many(9), ..Setup::default() }).is_ok());
    capture::quit(&c);
}

/// 촬영은 사람만 한다. AI와 메신저가 쓰는 도구에는 시작·멈춤·미리보기가 없다(카메라와 화면을 남이 볼 수 없게).
#[test]
fn 도구_목록에는_촬영이_없다() {
    let (c, _dir) = core("capture-tools");
    for t in list() { assert!(!["capture", "preview", "webcam", "screen_record"].iter().any(|w| t.name.contains(w)), "{}", t.name); }
    for n in ["capture_start", "capture_stop", "capture_open", "capture_frame", "capture_state", "capture_sources", "capture_scene", "capture_default_scenes", "capture_close", "capture_save_setup"] { assert!(run(&c, Who::Ai, n, &json!({})).is_err() && run(&c, Who::Outside, n, &json!({})).is_err() && run(&c, Who::User, n, &json!({})).is_err(), "{n}"); }
    // 다른 말로 쓰면 파일 이름을 영어로 짓는다. 얼굴과 카메라 번호가 녹화 목록의 약속과 맞는다.
    let live: Vec<String> = ["screen:1", "a", "b", "c"].map(String::from).to_vec();
    assert_eq!(capture::names("2026-01-02 03-04-05", &live), ["2026-01-02 03-04-05 화면.mov", "2026-01-02 03-04-05 얼굴.mov", "2026-01-02 03-04-05 카메라2.mov", "2026-01-02 03-04-05 카메라3.mov"]);
    assert_eq!(capture::names("t", &live[1..]), ["t 화면.mov", "t 카메라2.mov", "t 카메라3.mov"]);
    // 화면이 여럿이면 둘째부터 "화면2"다. 편집에서의 번호는 얼굴이 0, 다른 화면들이 먼저, 나머지 카메라가 그 뒤다.
    let two: Vec<String> = ["screen:1", "screen:2", "screen:3", "a", "b"].map(String::from).to_vec();
    assert_eq!(capture::names("t", &two), ["t 화면.mov", "t 화면2.mov", "t 화면3.mov", "t 얼굴.mov", "t 카메라2.mov"]);
    assert_eq!((capture::slots(&two), capture::slots(&two[..2]), capture::slots(&two[3..]), capture::slots(&[])), (vec![None, Some(1), Some(2), Some(0), Some(3)], vec![None, Some(1)], vec![None, Some(1)], vec![]));
}

/// 화면 둘과 카메라 둘, 장면, 다 찍은 뒤 만들어 둘 영상 셋(하나는 없는 장면을 골라 안 된다).
fn stage() -> Setup {
    let mut s = setup();
    s.screens.push(ScreenPick { id: "screen:fake-2".into(), fps: 30, cursor: true });
    let out = |name: &str, shape: &str, scene: Option<&str>| Output { name: name.into(), shape: shape.into(), quality: None, scene: scene.map(Into::into) };
    s.outputs = vec![out("바꾼 대로", "original", None), out("없는 장면", "wide", Some("nope")), out(" 옆/크게 ", "square", Some("auto8"))];
    s
}

#[test]
fn 장면을_바꾸며_찍으면_그_시각의_화면_구성이_되고_영상도_만들어_둔다() {
    let (_turn, c, dir) = fake("capture-scenes");
    // 소스 번호와 기본 장면은 편집과 같은 규칙이다: 첫 화면이 영상 자신, 첫 카메라가 얼굴(0), 둘째 화면이 1, 둘째 카메라가 2.
    let plan = capture::plan(&stage());
    assert_eq!(plan["sources"].as_array().unwrap().iter().map(|x| (x["id"].as_str().unwrap(), x["number"].as_u64(), x["label"].as_str().unwrap(), x["screen"].as_bool().unwrap())).collect::<Vec<_>>(),
        [("screen:fake", None, "화면 1", true), ("screen:fake-2", Some(1), "화면 2", true), ("fake-cam-1", Some(0), "앞", false), ("fake-cam-2", Some(2), "옆", false)]);
    let auto: Vec<(String, String)> = plan["scenes"].as_array().unwrap().iter().map(|x| (x["id"].as_str().unwrap().into(), x["name"].as_str().unwrap().into())).collect();
    assert_eq!(auto.iter().map(|x| (x.0.as_str(), x.1.as_str())).collect::<Vec<_>>(), [("auto1", "화면 1 + 카메라 1"), ("auto2", "화면 1"), ("auto3", "화면 2"), ("auto4", "화면 1 + 옆"), ("auto5", "화면 2 + 카메라 1"), ("auto6", "화면 2 + 옆"), ("auto7", "카메라 1 크게"), ("auto8", "옆 크게")]);
    assert!(capture::plan(&Setup::default())["scenes"].as_array().unwrap().is_empty() && capture::plan(&Setup { cameras: setup().cameras[..1].to_vec(), ..Setup::default() })["scenes"].as_array().unwrap().is_empty());
    assert!(capture::scene(&c, "auto1").unwrap_err().contains("열려 있지 않습니다"));
    let o = capture::open(&c, stage()).unwrap();
    assert_eq!(o["live"], json!(["screen:fake", "screen:fake-2", "fake-cam-1", "fake-cam-2"]));
    let seen = wait("미리보기", || c.engine.capture_frame("screen:fake-2", 0)).0;
    // 장면과 만들어 둘 영상만 바꾸면 장치를 다시 열지 않는다. 다듬은 이름이 남는다.
    let mut again = stage();
    again.outputs.pop();
    assert_eq!(capture::open(&c, again).unwrap(), o);
    assert!(wait("이어지는 미리보기", || c.engine.capture_frame("screen:fake-2", seen)).0 > seen);
    capture::open(&c, stage()).unwrap();
    let last: Setup = serde_json::from_value(capture::sources(&c).unwrap()["last"].clone()).unwrap();
    assert_eq!((last.outputs.len(), last.outputs[2].name.as_str(), last.scenes.len()), (3, "옆-크게", 0));
    // 고르지 않으면 화면과 카메라를 함께 보여 주는 첫 장면이다. 직접 짠 장면에서 그것이 맨 앞이 아니어도 그렇고, 고른 장면이 있으면 그것을 둔다.
    assert_eq!(capture::state(&c)["scene"], "auto1");
    let mine = |l, id: &str| Scene { id: id.into(), ..Scene::new(id, l, None, None) };
    let own = |v: Vec<Scene>| Setup { scenes: v, ..stage() };
    capture::open(&c, own(vec![mine(Layout::ScreenOnly, "a"), mine(Layout::Pip, "b")])).unwrap();
    assert_eq!(capture::state(&c)["scene"], "b");
    capture::scene(&c, "a").unwrap();
    capture::open(&c, own(vec![mine(Layout::Pip, "b"), mine(Layout::ScreenOnly, "a")])).unwrap();
    assert_eq!(capture::state(&c)["scene"], "a");
    capture::open(&c, own(vec![mine(Layout::ScreenOnly, "c"), mine(Layout::FaceFull, "d")])).unwrap();
    assert_eq!(capture::state(&c)["scene"], "c");
    capture::open(&c, stage()).unwrap();
    // 찍기 전에 바꾼 장면은 적지 않는다. 처음 장면이 0초부터다.
    assert!(capture::scene(&c, "nope").unwrap_err().contains("그런 장면이 없습니다"));
    assert_eq!((capture::scene(&c, "auto5").unwrap()["seconds"].is_null(), capture::scene(&c, "auto1").unwrap()["scene"].as_str(), capture::state(&c)["scene"].as_str()), (true, Some("auto1"), Some("auto1")));
    let files = capture::start(&c).unwrap();
    let n = names(&files);
    assert!(n[0].ends_with(" 화면.mov") && n[1].ends_with(" 화면2.mov") && n[2].ends_with(" 얼굴.mov") && n[3].ends_with(" 카메라2.mov"), "{n:?}");
    std::thread::sleep(Duration::from_millis(1000));
    let a = capture::scene(&c, "auto4").unwrap()["seconds"].as_f64().unwrap();
    capture::scene(&c, "auto4").unwrap();   // 같은 장면을 또 눌러도 한 번만 적는다
    std::thread::sleep(Duration::from_millis(1000));
    let b = capture::scene(&c, "auto3").unwrap()["seconds"].as_f64().unwrap();
    assert!((a - 1.0).abs() < 0.2 && (b - 2.0).abs() < 0.2 && capture::state(&c)["scene"] == "auto3" && capture::state(&c)["free"].as_u64().unwrap() > 0, "{a} {b}");
    std::thread::sleep(Duration::from_millis(1000));
    let r = capture::stop(&c).unwrap();
    assert!(r["opened"] == true && r["files"] == json!(files) && r["outputs"] == 3, "{r}");
    // 중심 영상은 첫 화면, 얼굴은 첫 카메라, 1번은 둘째 화면(화면을 찍은 것), 2번은 둘째 카메라다.
    let p = c.project().unwrap();
    let k = &p.track()[0];
    assert_eq!((p.screen_path.as_str(), p.face_path.as_deref()), (files[0].as_str(), Some(files[2].as_str())));
    assert_eq!(k.cams.iter().map(|m| (m.path.as_str(), m.screen, m.name.as_deref())).collect::<Vec<_>>(), [(files[1].as_str(), true, Some("화면 2")), (files[3].as_str(), false, Some("옆"))]);
    assert!(k.cams[0].offset.abs() <= 0.04 && (k.cams[1].offset + 0.5).abs() <= 0.05 && p.sync_offset().abs() <= 0.04, "{:?}", k.cams);
    // 장면이 편집의 장면이 되고, 처음 장면이 전체에 깔린다. 바꾼 장면들은 그 시각의 제안으로 기다린다.
    assert_eq!(p.scenes.iter().map(|x| (x.id.clone(), x.name.clone())).collect::<Vec<_>>(), auto);
    let laid: Vec<_> = p.proposals.iter().filter(|q| q.kind == duocut_core::Kind::Layout).map(|q| (q.start, q.end, q.layout.unwrap(), q.main, q.cam, q.origin.as_str(), q.active(), q.note.as_str())).collect();
    assert_eq!(laid.iter().map(|x| (x.2, x.3, x.4, x.5, x.6, x.7)).collect::<Vec<_>>(), [(Layout::Pip, None, None, "live", true, "화면 1 + 카메라 1"), (Layout::Pip, None, Some(2), "live", false, "화면 1 + 옆"), (Layout::ScreenOnly, Some(1), None, "live", false, "화면 2")]);
    assert!((laid[0].0, laid[0].1) == (0.0, p.duration) && (laid[1].0 - a).abs() < 0.1 && (laid[1].1 - b).abs() < 0.1 && (laid[2].0 - b).abs() < 0.1 && (laid[2].1 - p.duration).abs() < 0.01 && (p.duration - 3.0).abs() < 0.3, "{laid:?} {a} {b} {}", p.duration);
    assert_eq!(p.segments().iter().map(|g| (g.layout, g.main, g.cam)).collect::<Vec<_>>(), [(Layout::Pip, None, 0)]);
    // 한꺼번에 승인하면 바꾼 시각마다 화면 구성이 바뀌고, 한 번에 되돌린다.
    std::thread::sleep(Duration::from_millis(700));
    let ids: Vec<&str> = p.proposals.iter().filter(|q| q.origin == "live" && !q.active()).map(|q| q.id.as_str()).collect();
    assert!(ok(&c, "review_proposals", json!({ "action": "accept", "ids": ids })).contains("2개"));
    let g = c.project().unwrap().segments();
    assert_eq!(g.iter().map(|g| (g.layout, g.main, g.cam)).collect::<Vec<_>>(), [(Layout::Pip, None, 0), (Layout::Pip, None, 2), (Layout::ScreenOnly, Some(1), 0)]);
    assert!((g[0].end - a).abs() < 0.1 && (g[1].end - b).abs() < 0.1, "{g:?} {a} {b}");
    ok(&c, "undo", json!({}));
    assert_eq!(c.project().unwrap(), p);
    // 녹화 목록에는 하나로 보인다.
    let list = c.scan();
    assert_eq!((list.len(), key_of(list[0]["screen"].as_str().unwrap()), &list[0]["cameras"]), (1, key_of(&files[0]), &json!(2)), "{list:?}");
    // 만들어 둘 영상: 뒤에서 차례로 만든다. 하나가 안 되어도 나머지는 만든다. 원본은 그대로다.
    wait("만들어 둘 영상", || (lock(&c.capture).making == 0).then_some(()));
    let made = lock(&c.capture).made.clone();
    assert_eq!(made.iter().map(|m| (m.0.as_str(), m.1.is_ok())).collect::<Vec<_>>(), [("바꾼 대로", true), ("없는 장면", false), ("옆-크게", true)], "{made:?}");
    assert!(made[1].1.as_ref().unwrap_err().contains("장면이 없습니다") && capture::state(&c)["making"] == 0);
    let stamp = &n[0][..19];
    let (one, two) = (made[0].1.clone().unwrap(), made[2].1.clone().unwrap());
    assert_eq!((file_name(&one), file_name(&two)), (format!("{stamp} 바꾼 대로.mp4"), format!("{stamp} 옆-크게.mp4")));
    let mut out: Vec<String> = std::fs::read_dir(dir.join("exports")).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().nfc().collect()).collect();
    out.sort();
    assert_eq!(out, [format!("{stamp} 바꾼 대로.mp4"), format!("{stamp} 옆-크게.mp4")], "만들다 만 것은 남지 않는다");
    let (x, y) = (c.engine.probe(&one).unwrap(), c.engine.probe(&two).unwrap());
    assert!((x.width, x.height) == (1280.0, 720.0) && (y.width, y.height) == (1080.0, 1080.0) && (x.duration - p.duration).abs() < 0.2 && (y.duration - p.duration).abs() < 0.2, "{x:?} {y:?}");
    assert!(lock(&c.export).progress.is_none() && lock(&c.export).last.as_deref() == Some(two.as_str()) && files.iter().all(|f| c.probe(f).is_ok()) && c.project().unwrap() == p, "편집은 그대로다");
    // 바꾼 대로 만든 영상에는, 아직 승인하지 않은 장면들도 바꾼 시각에 들어 있다. 편집은 처음 장면 하나뿐이라 그 시각의 그림이 다르다.
    let look = |q: &Project, t: f64| { let f = dir.join("shot.png"); c.engine.snapshot(q, t, Some(180.0), &f.to_string_lossy()).unwrap(); duocut_engine::soft::image::Img::open(&f.to_string_lossy()).unwrap().px };
    let film = Project::new(&one, None, x.duration, 0.0);
    let mut switched = p.clone();
    assert_eq!(switched.take_live(), 2);
    let apart = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(x, y)| x.abs_diff(*y) as f64).sum::<f64>() / a.len() as f64;
    let (got, want, plain) = (look(&film, b + 0.6), look(&switched, b + 0.6), look(&p, b + 0.6));
    assert!(apart(&got, &want) < apart(&got, &plain) / 2.0, "{} {}", apart(&got, &want), apart(&got, &plain));
    capture::close(&c);

    // 다른 컴퓨터처럼 녹화 목록에서 처음 열어도 둘째 화면과 카메라를 같은 차례로 붙이고 기본 장면을 만든다.
    let rec = dir.join("recordings");
    let (c2, _d2) = build("capture-scenes-again", |c| lock(&c.prefs).recordings = Some(rec.clone()));
    ok(&c2, "open_recording", json!({ "screen": files[0] }));
    let q = c2.project().unwrap();
    assert_eq!(q.track()[0].cams.iter().map(|m| (key_of(&m.path), m.screen, m.name.clone())).collect::<Vec<_>>(), [(key_of(&files[1]), true, Some("화면 2".to_string())), (key_of(&files[3]), false, None)]);
    assert_eq!((q.face_path.as_deref().map(key_of), q.scenes.len(), q.scenes[2].name.as_str()), (Some(key_of(&files[2])), 8, "화면 2"));
}

#[test]
fn 예전_구성은_화면_하나로_읽고_열리지_않은_소스의_장면은_번호를_고친다() {
    let (_turn, c, _dir) = fake("capture-old");
    // 0.11.0이 저장한 구성: 화면을 screen 하나로 적었다.
    let old: capture::Saved = serde_json::from_value(json!({ "name": "예전", "setup": { "screen": { "id": "screen:fake", "fps": 60, "cursor": false }, "cameras": [{ "id": "fake-cam-1", "name": "앞" }], "mic": "fake-mic", "system_audio": false, "height": null } })).unwrap();
    assert_eq!((old.setup.screens.len(), old.setup.screens[0].fps, old.setup.scenes.len(), old.setup.outputs.len()), (1, 60, 0, 0));
    let all = capture::save(&c, "예전", old.setup.clone()).unwrap();
    assert!(all[0].setup == old.setup && json!(all[0].setup).get("screen").is_none() && json!(all[0].setup).get("scenes").is_none());
    assert_eq!(capture::open(&c, old.setup.clone()).unwrap()["live"], json!(["screen:fake", "fake-cam-1"]));
    // 직접 짠 장면: 둘째 화면(1번)을 채우고 둘째 카메라(2번)를 작게. 첫 화면을 뽑아 두면 둘째 화면이 중심 영상이 되고 번호가 당겨진다.
    let mut s = stage();
    (s.screens[0].id, s.outputs) = ("screen:뽑은 모니터".into(), vec![]);
    s.scenes = vec![Scene { scale: Some(5.0), windows: vec![Window { src: None, ..Window::default() }, Window { src: Some(0), ..Window::default() }], ..Scene::new(" 둘째 화면과 옆 ", Layout::Pip, Some(1), Some(2)) }, Scene::new("", Layout::FaceFull, None, None), Scene { id: String::new(), ..Scene::new("첫 화면", Layout::ScreenOnly, None, None) }];
    s.scenes[1].id = s.scenes[0].id.clone();
    let o = capture::open(&c, s.clone()).unwrap();
    assert_eq!((o["live"].clone(), o["problems"][0]["id"].as_str()), (json!(["screen:fake-2", "fake-cam-1", "fake-cam-2"]), Some("screen:뽑은 모니터")));
    let kept: Setup = serde_json::from_value(capture::sources(&c).unwrap()["last"].clone()).unwrap();
    let ids: Vec<&str> = kept.scenes.iter().map(|x| x.id.as_str()).collect();
    assert!(ids.iter().all(|i| i.len() == 8) && ids[0] != ids[1] && ids[1] != ids[2] && kept.scenes[0].name == "둘째 화면과 옆" && kept.scenes[0].scale == Some(0.9) && !kept.scenes[1].name.is_empty(), "{:?}", kept.scenes);
    capture::scene(&c, ids[1]).unwrap();
    let files = capture::start(&c).unwrap();
    assert!(names(&files)[0].ends_with(" 화면.mov") && names(&files)[1].ends_with(" 얼굴.mov") && names(&files)[2].ends_with(" 카메라2.mov"));
    std::thread::sleep(Duration::from_millis(700));
    capture::scene(&c, ids[0]).unwrap();
    std::thread::sleep(Duration::from_millis(700));
    let r = capture::stop(&c).unwrap();
    assert!(r["opened"] == true && r["outputs"] == 0 && lock(&c.capture).making == 0, "{r}");
    // 둘째 화면이 영상 자신이 되었으니 그것을 채우라던 장면은 main이 없고, 둘째 카메라는 1번이다. 뽑은 첫 화면을 채우라던 장면도 영상 자신을 보인다.
    let p = c.project().unwrap();
    assert_eq!(p.scenes.iter().map(|x| (x.layout, x.main, x.cam)).collect::<Vec<_>>(), [(Layout::Pip, None, Some(1)), (Layout::FaceFull, None, None), (Layout::ScreenOnly, None, None)]);
    assert_eq!(p.scenes[0].windows.iter().map(|w| w.src).collect::<Vec<_>>(), [Some(0)], "작은 화면의 번호도 고치고, 뽑은 소스의 것은 뺀다");
    assert_eq!(p.segments().iter().map(|g| (g.layout, g.main, g.cam, g.inset.scale)).collect::<Vec<_>>(), [(Layout::FaceFull, None, 0, None)]);
    let mut q = p.clone();
    assert_eq!(q.take_live(), 1);
    assert_eq!(q.segments().iter().map(|g| (g.layout, g.main, g.cam, g.inset.scale)).collect::<Vec<_>>(), [(Layout::FaceFull, None, 0, None), (Layout::Pip, None, 1, Some(0.9))]);
    capture::quit(&c);
}
