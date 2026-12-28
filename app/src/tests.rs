//! 도구를 실제로 돌려 본다. 임시 폴더에서만 하고, 돈이 들거나 인터넷으로 나가는 것은 부르지 않는다.
use crate::{asks::Who, make, state::*, tools::{answer, list, run, GATE}};
use serde_json::{json, Value};
use std::{path::{Path, PathBuf}, sync::Arc, time::{Duration, Instant}};

mod capture;
mod doors;
mod remote;
mod insta;
mod rank;
mod state;
mod tube;
mod voices;

/// 끝나면 지우는 시험 폴더
struct Dir(PathBuf);
impl Drop for Dir { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
impl std::ops::Deref for Dir { type Target = Path; fn deref(&self) -> &Path { &self.0 } }

fn build(name: &str, change: impl FnOnce(&mut Core)) -> (Arc<Core>, Dir) {
    let d = std::env::temp_dir().join(format!("duocut-test-{}-{name}", std::process::id()));
    // 시험은 사용자의 폴더와 열쇠 보관함을 건드리지 않는다.
    std::env::set_var("DUOCUT_OLD", std::env::temp_dir().join("duocut-없음"));
    std::env::set_var("DUOCUT_KEYS", "memory");
    for k in ["DUOCUT_RECORDINGS", "DUOCUT_ASSETS", "DUOCUT_EXPORTS", "DUOCUT_MCP"] { std::env::remove_var(k); }
    for f in ["recordings", "assets", "exports"] { std::fs::create_dir_all(d.join(f)).unwrap(); }
    // 바로 가기(/var → /private/var)를 풀어 두어야 경로를 견줄 수 있다.
    let d = std::fs::canonicalize(d).unwrap();
    let mut c = Core::new(d.join("data"), Box::new(|_, _| {}));
    { let mut p = lock(&c.prefs); (p.recordings, p.assets, p.exports) = (Some(d.join("recordings")), Some(d.join("assets")), Some(d.join("exports"))); }
    change(&mut c);
    (Arc::new(c), Dir(d))
}
fn core(name: &str) -> (Arc<Core>, Dir) { build(name, |_| {}) }
#[track_caller]
fn ok(c: &Arc<Core>, name: &str, a: Value) -> String { run(c, Who::User, name, &a).unwrap_or_else(|e| panic!("{name} {a}: {e}")) }
fn done(c: &Arc<Core>, r: &str) -> Value {
    let id = r.rsplit(' ').next().unwrap().to_string();
    for _ in 0..240 { let j = make::view(c, &id).unwrap(); if j["state"] != "running" { assert_eq!(j["state"], "done", "{j}"); return j; } std::thread::sleep(Duration::from_millis(250)); }
    panic!("너무 오래 걸립니다")
}
/// 될 때까지 기다린다(20초까지).
#[track_caller]
fn wait<T>(what: &str, f: impl Fn() -> Option<T>) -> T {
    let start = Instant::now();
    while start.elapsed().as_secs() < 20 { if let Some(x) = f() { return x; } std::thread::sleep(Duration::from_millis(20)); }
    panic!("기다렸지만 되지 않음: {what}")
}
/// 다른 줄기에서 돌리고, 허락을 물으면 how로 답한다. (결과, 물은 제목들)
fn asked<T: Send + 'static>(c: &Arc<Core>, how: &str, f: impl FnOnce(&Arc<Core>) -> T + Send + 'static) -> (T, Vec<String>) {
    let c2 = c.clone();
    let h = std::thread::spawn(move || f(&c2));
    let mut titles = vec![];
    while !h.is_finished() {
        if let Some(a) = c.asks.view().get(0) { titles.push(a["title"].as_str().unwrap().to_string()); c.asks.answer(a["id"].as_str().unwrap(), how); }
        std::thread::sleep(Duration::from_millis(5));
    }
    (h.join().unwrap(), titles)
}
/// 소리 없는 짧은 영상 파일
fn video(c: &Core, to: &Path) { use duocut_engine::Engine; std::fs::create_dir_all(to.parent().unwrap()).unwrap(); std::fs::copy(c.engine.blank("#336699").unwrap(), to).unwrap(); }

