//! 편집이 사라지거나 남의 것으로 바뀌지 않는지. 앱을 껐다 켠 것은 같은 저장 폴더로 Core를 하나 더 만들어 본다.
use super::*;
use crate::{prefs, projects, tools::write_down};
use duocut_core::{captions::Heard, Clip, Kind, Project, Proposal, Status};
use duocut_engine::Engine;
use std::{collections::BTreeSet, fs, os::unix::fs::PermissionsExt, sync::Mutex};

mod many;

type Said = Arc<Mutex<Vec<String>>>;
/// 같은 폴더로 앱을 다시 켠다. 화면에 띄운 말을 모아 준다.
fn again(d: &Path) -> (Arc<Core>, Said) {
    let said = Said::default();
    let s2 = said.clone();
    let c = Core::new(d.join("data"), Box::new(move |n, v| if n == "error" { s2.lock().unwrap().push(v.as_str().unwrap().into()) }));
    { let mut p = lock(&c.prefs); (p.recordings, p.assets, p.exports) = (Some(d.join("recordings")), Some(d.join("assets")), Some(d.join("exports"))); }
    (Arc::new(c), said)
}
fn begin(name: &str) -> (Arc<Core>, Said, Dir) { let (_, d) = core(name); let (c, s) = again(&d); (c, s, d) }
fn text(p: &Path) -> String { p.to_string_lossy().into() }
fn took(s: &Said) -> String { std::mem::take(&mut *s.lock().unwrap()).join("\n") }
fn err(c: &Arc<Core>, name: &str, a: Value) -> String { run(c, Who::User, name, &a).expect_err(name) }
fn open(c: &Arc<Core>, f: &Path) -> String { ok(c, "open_recording", json!({ "screen": f })) }
fn title(c: &Arc<Core>) -> Option<String> { c.project().unwrap().title }
fn mode(p: &Path, m: u32) { fs::set_permissions(p, fs::Permissions::from_mode(m)).unwrap(); }
/// 저장된 편집 파일들의 이름
fn saves(d: &Path) -> Vec<String> { let mut v: Vec<String> = fs::read_dir(d.join("data/projects")).unwrap().flatten().map(|e| file_name(&e.path().to_string_lossy())).filter(|n| !n.ends_with(".jpg")).collect(); v.sort(); v }
/// 길이를 정한 영상 파일. 소리를 주면 그 소리도 넣는다.
fn film(c: &Core, to: &Path, seconds: f64, sound: Option<&Path>) {
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    let mut p = Project::new("project-film", None, seconds, 0.0);
    p.clips = Some(vec![Clip { id: "a".into(), path: c.engine.blank("#336699").unwrap(), face: None, start: 0.0, end: seconds, offset: None, volume: None, voice: None, cams: vec![] }]);
    p.canvas = Some(vec![128, 72]);
    if let Some(s) = sound { let mut q = Proposal::manual(Kind::Sound, 0.0, seconds); q.path = Some(text(s)); p.proposals.push(q); }
    let part = to.with_extension("tmp.mp4");
    c.engine.export(&p, &text(&part), &|_| {}).unwrap();
    fs::rename(part, to).unwrap();
}
/// 2초씩 소리가 났다 멎었다 하는 소리 파일
fn wav(to: &Path, seconds: usize) {
    let (rate, mut r) = (16000usize, 1u32);
    let pcm: Vec<u8> = (0..rate * seconds).flat_map(|i| { r = r.wrapping_mul(1664525).wrapping_add(1013904223); (if i / rate % 4 < 2 { ((r >> 16) as i32 - 32768) as i16 / 4 } else { 0 }).to_le_bytes() }).collect();
    let mut d = b"RIFF".to_vec();
    d.extend((36 + pcm.len() as u32).to_le_bytes()); d.extend(b"WAVEfmt "); d.extend(16u32.to_le_bytes()); d.extend(1u16.to_le_bytes()); d.extend(1u16.to_le_bytes());
    d.extend((rate as u32).to_le_bytes()); d.extend((rate as u32 * 2).to_le_bytes()); d.extend(2u16.to_le_bytes()); d.extend(16u16.to_le_bytes()); d.extend(b"data"); d.extend((pcm.len() as u32).to_le_bytes()); d.extend(pcm);
    fs::write(to, d).unwrap();
}

/// 카메라 파일은 폴더마다 이름이 같다. 옮긴 녹화의 편집은 앱을 다시 켜도, 다른 하나를 버려도 제 것을 찾는다.
#[test]
fn 옮긴_녹화의_편집은_다시_켜도_이어진다() {
    let (c, _, dir) = begin("moved");
    let at = |p: &str| dir.join("recordings").join(p);
    for (f, n) in [("가/카메라/C0001.mov", "하나"), ("나/C0001.mov", "둘")] { video(&c, &at(f)); open(&c, &at(f)); ok(&c, "set_project", json!({ "name": n })); }
    // 첫 편집은 같은 이름의 다른 영상과 얼굴도 쓴다. 폴더째 옮기면 저마다 제자리의 것으로 이어져야 한다.
    for f in ["가/둘째/C0001.mov", "가/얼굴/C0001.mov"] { video(&c, &at(f)); }
    open(&c, &at("가/카메라/C0001.mov"));
    ok(&c, "add_clip", json!({ "path": at("가/둘째/C0001.mov"), "face": at("가/얼굴/C0001.mov") }));
    ok(&c, "close_project", json!({}));
    fs::rename(at("가"), at("옮긴 곳")).unwrap();
    let (new, said) = again(&dir);
    assert!(open(&new, &at("옮긴 곳/카메라/C0001.mov")).contains("옮긴 녹화로 보고") && took(&said).contains("예전 자리"));
    let files = |c: &Arc<Core>| c.project().unwrap().track().into_iter().flat_map(|k| [Some(k.path), k.face]).flatten().collect::<Vec<_>>();
    assert_eq!(files(&new), ["카메라", "둘째", "얼굴"].map(|f| text(&at(&format!("옮긴 곳/{f}/C0001.mov")))));
    assert_eq!((saves(&dir).len(), &saves(&dir)[1..]), (3, &["C0001.mov.1.bak".to_string(), "C0001.mov.json".into()][..]), "하던 파일을 그대로 쓰고 고치기 전의 것을 남긴다");
    // 둘째 녹화는 다른 디스크로 옮기고 사용자가 다시 이어 준다.
    let far = dir.join("다른 디스크/C0001.mov");
    fs::create_dir_all(far.parent().unwrap()).unwrap();
    fs::rename(at("나/C0001.mov"), &far).unwrap();
    ok(&new, "relink_project", json!({ "id": at("나/C0001.mov"), "folder": dir.join("다른 디스크") }));
    let find = |c: &Arc<Core>| { let v = [at("옮긴 곳/카메라/C0001.mov"), far.clone()].map(|f| { let r = open(c, &f); assert!(r.contains("저장된 편집"), "{r}"); title(c).unwrap() }); assert_eq!(projects::list(c).len(), 2); v };
    assert_eq!(find(&again(&dir).0), ["하나", "둘"], "다시 켜도");
    // 예전 자리에 새로 찍은 녹화는 제 편집을 따로 갖는다.
    video(&new, &at("가/카메라/C0001.mov"));
    let (new, _) = again(&dir);
    open(&new, &at("가/카메라/C0001.mov"));
    assert_eq!((title(&new), projects::list(&new).len()), (None, 3));
    // 이름만으로 자리를 정하던 파일이 사라져도 남은 것은 제 것을 찾는다.
    for id in [text(&far), text(&at("가/카메라/C0001.mov"))] { fs::remove_file(new.file(&id)).unwrap(); }
    let (new, _) = again(&dir);
    assert!(open(&new, &at("옮긴 곳/카메라/C0001.mov")).contains("저장된 편집") && title(&new).as_deref() == Some("하나"));
}