#[test]
fn 빈_프로젝트에서_끝까지() {
    let (c, _dir) = core("full");
    ok(&c, "new_project", json!({ "name": "시험", "shape": "square" }));
    let id = c.project().unwrap().screen_path;
    // 만들기: 음성, 효과음, 음악
    let v = done(&c, &ok(&c, "generate_voice", json!({ "text": "안녕하세요. 시험입니다.", "at": 0.5, "provider": "system" })));
    assert!(v["seconds"].as_f64().unwrap() > 0.5 && v["placedId"].is_string());
    done(&c, &ok(&c, "generate_sound_effect", json!({ "sound": "pop", "at": 6, "provider": "system" })));
    let m = done(&c, &ok(&c, "generate_music", json!({ "mood": "calm", "seconds": 5, "volume": 0.2, "provider": "system" })));
    assert_eq!(c.project().unwrap().settings.music_path.as_deref(), m["path"].as_str());
    assert!((c.project().unwrap().duration - 6.14).abs() < 0.1, "소리를 놓은 만큼 늘어난다");
    // 글자, 효과, 빈 화면, 장면 그림
    ok(&c, "add_text", json!({ "kind": "title", "text": "큰 *제목*", "start": 1, "end": 4, "place": "top", "style": "bar" }));
    assert_eq!(c.project().unwrap().proposals.last().unwrap().style.as_deref(), Some("bar"));
    // 모르는 이름은 바꾼 척하지 않고, 쓸 수 있는 이름을 알려 준다
    let t = c.project().unwrap().proposals.last().unwrap().id.clone();
    for (n, a) in [("add_text", json!({ "kind": "title", "text": "가", "start": 1, "end": 2, "style": "glow" })), ("update_layer", json!({ "id": t, "style": "glow" })), ("update_settings", json!({ "captionStyle": "glow" })), ("update_settings", json!({ "captionAccent": "blue" })), ("update_settings", json!({ "cutStyle": "wipe" }))] {
        let e = run(&c, Who::User, n, &a).unwrap_err(); assert!(e.contains("쓸 수 있는 이름"), "{n}: {e}");
    }
    ok(&c, "update_layer", json!({ "id": t, "style": "" })); assert_eq!(c.project().unwrap().proposals.iter().find(|q| q.id == t).unwrap().style, None);
    let a = ok(&c, "add_effect", json!({ "start": 1, "end": 3, "effect": "zoom" }));
    let b = ok(&c, "add_effect", json!({ "start": 1, "end": 3, "effect": "mono" }));
    assert_eq!(a, b, "같은 구간의 효과는 바뀌기만 한다");
    // 속도: 구간의 길이가 결과에서만 바뀌고, 겹쳐 정하면 새 것을 따르고, 1이면 되돌아온다
    let long = || c.view()["outputDuration"].as_f64().unwrap();
    let was = long();
    let v = ok(&c, "set_speed", json!({ "start": 0, "end": 2, "speed": 4, "mute": true }));
    let v = v.rsplit("id ").next().unwrap().trim_end_matches(')').to_string();
    assert!((was - long() - 1.5).abs() < 1e-6 && c.view()["segments"][0]["mute"] == true && c.view()["layers"].as_array().unwrap().iter().all(|l| l["kind"] != "speed"));
    ok(&c, "update_layer", json!({ "id": v, "scale": 2, "volume": 1 }));
    assert!((was - long() - 1.0).abs() < 1e-6 && c.view()["segments"][0]["mute"] == false);
    assert!(run(&c, Who::User, "update_layer", &json!({ "id": v, "fade": 1 })).is_err() && run(&c, Who::User, "set_speed", &json!({ "start": 0, "end": 2, "speed": 0 })).is_err());
    ok(&c, "set_speed", json!({ "start": 0, "end": 2, "speed": 1 }));
    assert!((was - long()).abs() < 1e-6);
    ok(&c, "add_blank", json!({ "seconds": 4, "color": "#14213D" }));
    let shot = ok(&c, "snapshot", json!({ "time": 2 }));
    let x = c.probe(&shot).unwrap();
    assert_eq!((x.width, x.height), (540.0, 540.0));
    // 그림을 가져와 얹기
    let i = ok(&c, "import_media", json!({ "source": shot, "name": "한 장면", "put": "layer", "at": 2, "seconds": 2 }));
    assert!(i.contains("한 장면.jpg"), "{i}");
    let q = c.project().unwrap().proposals.last().unwrap().clone();
    ok(&c, "update_layer", json!({ "id": q.id, "x": 0.3, "y": 0.4, "scale": 0.5, "end": 5 }));
    ok(&c, "update_layer", json!({ "id": q.id, "resetPosition": true, "fade": 0 }));
    assert_eq!(c.project().unwrap().proposals.last().unwrap().fade, Some(0.0));
    assert_eq!(c.project().unwrap().proposals.last().unwrap().x, None);
    // 영상 조각
    let track = |c: &Arc<Core>| c.project().unwrap().track();
    let n = track(&c).len();
    ok(&c, "split_clip", json!({ "at": 3 }));
    assert_eq!(track(&c).len(), n + 1);
    let first = track(&c)[0].id.clone();
    ok(&c, "move_clip", json!({ "id": first, "index": 1 }));
    assert_eq!(track(&c)[1].id, first);
    ok(&c, "duplicate_clip", json!({ "id": first }));
    ok(&c, "edit_clip", json!({ "id": first, "fileStart": 1, "fileEnd": 2.5, "volume": 0.5 }));
    let k = track(&c).into_iter().find(|k| k.id == first).unwrap();
    assert_eq!((k.start, k.end, k.volume), (1.0, 2.5, Some(0.5)));
    ok(&c, "remove_clip", json!({ "id": first }));
    let d = c.project().unwrap().duration;
    ok(&c, "copy_range", json!({ "start": 0, "end": 2, "pasteAt": 3 }));
    ok(&c, "move_range", json!({ "start": 0, "end": 1, "to": 4 }));
    ok(&c, "delete_range", json!({ "start": 0, "end": 2 }));
    assert!((c.project().unwrap().duration - d).abs() < 0.01);
    // 복사, 붙이기, 오려 내기
    let id2 = c.project().unwrap().proposals.iter().find(|q| !q.kind.reviewable()).unwrap().id.clone();
    let count = c.project().unwrap().proposals.len();
    ok(&c, "copy", json!({ "item": id2 }));
    ok(&c, "paste", json!({ "at": 1 }));
    ok(&c, "duplicate", json!({ "item": id2 }));
    ok(&c, "cut_out", json!({ "item": id2 }));
    assert_eq!(c.project().unwrap().proposals.len(), count + 1);
    // 설정
    let intro = c.assets().join("인트로.mp4");
    video(&c, &intro);
    ok(&c, "update_settings", json!({ "introPath": intro.to_string_lossy(), "cutStyle": "fade", "pipLeft": true, "silenceThresholdDB": 0 }));
    assert!(c.project().unwrap().settings.intro_path.is_some());
    // 그림은 엔진이 앞뒤에 붙이지 못한다. 넣은 척하지 않고 거절한다.
    for f in [json!(shot), json!("/없음.mp4")] { assert!(run(&c, Who::User, "update_settings", &json!({ "introPath": f })).is_err(), "{f}"); }
    ok(&c, "update_settings", json!({ "introPath": "" }));
    ok(&c, "set_project", json!({ "name": "새 이름", "shape": "tall", "background": "#ffffff" }));
    assert_eq!((c.project().unwrap().name(), c.view()["canvas"].clone(), c.view()["background"].clone()), ("새 이름".into(), json!([1080, 1920]), json!("#FFFFFF")));
    ok(&c, "set_music", json!({ "path": "" }));
    // 저장, 목록, 다시 열기
    let before = c.project();
    ok(&c, "close_project", json!({}));
    assert!(c.project().is_none());
    let l = crate::projects::list(&c);
    assert!(l[0]["name"] == "새 이름" && l[0]["picture"].as_str().unwrap().ends_with(".jpg"), "{l:?}");
    ok(&c, "duplicate_project", json!({ "id": id }));
    ok(&c, "rename_project", json!({ "id": id, "name": "처음 것" }));
    ok(&c, "open_project", json!({ "id": id }));
    let mut after = c.project();
    after.as_mut().unwrap().title = before.as_ref().unwrap().title.clone();
    assert_eq!(before, after);
    let names: Vec<_> = crate::projects::list(&c).iter().map(|p| p["name"].as_str().unwrap().to_string()).collect();
    assert!(names.contains(&"처음 것".into()) && names.contains(&"새 이름 사본".into()), "{names:?}");
    // 없는 것과 잘못된 것
    for (n, a) in [("remove_clip", json!({ "id": "x" })), ("add_clip", json!({ "path": "/없음.mov" })), ("add_effect", json!({ "start": 0, "end": 1, "effect": "x" })), ("create_motion", json!({ "code": "import fs from 'fs'; export default 1" })), ("generate_sound_effect", json!({ "sound": "", "provider": "system" })), ("generate_voice", json!({ "text": "a", "provider": "openai" })), ("open_project", json!({ "id": "project-없음" })), ("import_media", json!({ "source": "http://example.com/a.png" }))] {
        assert!(run(&c, Who::User, n, &a).is_err(), "{n} {a}");
    }
    assert!(answer(&c, Who::Ai, "trash_project", &json!({ "id": id })).error, "AI는 화면용 도구를 부를 수 없다");
    for who in [Who::Ai, Who::Outside] { assert!(crate::connect::approve(&c, who, &json!({ "tool_name": "mcp__other__x", "input": {} })).contains("deny")); }
}

#[test]
fn 도구_설명은_모두_실제로_있다() {
    let (c, _dir) = core("names");
    for t in list() {
        if ["export", "wait_job", GATE].contains(&t.name.as_str()) { continue; }
        if let Err(e) = run(&c, Who::User, &t.name, &json!({})) { assert!(!e.contains("모르는 도구"), "{}", t.name); }
    }
}

#[test]
fn 고른_파일은_허락을_받는다() {
    let (c, dir) = core("guard");
    ok(&c, "new_project", json!({ "name": "시험" }));
    let shot = ok(&c, "add_blank", json!({ "seconds": 2 })) + &ok(&c, "snapshot", json!({ "time": 0 }));
    let shot = shot[shot.find('/').unwrap()..].to_string();
    let far = dir.join("secret/그림.jpg");
    std::fs::create_dir_all(far.parent().unwrap()).unwrap();
    std::fs::copy(&shot, &far).unwrap();
    let far = far.to_string_lossy().to_string();
    let bring = |who: Who, path: &str| { let a = json!({ "source": path, "put": "none" }); move |c: &Arc<Core>| answer(c, who, "import_media", &a) };
    // 거절하면 쓰지 못하고, 앱을 끌 때까지 허락하면 다시 묻지 않는다. 앱 안의 AI에게 준 허락은 바깥 프로그램에 통하지 않는다.
    let (o, t) = asked(&c, "no", bring(Who::Ai, &far));
    assert!(o.error && t.len() == 1 && t[0].starts_with("AI가"), "{o:?} {t:?}");
    let (o, t) = asked(&c, "always", bring(Who::Ai, &far));
    assert!(!o.error && t.len() == 1, "{o:?} {t:?}");
    let made = c.assets().join("그림.jpg");
    assert!(made.is_file());
    assert_eq!(asked(&c, "no", bring(Who::Ai, &far)).1.len(), 0);
    let (o, t) = asked(&c, "no", bring(Who::Outside, &far));
    assert!(o.error && t.len() == 1 && t[0].starts_with("바깥 프로그램이"), "{o:?} {t:?}");
    // 보관함의 것과 장면 그림은 그냥 쓴다. 보관함 안의 바로 가기로 밖을 가리키면 묻는다.
    for p in [&made.to_string_lossy().to_string(), &shot] { let (o, t) = asked(&c, "no", bring(Who::Outside, p)); assert!(!o.error && t.is_empty(), "{p} {o:?} {t:?}"); }
    let link = c.assets().join("link.jpg");
    std::os::unix::fs::symlink(&far, &link).unwrap();
    assert_eq!(asked(&c, "no", bring(Who::Outside, &link.to_string_lossy())).1.len(), 1);
    assert_eq!(asked(&c, "no", bring(Who::Outside, &format!("{}/../secret/그림.jpg", c.assets().display()))).1.len(), 1);
    // 네트워크 주소는 묻지도 않고 거절한다.
    for p in ["//server/share/a.jpg", "\\\\server\\share\\a.jpg"] { let (o, t) = asked(&c, "once", bring(Who::Ai, p)); assert!(o.error && t.is_empty(), "{p}"); }
    // 다른 도구의 파일 자리도 본다.
    for (n, a) in [("set_music", json!({ "path": far })), ("update_settings", json!({ "introPath": far })), ("open_project", json!({ "id": far })), ("open_recording", json!({ "screen": far })), ("generate_video", json!({ "prompt": "x", "imagePath": far }))] {
        let (o, t) = asked(&c, "no", { let a = a.clone(); move |c: &Arc<Core>| answer(c, Who::Outside, n, &a) });
        assert!(o.error && t.len() == 1, "{n} {a} {o:?} {t:?}");
    }
    // 사용자가 화면에서 고른 것은 묻지 않는다.
    assert!(asked(&c, "no", move |c| run(c, Who::User, "import_media", &json!({ "source": far, "put": "none" }))).0.is_ok());
}