/// 이름만 같은 녹화를 열었다고 남의 편집을 가져오면, 그 편집의 자른 곳과 자막이 엉뚱한 영상에 놓이고 원래 것은 목록에서 사라진다.
#[test]
fn 이름만_같은_녹화는_제_편집을_갖는다() {
    let (c, said, dir) = begin("twins");
    let (a, b) = (dir.join("recordings/a/C0001.mp4"), dir.join("recordings/b/C0001.mp4"));
    film(&c, &a, 4.0, None);
    film(&c, &b, 3.0, None);
    open(&c, &a);
    ok(&c, "add_cut", json!({ "start": 1, "end": 2 }));
    ok(&c, "close_project", json!({}));
    let id = |c: &Arc<Core>| projects::list(c).iter().map(|p| p["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    // 디스크를 빼 두었을 뿐이면 없어진 것이 아니다. 길이까지 같아도 건드리지 않는다.
    let (f, away) = (c.file(&text(&a)), "/Volumes/duocut 없는 디스크/C0001.mp4");
    fs::write(&f, fs::read_to_string(&f).unwrap().replace(&text(&a), away)).unwrap();
    let was = fs::read(&f).unwrap();
    let (c, _) = again(&dir);
    assert_eq!(open(&c, &a), "열었습니다");
    assert!(c.project().unwrap().proposals.is_empty() && fs::read(&f).unwrap() == was && id(&c).contains(&away.to_string()));
    // 그 자리를 지금 볼 수 없는 것(권한이 없거나 네트워크가 끊겼다)도 없어진 것이 아니다.
    ok(&c, "add_cut", json!({ "start": 0, "end": 1 }));
    ok(&c, "close_project", json!({}));
    let same = dir.join("recordings/same/C0001.mp4");
    fs::create_dir_all(same.parent().unwrap()).unwrap();
    fs::copy(&a, &same).unwrap();
    mode(a.parent().unwrap(), 0);
    assert!(open(&c, &same) == "열었습니다" && c.project().unwrap().proposals.is_empty());
    mode(a.parent().unwrap(), 0o755);
    // 예전 파일이 정말 없어졌어도 길이가 다르면 다른 녹화다.
    fs::remove_file(&a).unwrap();
    assert_eq!(open(&c, &b), "열었습니다");
    assert!(c.project().unwrap().proposals.is_empty() && id(&c).len() == 4, "{:?}", id(&c));
    // 처음 연 녹화를 타임라인에서 뺀 편집은 그 녹화가 옮겨져도 상관이 없다.
    let (d, e) = (dir.join("recordings/d/C0002.mp4"), dir.join("recordings/e/C0002.mp4"));
    film(&c, &d, 2.0, None);
    open(&c, &d);
    ok(&c, "add_clip", json!({ "path": b }));
    let first = c.need().unwrap().track()[0].id.clone();
    ok(&c, "remove_clip", json!({ "id": first }));
    ok(&c, "close_project", json!({}));
    fs::create_dir_all(e.parent().unwrap()).unwrap();
    fs::rename(&d, &e).unwrap();
    assert_eq!(open(&c, &e), "열었습니다");
    assert_eq!((c.need().unwrap().duration < 2.5, id(&c).contains(&text(&d))), (true, true));
    // 손으로 이을 때도 편집에 쓴 데까지 없는 영상은 받지 않고, 있는 편집을 덮지 않는다.
    assert!(err(&c, "relink_project", json!({ "id": text(&a), "file": b })).contains("짧은 영상"));
    assert_eq!(took(&said), "");
}

/// 저장하지 못한 편집은 앱 안에만 있다. 알리고, 다시 해 보고, 그대로 닫거나 다른 것을 열지 않는다.
#[test]
fn 저장하지_못하면_알리고_버리지_않는다() {
    let (c, said, dir) = begin("unsaved");
    let (a, b, saves) = (dir.join("recordings/a.mov"), dir.join("recordings/b.mov"), dir.join("data/projects"));
    video(&c, &a); video(&c, &b);
    open(&c, &a);
    let cuts = |c: &Arc<Core>| Project::load(&fs::read(c.file(&text(&a))).unwrap()).unwrap().proposals.len();
    let cut = |t: f64| ok(&c, "add_cut", json!({ "start": t, "end": t + 1.0 }));
    cut(1.0);
    mode(&saves, 0o555);
    cut(3.0); cut(5.0);
    let t = took(&said);
    assert!(t.matches("저장하지 못했습니다").count() == 1 && t.contains("다시 저장"), "한 번만 알린다: {t}");
    assert!(c.view()["unsaved"].is_string() && cuts(&c) == 1);
    for (name, a) in [("save_project", json!({})), ("close_project", json!({})), ("open_recording", json!({ "screen": b })), ("new_project", json!({})), ("start_videos", json!({ "paths": [b] }))] { assert!(err(&c, name, a).contains("저장하지 못했습니다"), "{name}"); }
    assert_eq!((c.project().unwrap().proposals.len(), c.doing()), (3, Some("저장하지 못한 편집이 있는 상태".into())));
    // 까닭이 풀리면 다음에 고칠 때, 다시 저장을 누를 때, 닫거나 끌 때 저절로 저장된다.
    mode(&saves, 0o755);
    assert_eq!((c.doing(), cuts(&c), c.view()["unsaved"].is_null()), (None, 3, true));
    mode(&saves, 0o555); cut(7.0); mode(&saves, 0o755);
    ok(&c, "save_project", json!({}));
    assert_eq!(cuts(&c), 4);
    mode(&saves, 0o555); cut(9.0); mode(&saves, 0o755);
    open(&c, &b);
    assert_eq!((cuts(&c), c.view()["unsaved"].is_null()), (5, true));
    // 버리겠다고 했을 때만 버린다.
    open(&c, &a);
    mode(&saves, 0o555); cut(11.0);
    ok(&c, "close_project", json!({ "discard": true }));
    mode(&saves, 0o755);
    assert!(c.project().is_none() && c.doing().is_none() && cuts(&c) == 5);
    // 앱이 켜져 있는 동안 저장 폴더가 지워졌으면 다시 만든다.
    open(&c, &a);
    fs::remove_dir_all(&saves).unwrap();
    cut(13.0);
    assert_eq!(cuts(&c), 6);
    // 이름이 아주 긴 녹화도 저장된다. 앞부분이 같은 다른 녹화와 섞이지 않는다.
    let long = ["1", "2"].map(|n| dir.join("recordings").join("a".repeat(250) + n + ".mov"));
    for (f, n) in long.iter().zip(1..) { fs::copy(&a, f).unwrap(); open(&c, f); for i in 0..n { cut(i as f64 * 3.0); } }
    assert_eq!((long.map(|f| projects::load(&c, &text(&f)).unwrap().0.proposals.len()), c.doing()), ([1, 2], None));
    // 여러 곳에서 같은 파일을 한꺼번에 저장해도 모두 되고, 언제 읽어도 온전하다.
    let f = saves.join("함께.json");
    let all: Vec<_> = (0..4u8).map(|n| { let f = f.clone(); std::thread::spawn(move || for _ in 0..50 { prefs::write(&f, &vec![n; 100_000]).unwrap(); let d = fs::read(&f).unwrap(); assert!(d.len() == 100_000 && d.iter().all(|x| *x == d[0])); }) }).collect();
    for t in all { t.join().unwrap(); }
}

/// 더 새 버전이 저장한 것, 깨진 것, 잠깐 읽히지 않는 것을 말없이 줄이거나 덮어쓰지 않는다.
#[test]
fn 읽지_못한_내용을_덮어쓰지_않는다() {
    let (c, said, dir) = begin("kept");
    let at = |f: &str| dir.join("recordings").join(f);
    let json_of = |f: &str| dir.join("data/projects").join(format!("{f}.json"));
    for f in ["새것.mov", "깨짐.mov", "잠깐.mov", "보통.mov", "덧댐.mov"] { video(&c, &at(f)); }
    // 무엇이든 들어 있는 보통 편집은 다시 켜서 고쳐도 남길 것이 없다.
    open(&c, &at("보통.mov"));
    for (n, a) in [("split_clip", json!({ "at": 5 })), ("add_text", json!({ "text": "글", "start": 1, "end": 2 })), ("add_effect", json!({ "start": 1, "end": 3, "effect": "zoom" })), ("add_cut", json!({ "start": 7, "end": 8.123456789 })),
        ("set_layout", json!({ "start": 1, "end": 2, "layout": "faceFull" })), ("add_image", json!({ "path": at("덧댐.mov"), "start": 0.1, "end": 0.7 })), ("update_settings", json!({ "pipX": 0.3, "captionStyle": "bar", "silenceThresholdDB": -30 })), ("set_project", json!({ "name": "이름", "shape": "tall" }))] { ok(&c, n, a); }
    let was = c.need().unwrap();
    write_down(&c, &was, &[Heard { end: 3.0, words: vec![(1.0, 1.4, "말".into()), (1.5, 1.9, "둘".into())] }], true).unwrap();
    ok(&c, "undo", json!({})); ok(&c, "redo", json!({}));
    let (c, _) = again(&dir);
    open(&c, &at("보통.mov"));
    ok(&c, "add_cut", json!({ "start": 20, "end": 21 }));
    // 더 새 버전이 저장한 것: 읽은 만큼 열고, 원래 파일을 옆에 남긴다. 다음에 저장할 때마다 또 남기지는 않는다.
    let (c, said2) = again(&dir);
    open(&c, &at("새것.mov"));
    ok(&c, "add_cut", json!({ "start": 1, "end": 2 }));
    ok(&c, "close_project", json!({}));
    let mut v: Value = serde_json::from_slice(&fs::read(json_of("새것.mov")).unwrap()).unwrap();
    v["proposals"].as_array_mut().unwrap().push(json!({ "id": "x", "kind": "hologram", "status": "accepted", "origin": "manual", "start": 3, "end": 4, "note": "" }));
    fs::write(json_of("새것.mov"), v.to_string()).unwrap();
    open(&c, &at("새것.mov"));
    ok(&c, "add_cut", json!({ "start": 5, "end": 6 }));
    let t = took(&said2);
    assert!(t.contains("새것.mov.1.bak") && t.lines().count() == 1, "{t}");
    assert_eq!((fs::read_to_string(dir.join("data/projects/새것.mov.1.bak")).unwrap(), c.project().unwrap().proposals.len()), (v.to_string(), 2));
    // 깨진 것: 새로 시작하되 어느 파일인지 알리고 그 파일은 그대로 둔다. 시작 화면에도 이름이 나온다. 열어 본 적이 있어 앱이 그 자리를 알고 있어도 같다.
    open(&c, &at("깨짐.mov"));
    ok(&c, "close_project", json!({}));
    fs::write(json_of("깨짐.mov"), "{\"screenPath\":").unwrap();
    assert!(open(&c, &at("깨짐.mov")).contains("깨짐.mov.json") && took(&said2).contains("깨짐.mov.json"));
    ok(&c, "add_cut", json!({ "start": 5, "end": 6 }));
    assert_eq!((fs::read_to_string(json_of("깨짐.mov")).unwrap().as_str(), projects::broken(&c)), ("{\"screenPath\":", vec![json_of("깨짐.mov")]));
    // 앱이 켜져 있는 동안 사용자가 새로 생긴 파일을 지우고 예전 것을 되살렸으면 그것을 연다.
    ok(&c, "close_project", json!({}));
    fs::remove_file(c.file(&text(&at("깨짐.mov")))).unwrap();
    let mut p = Project::new(&text(&at("깨짐.mov")), None, 600.0, 0.0);
    p.title = Some("되살린 것".into());
    fs::write(json_of("깨짐.mov"), serde_json::to_vec(&p).unwrap()).unwrap();
    open(&c, &at("깨짐.mov"));
    assert_eq!((title(&c).as_deref(), projects::load(&c, &text(&at("깨짐.mov"))).unwrap().1), (Some("되살린 것"), json_of("깨짐.mov")));
    // 잠깐 읽히지 않는 것: 빈 편집으로 덮지 않게 열지 않는다. 앱이 그 파일을 이미 알고 있었든 아니든 같다.
    open(&c, &at("잠깐.mov"));
    ok(&c, "set_project", json!({ "name": "소중한 편집" }));
    ok(&c, "close_project", json!({}));
    for c in [c.clone(), again(&dir).0] {
        mode(&json_of("잠깐.mov"), 0);
        let n = saves(&dir).len();
        assert!(err(&c, "open_recording", json!({ "screen": at("잠깐.mov") })).contains("잠시 뒤") && c.project().is_none() && saves(&dir).len() == n);
        mode(&json_of("잠깐.mov"), 0o644);
        open(&c, &at("잠깐.mov"));
        assert_eq!(title(&c).as_deref(), Some("소중한 편집"));
        ok(&c, "close_project", json!({}));
    }
    assert_eq!((saves(&dir).iter().filter(|n| n.ends_with(".bak")).count(), took(&said).as_str()), (1, ""));
}

/// 얼굴 영상: 저절로 찾은 것이 깨졌으면 빼고 열고, 고른 것은 말없이 버리지 않는다.
#[test]
fn 얼굴을_고르고_바꾸고_뺀다() {
    let (c, said, dir) = begin("faces");
    let at = |f: &str| dir.join("recordings").join(f);
    for f in ["소개 화면.mov", "얼굴 하나.mov", "얼굴 둘.mov"] { video(&c, &at(f)); }
    fs::write(at("소개 얼굴.mov"), "영상이 아닌 것").unwrap();
    let s = at("소개 화면.mov");
    assert!(open(&c, &s).contains("빼고 열었습니다: 소개 얼굴.mov") && took(&said).contains("소개 얼굴.mov") && c.project().unwrap().face_path.is_none());
    assert!(err(&c, "open_recording", json!({ "screen": s, "face": at("소개 얼굴.mov") })).contains("소개 얼굴.mov"));
    // 열려 있는 것을 또 열어도 되돌리기 기록이 남는다.
    ok(&c, "split_clip", json!({ "at": 5 }));
    assert!(open(&c, &s).contains("이미 열려") && c.view()["canUndo"] == true);
    // 나눈 뒤에 얼굴을 골라 다시 열면 그 녹화의 조각마다 붙는다. 되돌릴 수 있다.
    let faces = |c: &Arc<Core>| c.project().unwrap().track().into_iter().map(|k| k.face.map(|f| file_name(&f))).collect::<Vec<_>>();
    ok(&c, "close_project", json!({}));
    for f in ["얼굴 하나.mov", "얼굴 둘.mov"] {
        assert!(ok(&c, "open_recording", json!({ "screen": s, "face": at(f) })).contains(f) && took(&said).contains(f));
        assert_eq!((faces(&c), c.project().unwrap().face_duration > 1.0), (vec![Some(f.to_string()); 2], true));
        ok(&c, "set_sync_offset", json!({ "seconds": 0.5 }));
        ok(&c, "close_project", json!({}));
    }
    ok(&c, "open_recording", json!({ "screen": s, "face": at("얼굴 하나.mov") }));
    assert_eq!(c.project().unwrap().sync_offset(), 0.0, "예전 얼굴에 맞춘 싱크는 버린다");
    ok(&c, "undo", json!({}));
    assert_eq!((faces(&c)[0].as_deref(), c.project().unwrap().sync_offset()), (Some("얼굴 둘.mov"), 0.5));
    ok(&c, "close_project", json!({}));
    took(&said);
    // 얼굴 파일이 없어지면 엔진이 전체를 만들지 못한다. 그렇다고 알리고, 얼굴을 빼면 다시 된다.
    fs::rename(at("얼굴 둘.mov"), dir.join("치움.mov")).unwrap();
    open(&c, &s);
    let shot = |c: &Arc<Core>| run(c, Who::User, "snapshot", &json!({ "time": 1 }));
    assert!(took(&said).contains("미리보기와 내보내기가 되지 않습니다: 얼굴 둘.mov") && shot(&c).is_err());
    ok(&c, "drop_face", json!({ "path": at("얼굴 둘.mov") }));
    assert!(shot(&c).is_ok() && faces(&c) == [None, None] && c.project().unwrap().face_path.is_none());
    // 자르지 않은 녹화에서 뺀 얼굴도, 다시 열 때 녹화 폴더의 짝이라고 저절로 붙지 않는다.
    for f in ["둘째 화면.mov", "둘째 얼굴.mov"] { video(&c, &at(f)); }
    open(&c, &at("둘째 화면.mov"));
    assert_eq!(faces(&c), [Some("둘째 얼굴.mov".to_string())]);
    // 녹화 목록에서 같은 녹화를 제 얼굴과 함께 또 넣으면, 맞춰 둔 싱크를 따른다.
    ok(&c, "set_sync_offset", json!({ "seconds": 0.25 }));
    ok(&c, "add_clip", json!({ "path": at("둘째 화면.mov"), "face": at("둘째 얼굴.mov") }));
    assert_eq!(c.view()["clips"].as_array().unwrap().iter().map(|k| k["faceOffset"].as_f64().unwrap()).collect::<Vec<_>>(), [0.25, 0.25]);
    ok(&c, "undo", json!({}));
    ok(&c, "drop_face", json!({ "path": at("둘째 얼굴.mov") }));
    ok(&c, "close_project", json!({}));
    open(&c, &at("둘째 화면.mov"));
    assert_eq!(faces(&c), [None]);
    open(&c, &s);
    // 얹은 그림이 없어진 것은 그것만 빠진다.
    ok(&c, "add_image", json!({ "path": at("얼굴 하나.mov"), "start": 1, "end": 2 }));
    ok(&c, "close_project", json!({}));
    fs::remove_file(at("얼굴 하나.mov")).unwrap();
    open(&c, &s);
    let t = took(&said);
    assert!(t.contains("빠진 채로 보입니다: 얼굴 하나.mov") && !t.contains("되지 않습니다") && shot(&c).is_ok(), "{t}");
}

/// 소스가 여럿인 녹화: 기본 장면이 한 번 생기고, 장면을 만들어 넣고, 구간마다 화면을 채울 소스와 작은 화면의 자리·바뀌는 시간을 정한다.
#[test]
fn 소스와_장면을_도구로_다룬다() {
    let (c, _said, dir) = begin("scenes");
    let at = |f: &str| dir.join("recordings").join(f);
    for f in ["강의 화면.mov", "강의 얼굴.mov", "모니터.mov", "옆.mov"] { video(&c, &at(f)); }
    open(&c, &at("강의 화면.mov"));
    let names = |c: &Arc<Core>| c.project().unwrap().scenes.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&c), ["화면 1 + 카메라 1", "화면 1", "카메라 1 크게"], "얼굴이 있는 새 편집에는 기본 장면이 생긴다");
    // 장면이 있으면 소스를 더 붙여도 건드리지 않는다. 이름과 '화면 영상'은 붙여 둔 소스에만 정한다.
    ok(&c, "add_camera", json!({ "path": at("모니터.mov"), "offset": 0 }));
    ok(&c, "add_camera", json!({ "path": at("옆.mov"), "offset": 0, "name": "옆" }));
    assert_eq!(names(&c).len(), 3);
    ok(&c, "edit_camera", json!({ "cam": 1, "screen": true }));
    let cams = |c: &Arc<Core>| c.view()["clips"][0]["cameras"].as_array().unwrap().iter().map(|x| format!("{} {} {}", x["number"], x["label"].as_str().unwrap(), x["screen"])).collect::<Vec<_>>();
    assert_eq!(cams(&c), ["0 카메라 1 false", "1 화면 2 true", "2 옆 false"]);
    ok(&c, "edit_camera", json!({ "cam": 1, "name": " 둘째 모니터 " }));
    assert_eq!(cams(&c)[1], "1 둘째 모니터 true");
    for (tool, a, why) in [("edit_camera", json!({ "cam": 0, "name": "나" }), "0번은 얼굴 영상"), ("edit_camera", json!({ "cam": 5, "screen": true }), "그런 카메라가 없습니다"), ("edit_camera", json!({ "name": "x" }), "cam"),
        ("set_layout", json!({ "start": 1, "end": 2, "layout": "pip", "main": 7 }), "7번 소스가 없습니다"), ("set_layout", json!({ "start": 1, "end": 2, "layout": "pip", "main": -1 }), "0 이상의 정수"), ("set_layout", json!({ "start": 1, "end": 2, "layout": "pip", "place": "어디" }), "place"),
        ("apply_scene", json!({}), "id나 name"), ("apply_scene", json!({ "name": "없는 장면" }), "그런 장면이 없습니다"), ("save_scene", json!({ "layout": "pip" }), "이름을 적어"), ("save_scene", json!({ "name": "x" }), "layout"), ("save_scene", json!({ "id": "x", "name": "y" }), "그런 장면이 없습니다"), ("remove_scene", json!({ "id": "x" }), "그런 장면이 없습니다")] { let e = err(&c, tool, a.clone()); assert!(e.contains(why), "{tool} {a}: {e}"); }
    // 기본 장면은 없는 것만 더한다: 화면마다, 화면과 카메라마다, 카메라마다.
    assert!(ok(&c, "default_scenes", json!({})).contains("5개"));
    let all = names(&c);
    assert!(all.len() == 8 && ["둘째 모니터", "화면 1 + 옆", "둘째 모니터 + 카메라 1", "둘째 모니터 + 옆", "옆 크게"].iter().all(|n| all.iter().any(|x| x == n)), "{all:?}");
    assert!(err(&c, "default_scenes", json!({})).contains("더 만들 기본 장면이 없습니다"));
    let listed: Value = serde_json::from_str(&ok(&c, "list_scenes", json!({}))).unwrap();
    assert!(listed.as_array().unwrap().len() == 8 && listed[0]["number"] == 1 && listed[0]["name"] == "화면 1 + 카메라 1" && listed[0]["layout"] == "pip", "{listed}");
    // 장면을 재생 위치부터 넣는다: 끝은 그 영상의 끝이거나, 직접 정해 둔 다음 구성의 앞이다. 넣어도 재생 위치는 그대로다.
    c.seek(10.0);
    assert!(ok(&c, "apply_scene", json!({ "name": "둘째 모니터 + 옆" })).contains("10.00~600.00초"));
    ok(&c, "set_layout", json!({ "start": 100, "end": 200, "layout": "screenOnly" }));
    c.seek(50.0);
    let big = c.project().unwrap().scenes.iter().find(|s| s.name == "옆 크게").unwrap().id.clone();
    assert!(ok(&c, "apply_scene", json!({ "id": big })).contains("50.00~100.00초"));
    assert!(ok(&c, "apply_scene", json!({ "id": big, "start": 400, "end": 410 })).contains("400.00~410.00초"));
    let segs = |c: &Arc<Core>| c.view()["segments"].as_array().unwrap().iter().map(|s| format!("{}~{} {} {} {}", s["start"], s["end"], s["layout"].as_str().unwrap(), s["main"], s["cam"])).collect::<Vec<_>>();
    assert_eq!(segs(&c), ["0.0~10.0 pip null 0", "10.0~50.0 pip 1 2", "50.0~100.0 faceFull null 2", "100.0~200.0 screenOnly null 0", "200.0~400.0 pip 1 2", "400.0~410.0 faceFull null 2", "410.0~600.0 pip 1 2"]);
    c.seek(600.0);
    assert!(err(&c, "apply_scene", json!({ "id": big })).contains("넣을 자리가 없습니다"));
    // 화면 구성에 직접 적는다. 범위를 넘는 값은 다듬고, 시작과 끝을 주지 않으면 재생 위치부터다.
    c.seek(300.0);
    ok(&c, "set_layout", json!({ "layout": "pip", "main": 1, "cam": 2, "place": "topLeft", "scale": 5, "fade": 9 }));
    let item = |c: &Arc<Core>| c.project().unwrap().proposals.into_iter().find(|q| q.kind == Kind::Layout && q.start == 300.0).unwrap();
    let q = item(&c);
    assert_eq!((q.end, q.main, q.cam, q.place, q.scale, q.fade), (400.0, Some(1), Some(2), Some(duocut_core::Place::TopLeft), Some(0.9), Some(2.0)));
    let seg = c.view()["segments"].as_array().unwrap().iter().find(|s| s["start"] == 300.0).cloned().unwrap();
    assert!(seg["main"] == 1 && seg["place"] == "topLeft" && seg["scale"] == 0.9 && seg["fade"] == 2.0, "{seg}");
    ok(&c, "update_layer", json!({ "id": q.id, "x": 0.3, "y": 2, "scale": 0.01, "main": 0, "fade": 0, "layout": "pip" }));
    let q = item(&c);
    assert_eq!((q.main, q.x, q.y, q.scale, q.fade, q.place.is_some()), (Some(0), Some(0.3), Some(1.0), Some(0.1), Some(0.0), true));
    ok(&c, "update_layer", json!({ "id": q.id, "place": "bottom" }));
    assert_eq!((item(&c).x, item(&c).y, item(&c).place), (None, None, Some(duocut_core::Place::Bottom)), "구석을 고르면 끌어 둔 자리는 지운다");
    ok(&c, "update_layer", json!({ "id": q.id, "clear": ["main", "fade", "scale", "place", "position"], "layout": "screenOnly" }));
    let q = item(&c);
    assert_eq!((q.main, q.fade, q.scale, q.place, q.layout), (None, None, None, None, Some(duocut_core::Layout::ScreenOnly)));
    assert!(err(&c, "update_layer", json!({ "id": q.id, "clear": ["모두"] })).contains("clear에 그런 이름은 없습니다") && err(&c, "update_layer", json!({ "id": q.id, "main": 6 })).contains("6번 소스가 없습니다"));
    // 바뀌는 모습: 아는 이름만 받고, 상태에도 나온다. 비우면 정하지 않은 것이 된다.
    ok(&c, "update_layer", json!({ "id": q.id, "transition": "dip", "fade": 1 }));
    assert_eq!((item(&c).transition.as_deref(), item(&c).fade), (Some("dip"), Some(1.0)));
    let v = c.view();
    assert!(v["segments"].as_array().unwrap().iter().any(|s| s["start"] == 300.0 && s["transition"] == "dip") && v["project"]["proposals"].as_array().unwrap().iter().any(|x| x["id"] == json!(q.id) && x["transition"] == "dip"));
    for (tool, a) in [("update_layer", json!({ "id": q.id, "transition": "wipe" })), ("set_layout", json!({ "layout": "pip", "transition": "wipe" })), ("save_scene", json!({ "name": "x", "layout": "pip", "transition": "" }))] { let e = err(&c, tool, a); assert!(e.contains("바뀌는 모습에 그런 이름은 없습니다") && e.contains("cross, dip, slide, cut"), "{tool}: {e}"); }
    ok(&c, "update_layer", json!({ "id": q.id, "clear": ["transition", "fade"] }));
    assert_eq!((item(&c).transition, item(&c).fade), (None, None));
    let cap = ok(&c, "add_text", json!({ "text": "글", "start": 1, "end": 2 }));
    let cap = cap.split("id ").nth(1).unwrap().trim_end_matches(')').to_string();
    assert!(err(&c, "update_layer", json!({ "id": cap, "transition": "dip" })).contains("화면 구성에만 쓸 수 있는 값입니다: transition"));
    assert!(err(&c, "update_layer", json!({ "id": cap, "main": 1 })).contains("화면 구성에만 쓸 수 있는 값입니다: main"));
    // 장면을 만들고, 고치고, 차례를 바꾸고, 지운다.
    let r = ok(&c, "save_scene", json!({ "name": " 내 장면 ", "layout": "pip", "main": 1, "cam": 2, "scale": 0.3, "x": 0.5, "y": 0.5, "fade": 0, "transition": "slide", "number": 1 }));
    let mine = r.split("id ").nth(1).unwrap().trim_end_matches(')').to_string();
    let sc = c.project().unwrap().scenes[0].clone();
    assert_eq!((sc.id.as_str(), sc.name.as_str(), sc.main, sc.cam, sc.scale, sc.x, sc.fade, sc.transition.as_deref()), (mine.as_str(), "내 장면", Some(1), Some(2), Some(0.3), Some(0.5), Some(0.0), Some("slide")));
    ok(&c, "save_scene", json!({ "id": mine, "name": "바꾼 장면", "clear": ["scale", "position", "transition"], "number": 3 }));
    assert_eq!(c.project().unwrap().scenes[2].transition, None);
    let sc = c.project().unwrap().scenes[2].clone();
    assert_eq!((sc.name.as_str(), sc.main, sc.scale, sc.x, sc.y, c.project().unwrap().scenes.len()), ("바꾼 장면", Some(1), None, None, None, 9));
    let told: Value = serde_json::from_str(&ok(&c, "get_state", json!({}))).unwrap();
    assert!(told["project"]["scenes"][2]["name"] == "바꾼 장면" && told["clips"][0]["cameras"][1]["screen"] == true && told["segments"].as_array().unwrap().iter().any(|s| s[0] == 10.0 && s[4] == 2 && s[5] == 1), "{told}");
    // 소스를 빼면 뒤 번호가 당겨진다: 구성과 장면에 적힌 main과 cam도 함께.
    ok(&c, "remove_camera", json!({ "cam": 1 }));
    let p = c.project().unwrap();
    let first = p.proposals.iter().find(|q| q.kind == Kind::Layout && q.start == 10.0).unwrap();
    assert_eq!((first.main, first.cam, p.scenes[2].main, p.scenes[2].cam), (None, Some(1), None, Some(1)));
    ok(&c, "remove_scene", json!({ "id": mine }));
    assert_eq!(c.project().unwrap().scenes.len(), 8);
    // 껐다 켜도 장면은 그대로고, 다 지운 장면이 다시 열 때 되살아나지 않는다.
    c.flush().unwrap();
    let (c2, _) = again(&dir);
    open(&c2, &at("강의 화면.mov"));
    assert_eq!(c2.project().unwrap().scenes, c.project().unwrap().scenes);
    for s in c2.project().unwrap().scenes { ok(&c2, "remove_scene", json!({ "id": s.id })); }
    c2.flush().unwrap();
    let (c3, _) = again(&dir);
    open(&c3, &at("강의 화면.mov"));
    assert!(c3.project().unwrap().scenes.is_empty() && !fs::read_to_string(c3.file(&text(&at("강의 화면.mov")))).unwrap().contains("\"scenes\""));
}
/// 소스마다 가득·작은 창·숨김을 고르고, 작은 화면을 여럿 띄운다. 화면을 채우는 것은 늘 하나다.
#[test]
fn 소스_하나의_모습만_도구로_바꾼다() {
    let (c, _said, dir) = begin("sources");
    let at = |f: &str| dir.join("recordings").join(f);
    for f in ["강의 화면.mov", "강의 얼굴.mov", "모니터.mov", "옆.mov"] { video(&c, &at(f)); }
    open(&c, &at("강의 화면.mov"));
    ok(&c, "add_camera", json!({ "path": at("모니터.mov"), "offset": 0 }));
    ok(&c, "add_camera", json!({ "path": at("옆.mov"), "offset": 0 }));
    ok(&c, "edit_camera", json!({ "cam": 1, "screen": true }));
    // 시간마다: 채우는 소스 | 작은 화면들. 0은 얼굴, x는 영상 자신이다.
    let look = |c: &Arc<Core>, t: f64| { let p = c.project().unwrap(); let g = p.segments().into_iter().find(|g| t >= g.start && t < g.end).unwrap(); let n = |x: Option<usize>| x.map_or("x".into(), |n| n.to_string());
        format!("{}|{}", n(if g.layout == duocut_core::Layout::FaceFull { Some(g.cam) } else { g.main }), p.windows_at(&g).iter().map(|w| n(w.src)).collect::<Vec<_>>().join(" ")) };
    assert_eq!(look(&c, 5.0), "x|0");
    assert!(ok(&c, "set_source", json!({ "start": 10, "end": 20, "src": 1, "show": "full" })).contains("소스를 바꿨습니다"));
    assert_eq!((look(&c, 5.0), look(&c, 15.0), look(&c, 25.0)), ("x|0".into(), "1|0".into(), "x|0".into()));
    ok(&c, "set_source", json!({ "start": 10, "end": 20, "src": 2, "show": "window", "place": "topLeft", "scale": 9 }));
    ok(&c, "set_source", json!({ "start": 10, "end": 20, "show": "window" }));
    assert_eq!(look(&c, 15.0), "1|0 2 x");
    let g = c.view()["segments"].as_array().unwrap().iter().find(|s| s["start"] == 10.0).cloned().unwrap();
    assert!(g["windows"].as_array().unwrap().len() == 2 && g["windows"][0]["src"] == 2 && g["windows"][0]["place"] == "topLeft" && g["windows"][0]["scale"] == 0.9 && g["windows"][1].get("src").is_none(), "{g}");
    let told: Value = serde_json::from_str(&ok(&c, "get_state", json!({}))).unwrap();
    assert!(told["segments"].as_array().unwrap().iter().any(|s| s[0] == 10.0 && s[5] == 1 && s[6].as_array().is_some_and(|l| l.len() == 2 && l[0]["src"] == 2)), "{told}");
    // 채우던 것을 숨기면 영상 자신이 채운다. 이미 그런 것은 바꾸지 않는다.
    ok(&c, "set_source", json!({ "start": 10, "end": 20, "src": 1, "show": "hidden" }));
    assert_eq!(look(&c, 15.0), "x|0 2");
    let was = c.project().unwrap();
    assert!(ok(&c, "set_source", json!({ "start": 10, "end": 20, "src": 1, "show": "hidden" })).contains("이미 그렇게") && c.project().unwrap() == was);
    for (a, why) in [(json!({ "start": 1, "end": 2, "src": 7, "show": "full" }), "7번 소스가 없습니다"), (json!({ "start": 1, "end": 2, "src": -1, "show": "full" }), "0 이상의 정수"), (json!({ "start": 1, "end": 2, "src": 1, "show": "크게" }), "show는 full, window, hidden"), (json!({ "start": 1, "end": 1, "src": 1, "show": "full" }), "구간이 너무 짧"), (json!({ "start": 1, "end": 2, "src": 1, "show": "window", "place": "어디" }), "place")] { let e = err(&c, "set_source", a.clone()); assert!(e.contains(why), "{a}: {e}"); }
    // 시작과 끝을 주지 않으면 재생 위치부터 다음 구성 앞까지다.
    c.seek(3.0);
    ok(&c, "set_source", json!({ "src": 0, "show": "full" }));
    assert_eq!((look(&c, 2.0), look(&c, 4.0), look(&c, 9.5), look(&c, 15.0)), ("x|0".into(), "0|".into(), "0|".into(), "x|0 2".into()));
    // 여러 개를 한 번에 적는다. 장면에도 적고, clear로 비운다.
    let many = json!([{ "src": 2 }, { "src": null, "x": 0.5, "y": 2 }]);
    ok(&c, "set_layout", json!({ "start": 30, "end": 40, "layout": "pip", "main": 1, "windows": many }));
    assert_eq!(look(&c, 35.0), "1|0 2 x");
    let q = c.project().unwrap().proposals.into_iter().find(|q| q.kind == Kind::Layout && q.start == 30.0).unwrap();
    assert_eq!(q.windows.iter().map(|w| (w.src, w.x, w.y)).collect::<Vec<_>>(), [(Some(2), None, None), (None, Some(0.5), Some(1.0))]);
    ok(&c, "update_layer", json!({ "id": q.id, "windows": [{ "src": 2, "place": "top" }] }));
    assert_eq!(look(&c, 35.0), "1|0 2");
    ok(&c, "update_layer", json!({ "id": q.id, "clear": ["windows"] }));
    assert_eq!(look(&c, 35.0), "1|0");
    let sid = ok(&c, "save_scene", json!({ "name": "모두", "layout": "faceFull", "windows": many })).split("id ").nth(1).unwrap().trim_end_matches(')').to_string();
    ok(&c, "apply_scene", json!({ "id": sid, "start": 50, "end": 60 }));
    assert_eq!(look(&c, 55.0), "0|2 x");
    for (a, why) in [(json!([{ "src": 9 }]), "9번 소스가 없습니다"), (json!([{ "src": 1 }, { "src": 1 }]), "서로 다른 소스"), (json!("x"), "windows"), (json!([{ "src": 0 }, { "src": 1 }, { "src": 2 }, { "src": 3 }, {}]), "4개까지")] { let e = err(&c, "set_layout", json!({ "start": 1, "end": 2, "layout": "pip", "windows": a })); assert!(e.contains(why), "{a}: {e}"); }
    // 1번 소스를 빼면 작은 화면의 번호도 당겨진다.
    ok(&c, "remove_camera", json!({ "cam": 1 }));
    assert_eq!((look(&c, 15.0), look(&c, 55.0)), ("x|0 1".into(), "0|1 x".into()));
    assert_eq!(c.project().unwrap().scenes.iter().find(|x| x.id == sid).unwrap().windows.iter().map(|w| w.src).collect::<Vec<_>>(), [Some(1), None]);
    // 소스가 하나뿐인 영상에서는 바꿀 것이 없다.
    video(&c, &at("혼자.mov"));
    open(&c, &at("혼자.mov"));
    assert!(err(&c, "set_source", json!({ "start": 1, "end": 2, "show": "full" })).contains("소스가 하나뿐"));
}
/// 카메라 여러 대로 찍은 녹화: 붙이고, 구간마다 고르고, 빼고, 파일이 없어지면 알리고 다시 잇는다.
#[test]
fn 카메라를_붙이고_고르고_뺀다() {
    let (c, said, dir) = begin("cams");
    let at = |f: &str| dir.join("recordings").join(f);
    for f in ["강의 화면.mov", "강의 얼굴.mov", "옆.mov", "위.mov"] { video(&c, &at(f)); }
    let s = at("강의 화면.mov");
    open(&c, &s);
    ok(&c, "split_clip", json!({ "at": 5 }));
    // 싱크를 주지 않으면 소리로 맞추고(소리 없는 영상이라 못 맞춘다), 같은 녹화를 나눈 조각에 모두 붙는다.
    let r = ok(&c, "add_camera", json!({ "path": at("옆.mov"), "name": " 옆 " }));
    assert!(r.contains("cam 1, 싱크 +0.000초") && r.contains("맞추지 못해"), "{r}");
    let second = c.project().unwrap().track()[1].id.clone();
    let r = ok(&c, "add_camera", json!({ "clip": second, "path": at("위.mov"), "offset": 0.5 }));
    assert!(r.contains("cam 2, 싱크 +0.500초") && !r.contains("못해"), "{r}");
    let cams = |c: &Arc<Core>| c.view()["clips"].as_array().unwrap().iter().map(|k| k["cameras"].as_array().unwrap().iter().map(|x| format!("{} {} {} {}", x["number"], x["name"].as_str().unwrap_or("-"), file_name(x["path"].as_str().unwrap()), x["offset"])).collect::<Vec<_>>().join(", ")).collect::<Vec<_>>();
    assert_eq!(cams(&c), ["0 - 강의 얼굴.mov 0.0, 1 옆 옆.mov 0.0, 2 - 위.mov 0.5"; 2]);
    // 잘못된 값은 받지 않는다.
    for (tool, a, why) in [("add_camera", json!({ "path": at("옆.mov") }), "이미"), ("add_camera", json!({ "path": at("강의 얼굴.mov") }), "이미"), ("add_camera", json!({ "path": at("없음.mov") }), "파일이 없습니다"), ("add_camera", json!({ "path": at("위.mov"), "clip": "x" }), "그런 영상이 없습니다"),
        ("set_layout", json!({ "start": 1, "end": 2, "layout": "pip", "cam": -1 }), "0 이상의 정수"), ("set_layout", json!({ "start": 1, "end": 2, "layout": "pip", "cam": 1.5 }), "0 이상의 정수"), ("set_layout", json!({ "start": 1, "end": 2, "layout": "pip", "cam": 3 }), "3번 카메라가 없습니다"),
        ("remove_camera", json!({ "cam": 3 }), "그런 카메라가 없습니다"), ("remove_camera", json!({}), "cam"), ("remove_camera", json!({ "cam": "둘" }), "0 이상의 정수")] { let e = err(&c, tool, a.clone()); assert!(e.contains(why), "{tool} {a}: {e}"); }
    // 구성과 함께 카메라를 고른다. 카메라만 바뀌어도 조각이 나뉘고, 조각과 구성 항목에 번호가 적힌다.
    ok(&c, "set_layout", json!({ "start": 1, "end": 3, "layout": "pip", "cam": 2 }));
    ok(&c, "set_layout", json!({ "start": 3, "end": 4, "layout": "faceFull", "cam": 1 }));
    let segs = |c: &Arc<Core>| c.view()["segments"].as_array().unwrap().iter().map(|s| format!("{}~{} {} {}", s["start"], s["end"], s["layout"].as_str().unwrap(), s["cam"])).collect::<Vec<_>>();
    assert_eq!(segs(&c), ["0.0~1.0 pip 0", "1.0~3.0 pip 2", "3.0~4.0 faceFull 1", "4.0~5.0 pip 0", "5.0~600.0 pip 0"]);
    let picked = |c: &Arc<Core>| c.view()["project"]["proposals"].as_array().unwrap().iter().filter(|q| q["kind"] == "layout").map(|q| q["cam"].clone()).collect::<Vec<_>>();
    assert_eq!(picked(&c), [json!(2), json!(1)]);
    let told: Value = serde_json::from_str(&ok(&c, "get_state", json!({}))).unwrap();
    assert!(told["clips"][0]["cameras"][2]["number"] == 2 && told["project"]["proposals"][0]["cam"] == 2, "{told}");
    let id = c.project().unwrap().proposals.iter().find(|q| q.kind == Kind::Layout).unwrap().id.clone();
    assert!(err(&c, "update_layer", json!({ "id": id, "cam": 7 })).contains("7번 카메라가 없습니다"));
    ok(&c, "update_layer", json!({ "id": id, "cam": 0 }));
    assert_eq!((picked(&c), &segs(&c)[..2]), (vec![Value::Null, json!(1)], &["0.0~3.0 pip 0".to_string(), "3.0~4.0 faceFull 1".to_string()][..]));
    ok(&c, "update_layer", json!({ "id": id, "cam": 2 }));
    ok(&c, "add_cut", json!({ "start": 7, "end": 8 }));
    let cut = c.project().unwrap().proposals.iter().find(|q| q.kind == Kind::Cut).unwrap().id.clone();
    assert!(err(&c, "update_layer", json!({ "id": cut, "cam": 1 })).contains("화면 구성에만"));
    let shot = |c: &Arc<Core>| run(c, Who::User, "snapshot", &json!({ "time": 2 }));
    shot(&c).unwrap();
    // 카메라를 빼면 그것을 고른 구성은 얼굴 영상으로 돌아가고, 뒤의 카메라는 번호가 당겨진다. 되돌릴 수 있다.
    ok(&c, "remove_camera", json!({ "cam": 1 }));
    assert_eq!((cams(&c), picked(&c)), (vec!["0 - 강의 얼굴.mov 0.0, 1 - 위.mov 0.5".to_string(); 2], vec![json!(1), Value::Null]));
    ok(&c, "undo", json!({}));
    assert_eq!(picked(&c), [json!(2), json!(1)]);
    // 카메라 파일이 없어지면 얼굴 영상이 없어졌을 때처럼 알리고, 시작 화면에서 다시 이을 수 있다.
    ok(&c, "close_project", json!({}));
    took(&said);
    fs::create_dir_all(dir.join("새곳")).unwrap();
    fs::rename(at("위.mov"), dir.join("새곳/위.mov")).unwrap();
    assert_eq!(projects::list(&c)[0]["lost"], json!([at("위.mov")]));
    open(&c, &s);
    assert!(took(&said).contains("카메라 영상을 찾을 수 없어 미리보기와 내보내기가 되지 않습니다: 위.mov") && shot(&c).is_err());
    ok(&c, "close_project", json!({}));
    ok(&c, "relink_project", json!({ "id": text(&s), "folder": dir.join("새곳") }));
    open(&c, &s);
    assert!(took(&said).is_empty() && cams(&c)[0].contains("2 - 위.mov 0.5") && c.project().unwrap().track()[1].cams[1].path == text(&dir.join("새곳/위.mov")) && shot(&c).is_ok());
    // 얼굴 영상(0번)을 빼면 첫 카메라가 얼굴 노릇을 한다.
    ok(&c, "remove_camera", json!({ "cam": 0 }));
    assert_eq!((cams(&c)[0].as_str(), &segs(&c)[..2]), ("1 옆 옆.mov 0.0, 2 - 위.mov 0.5", &["0.0~1.0 pip 1".to_string(), "1.0~3.0 pip 2".to_string()][..]));
    // AI에게 주는 도구 목록에 있고, 상태만 보는 도구가 아니다.
    for t in ["add_camera", "remove_camera"] { assert!(list().iter().any(|x| x.name == t) && !crate::tools::READS.contains(&t)); }
}

/// 같은 자리의 파일이 바뀌거나 나중에 생기면, 앱을 다시 켜지 않아도 새로 읽는다.
#[test]
fn 바뀐_파일은_다시_읽는다() {
    let (c, said, dir) = begin("changed");
    let (a, b) = (dir.join("recordings/C0001.mp4"), dir.join("recordings/이어 붙인 것.mp4"));
    film(&c, &a, 3.0, None);
    film(&c, &b, 2.0, None);
    open(&c, &a);
    ok(&c, "add_clip", json!({ "path": b }));
    let pics = |c: &Arc<Core>, f: &Path| c.media().unwrap()["pics"][text(f)].as_array().map_or(0, Vec::len);
    assert!(pics(&c, &a) > 0 && pics(&c, &b) > 0);
    // 디스크를 뺐다 다시 끼운 것처럼
    fs::rename(&b, dir.join("치움.mp4")).unwrap();
    assert_eq!(pics(&c, &b), 0);
    fs::rename(dir.join("치움.mp4"), &b).unwrap();
    assert!(pics(&c, &b) > 0);
    // 메모리 카드를 비우고 다시 찍어 같은 이름의 다른 파일이 들어왔다. 무언가 해 둔 편집은 맞는지 보라고 알리고, 손대지 않은 편집은 새 길이를 따르기만 한다.
    ok(&c, "close_project", json!({}));
    took(&said);
    film(&c, &a, 5.0, None);
    open(&c, &a);
    let t = took(&said);
    assert!(t.contains("3.0초에서 5.0초로") && t.contains("확인해 주세요") && (c.project().unwrap().duration - 5.0).abs() < 0.2, "{t}");
    open(&c, &b);
    for (len, want) in [(4.0, "새 길이에 맞췄습니다"), (2.5, "확인해 주세요")] {
        ok(&c, "close_project", json!({}));
        film(&c, &b, len, None);
        open(&c, &b);
        let t = took(&said);
        assert!(t.contains(want) && (c.project().unwrap().duration - len).abs() < 0.1 && (c.view()["clips"][0]["fileLength"].as_f64().unwrap() - len).abs() < 0.1, "{t}");
        ok(&c, "add_cut", json!({ "start": 0, "end": 0.5 }));
    }
}