#[test]
fn 바깥으로_보내는_일은_허락을_받는다() {
    let (c, _dir) = core("consent");
    ok(&c, "new_project", json!({ "name": "시험" }));
    // 허락은 앞의 것부터 다섯 개까지만 기다린다. 넘치면 거절이고, "모두 거절"은 남김없이 거절한다.
    let hs: Vec<_> = (0..5).map(|i| { let c = c.clone(); std::thread::spawn(move || crate::asks::ask(&c, Who::Ai, Some("k"), &format!("{i}"), "")) }).collect();
    wait("다섯 개", || (c.asks.view().as_array().unwrap().len() == 5).then_some(()));
    assert!(!crate::asks::ask(&c, Who::Ai, None, "여섯째", ""));
    let first = c.asks.view()[0]["id"].as_str().unwrap().to_string();
    assert!(c.asks.answer(&first, "none") && !c.asks.answer(&first, "once"));
    assert!(hs.into_iter().all(|h| !h.join().unwrap()) && c.asks.view().as_array().unwrap().is_empty());
    // 직접 연결한 모델이 이 컴퓨터 밖에 있으면 보내기 전에 묻는다(주소는 있지 않은 곳이라 아무 데도 가지 않는다).
    let m: crate::engines::Maker = serde_json::from_value(json!({ "id": "m1", "name": "먼 모델", "type": "sd", "makes": "image", "address": "https://models.invalid" })).unwrap();
    crate::engines::save(&c, vec![m]).unwrap();
    let begin = |c: &Arc<Core>| { let r = answer(c, Who::Outside, "generate_image", &json!({ "prompt": "cat", "engine": "먼 모델", "put": "none" })); assert!(!r.error, "{r:?}"); lock(&c.jobs).last().unwrap().id.clone() };
    let (state, t) = asked(&c, "no", move |c| { let id = begin(c); wait("끝", || Some(make::view(c, &id).unwrap()).filter(|j| j["state"] != "running")) });
    assert!(state["state"] == "failed" && t.len() == 1 && t[0].contains("models.invalid") && t[0].starts_with("바깥 프로그램이"), "{state} {t:?}");
    // 기다리던 일을 멈추면 물음도 사라진다.
    let id = begin(&c);
    wait("물음", || c.asks.view().get(0).map(|_| ()));
    ok(&c, "cancel_job", json!({ "id": id }));
    wait("물음이 사라짐", || c.asks.view().get(0).is_none().then_some(()));
}

#[test]
fn 인공지능이_쓴_코드는_허락을_받는다() {
    let (c, _dir) = core("code");
    ok(&c, "new_project", json!({ "name": "시험" }));
    let code = "import { AbsoluteFill } from 'remotion';\nexport default () => <AbsoluteFill style={{ backgroundColor: '#123456' }} />;";
    for who in [Who::Ai, Who::Outside] {
        let (j, t) = asked(&c, "no", move |c| {
            let r = answer(c, who, "create_motion", &json!({ "code": code, "seconds": 1, "put": "none" }));
            assert!(!r.error, "{r:?}");
            let id = lock(&c.jobs).last().unwrap().id.clone();
            wait("끝", || Some(make::view(c, &id).unwrap()).filter(|j| j["state"] != "running"))
        });
        // 거절하면 그래픽 도구를 내려받지도, 코드를 돌리지도 않는다.
        assert!(j["state"] == "failed" && t.len() == 1 && t[0].starts_with(who.subject()) && t[0].contains("코드"), "{who:?} {j} {t:?}");
    }
    assert!(std::fs::read_dir(c.assets()).map_or(true, |d| d.count() == 0));
}

#[test]
fn 이름이_같은_녹화와_옮긴_녹화() {
    let (c, dir) = core("files");
    let at = |p: &str| dir.join("recordings").join(p);
    // 짝 맞추기: 시각이 가까운 것, 이름이 같은 것, 짝이 없는 것
    for f in ["2026-01-02 03-04-05.mov", "얼굴 2026-01-02 03-04-07.mov", "하루/소개 화면.mov", "하루/소개 얼굴.mov", "하루/interface.mov", "A/C0001.mov", "B/C0001.mov"] { video(&c, &at(f)); }
    std::fs::write(at("녹화.mkv"), b"x").unwrap();
    let list = c.scan();
    let face = |name: &str| list.iter().find(|r| r["name"] == name).map(|r| r["face"].as_str().map(file_name));
    assert_eq!(face("2026-01-02 03-04-05.mov"), Some(Some("얼굴 2026-01-02 03-04-07.mov".into())));
    assert_eq!((face("소개 화면.mov"), face("소개 얼굴.mov"), face("interface.mov")), (Some(Some("소개 얼굴.mov".into())), None, Some(None)));
    assert_eq!((list.len(), &c.recorded()["leftOut"]), (5, &json!(1)), "{list:?}");
    // 얼굴을 말하지 않고 열어도 짝을 찾는다. 빈 글자면 얼굴 없이 열고, 그렇게 연 것도 다시 열면 얼굴이 붙는다.
    let s = at("하루/소개 화면.mov").to_string_lossy().to_string();
    ok(&c, "open_recording", json!({ "screen": s, "face": "" }));
    assert_eq!(c.project().unwrap().face_path, None);
    assert_eq!(c.media().unwrap()["wave2"].as_array().map(Vec::len), Some(0), "소리가 둘이 아니면 둘째 줄은 없다");
    // 프로젝트 목록에서 다시 여는 것은 하던 대로 여는 것이다.
    ok(&c, "open_project", json!({ "id": s }));
    assert_eq!(c.project().unwrap().face_path, None);
    ok(&c, "open_recording", json!({ "screen": s }));
    let p = c.project().unwrap();
    assert!(p.face_path.is_some_and(|f| f.ends_with("소개 얼굴.mov")) && p.face_duration > 0.0);
    // 폴더만 다르고 이름이 같은 두 녹화는 저장 파일이 따로다.
    let (a, b) = (at("A/C0001.mov").to_string_lossy().to_string(), at("B/C0001.mov").to_string_lossy().to_string());
    for (f, name) in [(&a, "가"), (&b, "나"), (&a, ""), (&b, "")] {
        ok(&c, "open_recording", json!({ "screen": f }));
        if !name.is_empty() { ok(&c, "set_project", json!({ "name": name })); }
        assert_eq!(c.project().unwrap().title.as_deref(), Some(if *f == a { "가" } else { "나" }));
    }
    assert!(c.file(&a) != c.file(&b));
    // 녹화를 옮기면, 새 자리에서 열어도 하던 편집이 이어진다.
    ok(&c, "close_project", json!({}));
    std::fs::rename(at("A"), at("옮긴 곳")).unwrap();
    let gone = |id: &str| crate::projects::list(&c).into_iter().find(|p| p["id"] == id).map(|p| p["gone"] == true);
    assert_eq!((gone(&a), gone(&b)), (Some(true), Some(false)));
    let a2 = at("옮긴 곳/C0001.mov").to_string_lossy().to_string();
    assert!(ok(&c, "open_recording", json!({ "screen": a2 })).contains("옮긴"));
    assert_eq!((c.project().unwrap().title.as_deref(), gone(&a), gone(&a2)), (Some("가"), None, Some(false)));
    ok(&c, "close_project", json!({}));
    // 폴더를 알려 주고 다시 잇는다. 없는 폴더에서는 아무것도 바뀌지 않는다.
    std::fs::create_dir_all(dir.join("다른 디스크")).unwrap();
    std::fs::rename(at("B/C0001.mov"), dir.join("다른 디스크/C0001.mov")).unwrap();
    assert!(run(&c, Who::User, "relink_project", &json!({ "id": b, "folder": dir.join("exports") })).is_err());
    ok(&c, "relink_project", json!({ "id": b, "folder": dir.join("다른 디스크") }));
    let b2 = dir.join("다른 디스크/C0001.mov").to_string_lossy().to_string();
    assert_eq!((gone(&b), gone(&b2)), (None, Some(false)));
    ok(&c, "open_project", json!({ "id": b2 }));
    assert_eq!(c.project().unwrap().title.as_deref(), Some("나"));
}