/// 받아쓰기는 오래 걸리고 돈이 들 수 있다. 그 사이에 영상을 옮기거나 닫아도 버리지 않고 제자리에 넣는다.
#[test]
fn 받아쓴_것은_버리지_않는다() {
    let (c, _, dir) = begin("words");
    let (a, b) = (dir.join("recordings/a.mov"), dir.join("recordings/b.mov"));
    video(&c, &a); video(&c, &b);
    open(&c, &a);
    let was = c.need().unwrap();
    let heard = [Heard { end: 3.0, words: vec![(1.0, 1.4, "앞".into())] }, Heard { end: 13.0, words: vec![(11.0, 11.4, "뒤".into()), (11.5, 11.9, "말".into())] }];
    let words = |p: &Project| p.tokens().into_iter().filter(|t| !t.is_pause()).map(|t| (t.text, (t.start * 10.0).round() as i32)).collect::<Vec<_>>();
    let lines = |p: &Project| p.proposals.iter().filter(|q| q.kind == Kind::Caption).map(|q| (q.text.clone().unwrap(), (q.start * 10.0).round() as i32)).collect::<Vec<_>>();
    let w = |v: &[(&str, i32)]| v.iter().map(|x| (x.0.to_string(), x.1)).collect::<Vec<_>>();
    // 소리 크기만 바꾼 것은 시간이 그대로다.
    let first = was.track()[0].id.clone();
    ok(&c, "edit_clip", json!({ "id": first, "volume": 0.5 }));
    assert_eq!(write_down(&c, &was, &heard, false).unwrap(), "대본을 만들었습니다 (단어 3개)");
    assert_eq!((words(&c.need().unwrap()), c.need().unwrap().track()[0].volume), (w(&[("앞", 10), ("뒤", 110), ("말", 115)]), Some(0.5)));
    ok(&c, "undo", json!({}));
    // 10초에서 나눠 뒷부분을 앞으로 옮겼다.
    ok(&c, "split_clip", json!({ "at": 10 }));
    let last = c.need().unwrap().track()[1].id.clone();
    ok(&c, "move_clip", json!({ "id": last, "index": 0 }));
    let len = c.need().unwrap().track()[0].length();
    assert!(write_down(&c, &was, &heard, true).unwrap().contains("자막 2개를 만들었습니다. 그 사이에 바뀐"));
    let p = c.need().unwrap();
    assert_eq!((words(&p), lines(&p)), (w(&[("뒤", 10), ("말", 15), ("앞", (len * 10.0).round() as i32 + 10)]), w(&[("뒤 말", 10), ("앞", (len * 10.0).round() as i32 + 10)])));
    // 닫고 다른 것을 열었다. 열린 것은 그대로고 맡긴 편집에 들어간다.
    ok(&c, "undo", json!({}));
    open(&c, &b);
    assert!(write_down(&c, &was, &heard, true).unwrap().contains("닫은 'a'"));
    assert!(c.need().unwrap().words.is_none());
    open(&c, &a);
    assert_eq!(lines(&c.need().unwrap()).len(), 2);
}

/// 대본이 있으면 다시 듣지 않고 그 글로 자막을 만든다. 고친 단어도 그대로 들어가고, 나중에 붙인 영상만 듣는다.
#[test]
fn 대본의_글로_자막을_만든다() {
    let (c, _, dir) = begin("script-captions");
    let (a, b, s) = (dir.join("recordings/a.mp4"), dir.join("recordings/b.mp4"), dir.join("소리.wav"));
    wav(&s, 12);
    film(&c, &a, 12.0, Some(&s)); film(&c, &b, 6.0, Some(&s));
    open(&c, &a);
    // 키가 없는 곳에 받아쓰기를 맡겨 두면, 들으러 갈 때마다 그 까닭으로 멈춘다.
    lock(&c.ai).choose(duocut_ai::config::Job::Speech, duocut_ai::Provider::Elevenlabs).unwrap();
    let deaf = || { let e = err(&c, "auto_captions", json!({})); assert!(e.contains("키"), "{e}"); };
    deaf();
    let lines = || { let p = c.need().unwrap(); let mut v: Vec<_> = p.proposals.iter().filter(|q| q.kind == Kind::Caption).map(|q| ((q.start * 10.0).round() as i32, q.text.clone().unwrap())).collect(); v.sort(); v };
    let line = |t, s: &str| (t, s.to_string());
    write_down(&c, &c.need().unwrap(), &[Heard { end: 2.0, words: vec![(0.2, 0.6, "사진".into()), (0.7, 1.2, "정리암".into())] }, Heard { end: 6.0, words: vec![(4.1, 4.5, "음".into()), (4.6, 5.2, "열어요".into())] }], false).unwrap();
    let find = |t: &str| c.need().unwrap().tokens().iter().position(|x| x.text == t).unwrap();
    ok(&c, "fix_word", json!({ "index": find("정리암"), "text": "정리함" }));
    // 8초부터 2초 동안은 소리가 있지만 글이 없다. 짧아서 알리지 않는다.
    for _ in 0..2 { assert_eq!(ok(&c, "auto_captions", json!({})), "자막 2개를 만들었습니다"); }
    assert_eq!(lines(), [line(2, "사진 정리함"), line(41, "음 열어요")]);
    ok(&c, "cut_words", json!({ "ranges": [[find("음"), find("음")]] }));
    ok(&c, "auto_captions", json!({}));
    assert!(c.need().unwrap().spoken_layers().iter().any(|q| q.text.as_deref() == Some("열어요")), "지운 말은 자막에서도 빠진다");
    // 목록에도 영상에 나오는 그대로 보인다. 그 글을 고쳐도 지운 말은 남아 있어서 되살리면 돌아온다.
    let row = || { let v = c.view(); let q = v["project"]["proposals"].as_array().unwrap().iter().rfind(|q| q["kind"] == "caption").unwrap().clone(); (q["id"].as_str().unwrap().to_string(), q["text"].as_str().unwrap().to_string(), q["gone"] == true) };
    let (id, shown, gone) = row();
    assert_eq!((shown.as_str(), gone), ("열어요", false));
    ok(&c, "update_layer", json!({ "id": id, "text": "문이 열어요" }));
    assert_eq!((row().1.as_str(), lines()), ("문이 열어요", vec![line(2, "사진 정리함"), line(41, "음 문이 열어요")]));
    ok(&c, "undo", json!({}));
    ok(&c, "cut_words", json!({ "ranges": [[find("열어요"), find("열어요")]] }));
    let (_, shown, gone) = row();
    assert_eq!((shown.as_str(), gone), ("음 열어요", true), "통째로 지워진 자막은 표시만 한다");
    ok(&c, "undo", json!({}));
    // 나중에 붙인 영상은 들어야 한다. 듣고 나면(말이 없었어도) 다시 듣지 않고, 전에 고친 단어도 남아 있다.
    ok(&c, "add_clip", json!({ "path": b }));
    deaf();
    let was = c.need().unwrap();
    let said = Heard { end: was.duration, words: was.tokens().into_iter().filter(|t| !t.is_pause()).map(|t| (t.start, t.end, "틀리게 들은 말".into())).collect() };
    write_down(&c, &was, &[Heard { end: 14.0, words: vec![(12.3, 12.9, "둘째".into())] }, said], true).unwrap();
    assert_eq!(lines(), [line(2, "사진 정리함"), line(41, "음 열어요"), line(123, "둘째")]);
    let r = ok(&c, "auto_captions", json!({}));
    assert!(r.starts_with("자막 3개를 만들었습니다. 소리가 있지만 대본에 글이 없는 곳이 4초쯤"), "{r}");
    assert_eq!(lines().len(), 3);
}