/// 요청 하나하나에 정해 둔 답을 주는 작은 서버. 받은 요청의 첫 줄을 모은다.
fn site(answers: Vec<String>) -> (u16, Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let (port, seen) = (l.local_addr().unwrap().port(), Arc::new(std::sync::Mutex::new(vec![])));
    let s2 = seen.clone();
    std::thread::spawn(move || for a in answers {
        let (mut c, _) = l.accept().unwrap();
        let (mut b, mut n) = ([0u8; 4096], 0);
        while !b[..n].windows(4).any(|w| w == b"\r\n\r\n") { let k = c.read(&mut b[n..]).unwrap(); if k == 0 { break; } n += k; }
        lock(&s2).push(String::from_utf8_lossy(&b[..n]).lines().next().unwrap_or("").to_string());
        let _ = c.write_all(a.as_bytes());
    });
    (port, seen)
}

#[test]
fn 내려받기는_사이트마다_허락을_받는다() {
    let (c, _dir) = core("fetch");
    let go = |u: String| move |c: &Arc<Core>| run(c, Who::Ai, "import_media", &json!({ "source": u, "put": "none" }));
    let jump = |to: &str| format!("HTTP/1.1 302 Found\r\nlocation: {to}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
    let gif = "HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-length: 5\r\nconnection: close\r\n\r\nhello";
    // 처음 사이트를 거절하면 아무 요청도 나가지 않는다.
    let (a, seen) = site(vec![jump("/x")]);
    let (r, t) = asked(&c, "no", go(format!("http://127.0.0.1:{a}/첫.png")));
    assert!(r.unwrap_err().contains("허락하지 않았") && t.len() == 1 && t[0].contains(&format!("127.0.0.1:{a}")) && lock(&seen).is_empty(), "{t:?}");
    // 다른 사이트로 넘어가면 다시 묻고, 같은 사이트 안에서는 묻지 않는다.
    let (b, seen_b) = site(vec![jump("/둘째"), gif.into()]);
    let (a, seen_a) = site(vec![jump(&format!("http://127.0.0.1:{b}/첫째"))]);
    let (r, t) = asked(&c, "once", go(format!("http://127.0.0.1:{a}/그림.png")));
    assert!(r.is_err(), "그림이 아닌 것은 받지 않는다");
    assert_eq!((t.len(), lock(&seen_a).len(), lock(&seen_b).len()), (2, 1, 2), "{t:?}");
    // 넘어간 곳이 암호화되지 않은 바깥 주소면 묻지도 않고 그만둔다. 파일 주소로도 넘어가지 않는다.
    for to in ["http://example.invalid/a.png", "file:///etc/hosts", "//example.invalid/a.png"] {
        let (a, _) = site(vec![jump(to)]);
        let (r, t) = asked(&c, "once", go(format!("http://127.0.0.1:{a}/그림.png")));
        assert!(r.is_err() && t.len() == 1, "{to} {t:?}");
    }
    // 끝없이 넘기는 곳에서는 그만둔다.
    let (a, seen) = site((0..9).map(|_| jump("/또")).collect());
    let (r, _) = asked(&c, "once", go(format!("http://127.0.0.1:{a}/그림.png")));
    assert!(r.is_err() && lock(&seen).len() == 6);
}

#[test]
fn 바깥_문은_열쇠가_있어야_열린다() {
    let (c, dir) = core("door");
    std::env::set_var("DUOCUT_PORT", "0");
    let c2 = c.clone();
    tauri::async_runtime::spawn(async move { crate::mcp::serve(c2).await.unwrap() });
    let port = wait("문", || c.door.port());
    let (url, inside) = c.door.inside().unwrap();
    assert_eq!(url, format!("http://127.0.0.1:{port}/mcp"));
    let web = reqwest::Client::new();
    let post = |key: &str, head: &[(&str, &str)], body: &str| {
        let mut r = web.post(&url).header("content-type", "application/json").body(body.to_string());
        if !key.is_empty() { r = r.header("authorization", format!("Bearer {key}")); }
        let mut h = reqwest::header::HeaderMap::new();
        for (k, v) in head { h.insert(reqwest::header::HeaderName::from_bytes(k.as_bytes()).unwrap(), v.parse().unwrap()); }
        tauri::async_runtime::block_on(async { let r = r.headers(h).send().await.unwrap(); (r.status().as_u16(), serde_json::from_str::<Value>(&r.text().await.unwrap()).unwrap_or_default()) })
    };
    let list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    let names = |v: &Value| v["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    // 열쇠가 없거나 틀리면, 웹 페이지에서 왔으면, 다른 이름으로 왔으면 받지 않는다.
    assert_eq!((post("", &[], list).0, post("wrong", &[], list).0, post(&"0".repeat(64), &[], list).0), (401, 401, 401));
    for h in [("origin", "https://example.com"), ("origin", "null"), ("host", "example.com"), ("host", "127.0.0.1")] { assert_eq!(post(&inside, &[h], list).0, 403, "{h:?}"); }
    assert_eq!((post(&inside, &[("content-type", "text/plain")], list).0, post(&inside, &[], "{").0, post(&inside, &[], r#"{"method":"notifications/initialized"}"#).0), (415, 400, 202));
    // 바깥 열쇠는 켰을 때만 있고, 허락을 묻는 도구는 앱이 시작한 AI에게만 보인다.
    assert!(c.general()["key"].is_null() && !dir.join("data/mcp-key").exists());
    c.set_outside(true, false).unwrap();
    let outside = c.general()["key"].as_str().unwrap().to_string();
    assert_eq!(std::fs::read_to_string(dir.join("data/mcp-key")).unwrap(), outside);
    let (a, b) = (names(&post(&inside, &[], list).1), names(&post(&outside, &[("host", &format!("localhost:{port}"))], list).1));
    assert!(a.contains(&GATE.to_string()) && !b.contains(&GATE.to_string()) && a.len() == b.len() + 1, "{a:?}");
    // 화면용 도구는 어느 쪽에서도 부를 수 없고, 바깥에서 허락 도구를 불러도 허락되지 않는다.
    let call = |key: &str, name: &str, args: Value| post(key, &[], &json!({ "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } }).to_string()).1["result"].clone();
    for k in [&inside, &outside] {
        assert_eq!(call(k, "trash_project", json!({ "id": "x" }))["isError"], true);
        assert_eq!(call(k, "get_state", json!({}))["isError"], false);
    }
    let r = call(&outside, GATE, json!({ "tool_name": "mcp__x__y", "input": {} }));
    assert!(r["isError"] == true || r["content"][0]["text"].as_str().unwrap().contains("deny"), "{r}");
    // 끄면 그 열쇠는 바로 통하지 않는다.
    c.set_outside(false, false).unwrap();
    assert_eq!((post(&outside, &[], list).0, post(&inside, &[], list).0), (401, 200));
    assert_eq!(tauri::async_runtime::block_on(async { web.get(&url).send().await.unwrap().status().as_u16() }), 405);
}