/// 옮긴 파일 다시 잇기: 이름만 같다고 아무것이나 잇지 않고, 이름을 바꾼 파일은 직접 고르게 한다.
#[test]
fn 파일을_다시_잇는다() {
    let (c, _, dir) = begin("relink");
    let at = |f: &str| dir.join(f);
    // 두 카메라의 이름이 같은 영상과, 이름을 바꿀 영상
    for (f, n) in [("recordings/cam1/C0001.mp4", 3.0), ("recordings/cam2/C0001.mp4", 2.0), ("recordings/cam2/끝.mp4", 2.5)] { film(&c, &at(f), n, None); }
    let id = text(&at("recordings/cam1/C0001.mp4"));
    open(&c, Path::new(&id));
    for f in ["cam2/C0001.mp4", "cam2/끝.mp4"] { ok(&c, "add_clip", json!({ "path": at("recordings").join(f) })); }
    ok(&c, "add_image", json!({ "path": at("recordings/cam2/끝.mp4"), "start": 0, "end": 1 }));
    ok(&c, "close_project", json!({}));
    let lost = |id: &str| projects::list(&c).iter().find(|p| p["id"] == id).map(|p| (p["lost"].as_array().unwrap().len(), p["gone"] == true));
    assert_eq!(lost(&id), Some((0, false)));
    fs::rename(at("recordings"), at("옛것")).unwrap();
    fs::create_dir_all(at("recordings")).unwrap();
    assert_eq!(lost(&id), Some((3, true)));
    // 이름이 같은 파일이 둘 있고 어느 쪽도 원래 폴더의 이름이 아니면 고르지 않고 알린다.
    for d in ["여럿/x", "여럿/y"] { fs::create_dir_all(at(d)).unwrap(); fs::copy(at("옛것/cam1/C0001.mp4"), at(d).join("C0001.mp4")).unwrap(); }
    let e = err(&c, "relink_project", json!({ "id": id, "folder": at("여럿") }));
    assert!(e.contains("여럿이라") && e.contains('x') && e.contains('y') && lost(&id).unwrap().0 == 3, "{e}");
    // 폴더의 이름까지 같은 쪽으로 잇는다. 이름을 바꾼 파일은 남는다.
    fs::rename(at("옛것/cam2/끝.mp4"), at("옛것/cam2/새 이름.mp4")).unwrap();
    fs::rename(at("옛것"), at("새것")).unwrap();
    // 이어 보기 전에 새 자리의 녹화를 열어 본 적이 있어도, 거기서 아무것도 하지 않았으면 방해가 되지 않는다.
    let new = text(&at("새것/cam1/C0001.mp4"));
    { let p = Project::new(&new, None, 3.0, 0.0); fs::write(at("data/projects/빈것.json"), serde_json::to_vec(&p).unwrap()).unwrap(); }
    let r = ok(&c, "relink_project", json!({ "id": id, "folder": at("새것") }));
    assert!(r.contains("파일 2개") && r.contains("아직 잇지 못한 것: 끝.mp4"), "{r}");
    assert!(lost(&id).is_none() && lost(&new) == Some((1, false)) && !at("data/projects/빈것.json").exists());
    // 짧은 영상이나 다른 종류는 받지 않고, 이름이 달라도 고른 파일로 잇는다.
    let gone = text(&at("recordings/cam2/끝.mp4"));
    film(&c, &at("새것/짧은 것.mp4"), 1.0, None);
    assert!(err(&c, "relink_project", json!({ "id": new, "file": at("새것/짧은 것.mp4"), "lost": gone })).contains("짧은 영상"));
    assert!(ok(&c, "relink_project", json!({ "id": new, "file": at("새것/cam2/새 이름.mp4"), "lost": gone })).contains("파일 1개"));
    assert_eq!(lost(&new), Some((0, false)));
    open(&c, Path::new(&new));
    assert_eq!(c.need().unwrap().track().into_iter().map(|k| k.path).collect::<Vec<_>>(), ["cam1/C0001.mp4", "cam2/C0001.mp4", "cam2/새 이름.mp4"].map(|f| text(&at("새것").join(f))));
    // 처음 연 녹화를 타임라인에서 뺐으면 그 파일을 지워도 열린다.
    let first = c.need().unwrap().track()[0].id.clone();
    ok(&c, "remove_clip", json!({ "id": first }));
    ok(&c, "close_project", json!({}));
    fs::remove_file(&new).unwrap();
    assert_eq!(lost(&new), Some((0, false)));
    ok(&c, "open_project", json!({ "id": new }));
    assert_eq!(c.need().unwrap().track().len(), 2);
    ok(&c, "close_project", json!({}));
    let o = answer(&c, Who::Outside, "open_project", &json!({ "id": new }));   // AI가 열 때도 같다
    assert!(!o.error && c.need().unwrap().track().len() == 2, "{}", o.text);
    ok(&c, "close_project", json!({}));
    assert!(answer(&c, Who::Outside, "open_project", &json!({ "id": at("recordings/없는 것.mp4") })).text.contains("파일이 없습니다"));
    // 복제: 첫 영상의 디스크가 빠져 있으면 크기를 짐작해 적지 않는다.
    ok(&c, "close_project", json!({}));
    let copy = |c: &Arc<Core>| { projects::load(c, &projects::duplicate(c, &new).unwrap()).unwrap().0.canvas };
    assert_eq!(copy(&c), Some(vec![128, 72]));
    fs::rename(at("새것"), at("치움")).unwrap();
    assert_eq!(copy(&c), None);
}

/// 녹화 폴더에 하위 폴더와 파일이 많아도 새것부터, 빠르게, 무엇을 뺐는지와 함께 준다.
#[test]
fn 큰_녹화_폴더() {
    let (c, _, dir) = begin("many");
    let r = dir.join("recordings");
    let age = |f: &Path, days: u64| fs::File::open(f).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(days * 86400)).unwrap();
    // 이름 순서와 시간 순서가 거꾸로인 폴더 60개에 영상 100개씩. 이름으로 고르면 새 폴더가 빠진다.
    for d in 0..60u64 {
        let f = r.join(format!("{d:02}"));
        fs::create_dir_all(&f).unwrap();
        for n in 0..100 { let v = f.join(format!("2026-01-{:02} 03-{:02}-{:02}{}.mov", d % 28 + 1, n / 2 % 60, d, if n % 2 == 0 { "" } else { " 얼굴" })); fs::write(&v, b"").unwrap(); age(&v, 60 - d); }
        age(&f, 60 - d);
    }
    let t = Instant::now();
    let v = c.recorded();
    let ms = t.elapsed().as_millis();
    let list = v["recordings"].as_array().unwrap();
    println!("영상 6000개 가운데 40폴더: {ms}ms");
    assert_eq!((list.len(), &v["more"], &v["folders"], &list[0]["folder"], &v["folderMissing"]), (300, &json!(1700), &json!(20), &json!("59"), &json!(false)));
    assert!(list.iter().all(|x| x["face"].as_str().is_some_and(|f| Path::new(f).parent() == Path::new(x["screen"].as_str().unwrap()).parent())), "얼굴은 같은 폴더의 것");
    assert!(ms < 10_000, "{ms}ms");
    // 연 것은 가장 최근에 바뀐 40개다.
    let one: Vec<String> = (0..60).map(|d| text(&r.join(format!("{d:02}/2026-01-{:02} 03-00-{d:02}.mov", d % 28 + 1)))).collect();
    assert_eq!(c.partners(&one).iter().map(Option::is_some).collect::<Vec<_>>(), (0..60).map(|d| d >= 20).collect::<Vec<_>>());
    // 여러 영상의 짝도 한 번에 찾는다.
    let some: Vec<String> = list.iter().take(200).map(|x| x["screen"].as_str().unwrap().to_string()).collect();
    let t = Instant::now();
    assert!(c.partners(&some).iter().all(Option::is_some) && t.elapsed().as_millis() < 10_000, "{:?}", t.elapsed());
    // 폴더를 찾을 수 없는 것과 비어 있는 것은 다르다.
    lock(&c.prefs).recordings = Some(dir.join("빠진 디스크"));
    assert_eq!((c.recorded()["folderMissing"].clone(), c.scan().len()), (json!(true), 0));
}

/// 앱을 켤 때: 쓸 수 없는 폴더면 까닭을 알고, 깨진 설정은 남겨 두고 시작한다.
#[test]
fn 켤_수_없으면_까닭을_안다() {
    let (_, _, dir) = begin("start");
    let data = dir.join("자료");
    let (at, _key) = prefs::home_in(data.clone()).unwrap();
    assert!(at == data && data.join("projects").is_dir());
    fs::write(dir.join("파일"), "x").unwrap();
    mode(&data, 0o555);
    fs::remove_file(data.join("lock")).unwrap_err();
    for bad in [dir.join("파일/안"), data.join("안")] { let e = prefs::home_in(bad.clone()).unwrap_err(); assert!(e.contains("쓸 수 없습니다") && e.contains(&text(&bad)), "{e}"); }
    mode(&data, 0o755);
    // 값의 종류가 다른 설정도 읽지 못한 것이다. 멀쩡한 것은 건드리지 않는다.
    for (f, t) in [("settings.json", r#"{"language":3}"#), ("ai.json", "{"), ("hidden.json", "[]"), ("projects/a.json", "{")] { fs::write(data.join(f), t).unwrap(); }
    let mut bad = prefs::damaged(&data).unwrap();
    bad.sort();
    assert_eq!((bad, prefs::damaged(&data).unwrap().len()), (vec!["ai.json".to_string(), "settings.json".into()], 0));
    assert_eq!((fs::read_to_string(data.join("settings.1.bak")).unwrap().as_str(), data.join("settings.json").exists(), data.join("hidden.json").exists(), data.join("projects/a.json").exists()), (r#"{"language":3}"#, false, true, true));
    // 지금만 읽지 못하는 것은 깨진 것이 아니다. 켜면 처음 값으로 덮어쓰게 되므로 까닭을 알리고 켜지 않는다.
    mode(&data.join("hidden.json"), 0);
    assert!(prefs::damaged(&data).unwrap_err().contains("hidden.json") && data.join("hidden.json").exists());
    // 비워 둔 환경 변수는 없는 것이다.
    std::env::set_var("DUOCUT_STATE_TEST", "");
    assert_eq!(prefs::env_dir("DUOCUT_STATE_TEST"), None);
}

/// 예전 맥 앱(DuoCut 1)의 편집은 읽기만 한다. 목록에서 지운 것을 되살리지 않는다.
#[test]
fn 예전_앱의_편집() {
    let (c, _, dir) = begin("old");
    let (a, b, old) = (dir.join("recordings/a/C0001.mov"), dir.join("recordings/b/C0001.mov"), dir.join("예전"));
    video(&c, &a); video(&c, &b);
    fs::create_dir_all(&old).unwrap();
    let mut p = Project::new(&text(&a), None, 600.0, 0.0);
    p.title = Some("예전 편집".into());
    fs::write(old.join("C0001.mov.json"), serde_json::to_vec(&p).unwrap()).unwrap();
    lock(&c.files_of).old = old.clone();
    let names = || projects::list(&c).iter().map(|p| p["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(), ["예전 편집"]);
    // 이름만 같은 다른 녹화는 그 편집을 잇지 않는다.
    assert_eq!(open(&c, &b), "열었습니다");
    ok(&c, "close_project", json!({}));
    assert!(ok(&c, "trash_project", json!({ "id": a })).contains("목록에서 지웠습니다"));
    assert!(names() == ["C0001"] && old.join("C0001.mov.json").exists());
    assert_eq!(open(&c, &a), "열었습니다");
    assert_eq!(title(&c), None);
}

/// 하나라도 쓸 수 없는 파일이 섞였으면 빈 프로젝트를 남기지 않고, 복사하다 만 파일도 남기지 않는다.
#[test]
fn 시작하지_못하면_아무것도_남기지_않는다() {
    let (c, _, dir) = begin("nothing");
    let (a, bad) = (dir.join("recordings/a.mov"), dir.join("recordings/깨짐.mov"));
    video(&c, &a);
    fs::write(&bad, "x").unwrap();
    fs::write(dir.join("recordings/깨짐.wav"), "x").unwrap();
    for (name, a) in [("start_videos", json!({ "paths": [a, bad] })), ("drop", json!({ "paths": [a, dir.join("recordings/깨짐.wav")] }))] { let e = err(&c, name, a); assert!(e.contains("깨짐") && c.project().is_none() && saves(&dir).is_empty(), "{name}: {e}"); }
    let kept = || fs::read_dir(dir.join("assets")).unwrap().count();
    // 읽을 수 없는 파일은 복사가 실패한다.
    mode(&bad, 0);
    assert!(err(&c, "keep", json!({ "paths": [bad] })).contains("깨짐.mov") && kept() == 0);
    ok(&c, "keep", json!({ "paths": [a] })); ok(&c, "keep", json!({ "paths": [a] }));
    assert!(kept() == 2 && dir.join("assets/a 2.mov").is_file());
    // 다 복사했지만 이름을 붙이지 못한 때: 번호를 붙이면 이름이 너무 길어진다.
    let long = dir.join("recordings").join("a".repeat(251) + ".mov");
    fs::copy(&a, &long).unwrap();
    ok(&c, "keep", json!({ "paths": [long] }));
    assert!(err(&c, "keep", json!({ "paths": [long] })).contains("복사하지 못했습니다") && kept() == 3);
}

/// 다시 다듬어도 사람이 정한 것(거른 자르기, 직접 맞춘 싱크)은 남고, 얼굴 영상에 소리가 없어도 나머지는 다듬는다.
#[test]
fn 자동_개선은_사람이_정한_것을_지킨다() {
    let (c, _, dir) = begin("improve");
    let (s, f, w) = (dir.join("recordings/말 화면.mp4"), dir.join("recordings/말 얼굴.mp4"), dir.join("소리.wav"));
    wav(&w, 12);
    film(&c, &s, 12.0, Some(&w));
    video(&c, &f);
    open(&c, &s);
    assert!(c.need().unwrap().face_path.is_some());
    let cuts = |c: &Arc<Core>| c.need().unwrap().proposals.into_iter().filter(|q| q.kind == Kind::Cut).collect::<Vec<_>>();
    let r = ok(&c, "auto_improve", json!({}));
    assert!(r.contains("싱크: ") && r.contains("자르기 제안") && cuts(&c).len() >= 2, "{r}");
    assert!(run(&c, Who::User, "auto_improve", &json!({ "features": ["sync"] })).is_err(), "싱크만 시켰으면 못 했다고 알린다");
    let q = cuts(&c)[0].clone();
    ok(&c, "review_proposals", json!({ "action": "reject", "ids": [q.id] }));
    ok(&c, "update_settings", json!({ "silencePad": 0.3 }));
    ok(&c, "auto_improve", json!({}));
    let now = cuts(&c);
    assert_eq!(now.iter().map(|x| x.status == Status::Rejected).collect::<Vec<_>>(), (0..now.len()).map(|i| i == 0).collect::<Vec<_>>());
    assert!(now[0].id != q.id && now[0].start > q.start, "새로 만든 것이다");
    // 직접 맞춘 싱크는 한꺼번에 다듬을 때 그대로 둔다. 자동으로 맞춘 값이 뒤에 생겼어도 직접 맞추면 그 값이 쓰인다.
    ok(&c, "set_sync_offset", json!({ "seconds": 0.25 }));
    assert!(ok(&c, "auto_improve", json!({})).contains("직접 맞춘 값을 그대로"));
    c.edit(|p| { duocut_core::analysis::put_sync(p, Some((0.1, 0.9))); }).unwrap();
    assert_eq!(c.need().unwrap().sync_offset(), 0.1);
    ok(&c, "set_sync_offset", json!({ "seconds": 0.3 }));
    let syncs = c.need().unwrap().proposals.into_iter().filter(|q| q.kind == Kind::Sync).count();
    assert_eq!((c.need().unwrap().sync_offset(), syncs), (0.3, 2));
}

/// 받는 쪽이 끊긴 오류 출력(예: 터미널에서 `2>&1 | head`)에 적어도 죽지 않는다. 이 시험을 따로 한 번 더 띄워 그 안에서 적어 본다.
#[test]
fn 오류_출력이_끊겨도_기록한다() {
    if std::env::var_os("DUOCUT_STATE_LOG").is_some() { log("하나"); return log("둘"); }
    let mut k = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "tests::state::오류_출력이_끊겨도_기록한다", "--nocapture"])
        .env("DUOCUT_STATE_LOG", "1").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    drop(k.stderr.take());
    assert!(k.wait().unwrap().success());
}

/// 한 시간짜리 편집도 AI가 빠짐없이 볼 수 있어야 한다. Claude Code는 5만 자가 넘는 답을 AI에게 주지 않는다.
#[test]
fn 긴_편집을_나눠_보여_준다() {
    use duocut_core::{Kind, Proposal, Status};
    let (c, _dir) = core("long");
    ok(&c, "new_project", json!({ "name": "긴 것" }));
    ok(&c, "add_text", json!({ "text": "첫 자막", "start": 1, "end": 3 }));
    let see = |a: Value| { let o = answer(&c, Who::Ai, "get_state", &a); assert!(!o.error, "{}", o.text); (o.text.chars().count(), serde_json::from_str::<Value>(&o.text).unwrap()) };
    let small = see(json!({})).1;
    assert!(small["more"].is_null() && small["project"]["settings"].is_object() && small["clips"].is_array() && small["segments"][0].is_array(), "{small}");
    assert_eq!((&small["project"]["proposals"][0]["text"], &small["project"]["proposals"][0]["status"]), (&json!("첫 자막"), &Value::Null), "적용된 것은 상태를 적지 않는다");
    let done = |mut q: Proposal| { q.status = Status::Accepted; q };
    c.edit(|p| {
        for i in 0..400 { p.proposals.push(done(Proposal::new(Kind::Cut, i as f64 * 9.0 + 4.123456, i as f64 * 9.0 + 5.987654).note("말 없는 곳 1.9초"))); }
        for i in 0..900 { let mut q = done(Proposal::new(Kind::Caption, i as f64 * 4.0, i as f64 * 4.0 + 3.5)); q.text = Some(format!("{i}번째 자막입니다. 한 줄에 스무 자쯤 됩니다")); p.proposals.push(q); }
    }).unwrap();
    // 처음부터 끝까지 넘겨 보면 하나도 빠지지 않는다.
    let want: BTreeSet<String> = c.project().unwrap().proposals.iter().map(|q| q.id.clone()).collect();
    for kind in [None, Some("caption")] {
        let (mut from, mut seen, mut turns) = (None, BTreeSet::new(), 0);
        loop {
            let (n, v) = see(json!({ "start": from, "kind": kind }));
            assert!(n < crate::tell::ROOM + 500, "{n}자");
            assert_eq!(v["segments"].is_null(), kind.is_some());
            seen.extend(v["project"]["proposals"].as_array().unwrap().iter().map(|q| q["id"].as_str().unwrap().to_string()));
            turns += 1;
            assert!(turns < 40);
            let next = v["more"]["proposals"]["next"].as_f64();
            if next.is_none() { break; }
            assert!(next > from, "{from:?} {next:?}"); from = next;
        }
        if kind.is_none() { assert!(seen == want && turns > 2, "{} {}", seen.len(), want.len()); } else { assert_eq!(seen.len(), 901); }
    }
    let some = see(json!({ "start": 1000, "end": 1010 })).1;
    assert!(some["more"].is_null() && some["project"]["proposals"].as_array().unwrap().len() < 8, "{some}");
    // 바꾼 뒤에는 그 둘레만 알려 준다.
    let id = c.project().unwrap().proposals.iter().find(|q| q.text.as_deref().is_some_and(|t| t.starts_with("500번째"))).unwrap().id.clone();
    for (tool, a, has) in [("update_layer", json!({ "id": id, "text": "고친 자막" }), "고친 자막"), ("add_text", json!({ "text": "새 자막", "start": 3000, "end": 3002 }), "새 자막"), ("update_settings", json!({ "captionSize": 1.2 }), "counts"), ("undo", json!({}), "counts")] {
        let o = answer(&c, Who::Ai, tool, &a);
        assert!(!o.error && o.text.chars().count() < 6_500 && o.text.contains(has) && o.text.contains("긴 편집이라"), "{tool} {}자\n{}", o.text.chars().count(), o.text.chars().take(900).collect::<String>());
    }
}

/// 빈 화면 파일은 64x64짜리다. 앞에 끼운 것의 크기를 따르면, 앱이 아는 크기와 내보낸 영상의 크기가 달라 끌어 놓은 자리가 어긋난다.
#[test]
fn 앞에_무엇을_끼워도_녹화의_크기를_따른다() {
    let (c, _, dir) = begin("size");
    let at = |p: &str| dir.join("recordings").join(p);
    film(&c, &at("rec.mp4"), 4.0, None);   // 128x72
    video(&c, &at("small.mp4"));   // 64x64, 빈 화면이 아닌 영상
    let size = |c: &Arc<Core>| c.view()["canvas"].clone();
    open(&c, &at("rec.mp4"));
    for (tool, a) in [("add_blank", json!({ "seconds": 2, "at": 0 })), ("add_clip", json!({ "path": at("small.mp4"), "at": 0 }))] {
        ok(&c, tool, a);
        assert_eq!(size(&c), json!([128, 72]), "{tool}");
    }
    // 사본은 처음 연 녹화가 없는 프로젝트가 되므로 크기를 적어 둔다.
    let copy = projects::duplicate(&c, &text(&at("rec.mp4"))).unwrap();
    assert_eq!(projects::load(&c, &copy).unwrap().0.canvas, Some(vec![128, 72]));
    // 직접 만든 프로젝트를 원본 크기로 바꾸면 빈 화면이 아닌 첫 영상을 따른다. 빈 화면뿐이면 1920x1080이다.
    ok(&c, "new_project", json!({ "name": "새것", "shape": "tall" }));
    ok(&c, "add_blank", json!({ "seconds": 2 }));
    ok(&c, "set_project", json!({ "shape": "original" }));
    assert_eq!(size(&c), json!([1920, 1080]));
    ok(&c, "add_clip", json!({ "path": at("rec.mp4") }));
    assert_eq!((size(&c), c.need().unwrap().track().len()), (json!([128, 72]), 2));
    // 4K보다 크면 내보내는 크기를 보여 준다.
    c.edit(|p| p.canvas = Some(vec![5120, 2880])).unwrap();
    assert_eq!(size(&c), json!([3840, 2160]));
    // 해상도를 고르면 모양은 두고 짧은 쪽을 맞춘다. 모양을 바꿔도 고른 해상도는 남는다.
    for (a, want) in [(json!({ "quality": "1080p" }), json!([1920, 1080])), (json!({ "shape": "tall", "quality": "4K" }), json!([2160, 3840])), (json!({ "shape": "square" }), json!([2160, 2160])), (json!({ "quality": "original" }), json!([1080, 1080])), (json!({ "shape": "original", "quality": "4k" }), json!([3840, 2160]))] { ok(&c, "set_project", a.clone()); assert_eq!(size(&c), want, "{a}"); }
    assert!(run(&c, Who::User, "set_project", &json!({ "quality": "8k" })).is_err());
    // 사본은 원본의 크기와 고른 해상도를 따로 간직한다.
    let copy = projects::duplicate(&c, &c.need().unwrap().screen_path).unwrap();
    let p = projects::load(&c, &copy).unwrap().0;
    assert_eq!((p.canvas, p.quality), (Some(vec![128, 72]), Some(2160)));
}

/// 끝까지 읽지 못한 소리로 다듬으면, 못 읽은 데서 한 말을 조용한 곳으로 알고 자르거나 대본에서 빠뜨린다.
#[test]
fn 못_읽은_소리로는_다듬지_않는다() {
    let (c, _, dir) = begin("unheard");
    let (at, sound) = (|p: &str| dir.join("recordings").join(p), dir.join("s.wav"));
    wav(&sound, 12);
    for f in ["a.mp4", "b.mp4"] { film(&c, &at(f), 12.0, Some(&sound)); }
    open(&c, &at("a.mp4"));
    ok(&c, "add_clip", json!({ "path": at("b.mp4") }));
    ok(&c, "update_settings", json!({ "keepActiveSilence": false }));   // 화면 변화를 보지 않고 소리만으로 자르게 한다
    // 둘째 영상이 든 디스크가 빠졌다.
    fs::rename(at("b.mp4"), dir.join("b.mp4")).unwrap();
    let cuts = || c.need().unwrap().proposals.iter().filter(|q| q.kind == Kind::Cut).count();
    let loud = || { let v = c.media().unwrap(); let w: Vec<f64> = v["wave"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect(); [&w[..w.len() / 2], &w[w.len() / 2..]].map(|w| w.iter().any(|x| *x > 0.1)) };
    for (tool, a) in [("auto_improve", json!({ "features": ["silence"] })), ("auto_improve", json!({})), ("make_transcript", json!({ "language": "xx-XX" }))] {
        let e = err(&c, tool, a);
        assert!(e.contains("소리를 끝까지 읽지 못해") && e.contains("b.mp4 (파일이 없습니다)"), "{tool}: {e}");
    }
    assert_eq!((cuts(), loud()), (0, [true, false]), "읽은 영상의 소리는 그대로 그린다");
    assert!(ok(&c, "auto_improve", json!({ "features": ["sync"] })).contains("얼굴 영상이 없습니다"), "싱크만 맞추는 데는 상관없다");
    // 다시 끼우면 앞의 실패를 기억하지 않고 읽는다.
    fs::rename(dir.join("b.mp4"), at("b.mp4")).unwrap();
    assert_eq!(loud(), [true, true]);
    ok(&c, "auto_improve", json!({ "features": ["silence"] }));
    assert!(cuts() >= 4, "{}", cuts());
    // 가운데가 상한 파일은 읽다가 그친다. 맥 엔진은 그 까닭에 파일 이름까지 적어 준다. 이름을 두 번 적지 않는다.
    let mut w = fs::read(at("b.mp4")).unwrap();
    let n = w.len();
    w[n * 2 / 5..n * 3 / 5].fill(0xFF);
    fs::write(at("b.mp4"), w).unwrap();
    let e = err(&c, "auto_improve", json!({ "features": ["silence"] }));
    assert!(e.contains("소리를 끝까지 읽지 못") && e.matches("b.mp4").count() == 1, "{e}");
}

/// 이름을 바꾸지 못했다고 다 만든 영상을 임시 이름으로 두면, 다음에 내보낼 때 만들다 만 것인 줄 알고 지운다.
#[test]
fn 이름을_못_바꾸면_베껴서_끝낸다() {
    let (c, _, dir) = begin("settle");
    let (rec, out) = (dir.join("recordings/rec.mp4"), dir.join("exports"));
    film(&c, &rec, 2.0, None);
    open(&c, &rec);
    // 새 파일은 만들 수 있지만 있던 것의 이름은 바꾸지 못하는 폴더
    let chmod = |a: &[&str]| assert!(std::process::Command::new("/bin/chmod").args(a).arg(&out).status().unwrap().success());
    chmod(&["+a", "everyone deny delete_child"]);
    let (free, stuck) = (fs::write(out.join("x"), b"x").is_ok(), fs::rename(out.join("x"), out.join("y")).is_err());
    ok(&c, "export", json!({}));
    let r = wait("내보내기", || { let e = lock(&c.export); e.progress.is_none().then(|| (e.last.clone(), e.error.clone())) });
    chmod(&["-N"]);
    assert!(free && stuck);
    assert_eq!(r, (Some(text(&out.join("rec_edit.mp4"))), None));
    assert!((c.probe(&text(&out.join("rec_edit.mp4"))).unwrap().duration - 2.0).abs() < 0.1);
}

/// 베끼지도 못하면 다 만든 영상을 버리지 않고 임시 이름의 것이라도 준다. 그 사이에 같은 이름으로 생긴 남의 파일은 덮지 않는다.
#[test]
fn 이름을_못_붙여도_영상은_남는다() {
    let (c, _, dir) = begin("settle-none");
    let out = dir.join("exports");
    let (part, file) = (text(&out.join("a.만드는중.mp4")), text(&out.join("a_edit.mp4")));
    fs::write(&part, b"made").unwrap();
    let locked = || { mode(&out, 0o555); let r = crate::tools::settle(&c, part.clone(), file.clone()); mode(&out, 0o755); (r, fs::read(&part).unwrap(), fs::read(&file).ok()) };
    assert_eq!(locked(), (part.clone(), b"made".to_vec(), None));
    fs::write(&file, b"other").unwrap();
    assert_eq!(locked(), (part.clone(), b"made".to_vec(), Some(b"other".to_vec())));
    fs::remove_file(&file).unwrap();
    assert_eq!(crate::tools::settle(&c, part.clone(), file.clone()), file);
    assert_eq!((fs::read(&file).unwrap(), Path::new(&part).exists()), (b"made".to_vec(), false));
}

/// 임시 이름으로 남은 완성본은 같은 편집을 다시 내보내도, 시간이 지나도 지우지 않는다. 만들다 만 것(열리지 않는 것)은 오래되면 치운다.
#[test]
fn 임시_이름으로_남은_완성본은_지우지_않는다() {
    let (c, _, dir) = begin("settle-next");
    let (rec, out) = (dir.join("recordings/rec.mp4"), dir.join("exports"));
    film(&c, &rec, 2.0, None);
    open(&c, &rec);
    let [made, half, fresh] = ["rec_edit", "old_edit", "new_edit"].map(|n| out.join(format!("{n}.만드는중.mp4")));
    fs::create_dir_all(&out).unwrap();
    fs::copy(&rec, &made).unwrap();
    for f in [&half, &fresh] { fs::write(f, b"half").unwrap(); }
    for f in [&made, &half] { fs::File::options().write(true).open(f).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(1200)).unwrap(); }
    ok(&c, "export", json!({}));
    let r = wait("내보내기", || { let e = lock(&c.export); e.progress.is_none().then(|| (e.last.clone(), e.error.clone())) });
    assert_eq!(r, (Some(text(&out.join("rec_edit2.mp4"))), None));
    assert_eq!([&made, &half, &fresh].map(|f| f.exists()), [true, false, true]);
    assert_eq!(fs::read(&made).unwrap(), fs::read(&rec).unwrap());
}

/// 붙여 둔 카메라의 싱크를 나중에 고친다. AI에게 주는 조각에는 얼굴이 아닌 카메라를 보이는 곳에만 번호가 붙는다.
#[test]
fn 카메라의_싱크를_고치고_조각에_카메라를_적는다() {
    let (c, _said, dir) = begin("camsync");
    let at = |f: &str| dir.join("recordings").join(f);
    for f in ["강의 화면.mov", "강의 얼굴.mov", "옆.mov"] { video(&c, &at(f)); }
    open(&c, &at("강의 화면.mov"));
    ok(&c, "split_clip", json!({ "at": 5 }));
    ok(&c, "add_camera", json!({ "path": at("옆.mov"), "offset": 0.5 }));
    let offs = |c: &Arc<Core>| c.project().unwrap().track().iter().map(|k| k.cams[0].offset).collect::<Vec<_>>();
    let r = ok(&c, "set_camera_offset", json!({ "cam": 1, "seconds": -0.25 }));
    assert!(r.contains("1번 카메라") && r.contains("-0.250초") && offs(&c) == [-0.25, -0.25], "{r} {:?}", offs(&c));   // 나눈 조각에서도 바뀐다
    assert_eq!(c.view()["clips"][1]["cameras"][1]["offset"], json!(-0.25));
    ok(&c, "set_camera_offset", json!({ "cam": 1, "seconds": 99 }));
    assert_eq!(offs(&c), [10.0, 10.0]);
    ok(&c, "undo", json!({}));
    assert_eq!(offs(&c), [-0.25, -0.25]);
    for (a, why) in [(json!({ "cam": 0, "seconds": 1 }), "얼굴 영상"), (json!({ "cam": 2, "seconds": 1 }), "그런 카메라가 없습니다"), (json!({ "cam": 1 }), "seconds"), (json!({ "seconds": 1 }), "cam"), (json!({ "cam": 1, "seconds": 1, "clip": "x" }), "그런 영상이 없습니다")] { let e = err(&c, "set_camera_offset", a.clone()); assert!(e.contains(why), "{a}: {e}"); }
    assert!(list().iter().any(|x| x.name == "set_camera_offset") && !crate::tools::READS.contains(&"set_camera_offset"));
    // 조각: [시작, 끝, 결과에서의 시작], 카메라를 고른 곳은 빠르기 뒤에 번호가 붙는다.
    ok(&c, "set_layout", json!({ "start": 2, "end": 4, "layout": "pip", "cam": 1 }));
    let segs = crate::tell::state(&c, 0.0, f64::MAX, None)["segments"].clone();
    let with: Vec<&Value> = segs.as_array().unwrap().iter().filter(|s| s.as_array().unwrap().len() == 5).collect();
    assert!(with.len() == 1 && with[0][0] == 2.0 && with[0][1] == 4.0 && with[0][3] == 1.0 && with[0][4] == 1 && segs.as_array().unwrap().iter().any(|s| s.as_array().unwrap().len() == 3), "{segs}");
}
