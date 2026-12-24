//! 목소리 다루기와 올릴 준비. 마이크 녹음은 시험하지 않는다(맥이 허락을 묻는 창을 띄운다).
use super::*;
use duocut_core::{voice, Kind};
use duocut_engine::Engine;

/// 1초마다 났다 멎는 소리가 든 영상
fn talking(c: &Arc<Core>, dir: &Path, sec: usize) -> String {
    let wav = dir.join("assets/말.wav");
    let mut w = voice::Wav::new(&wav, 1, voice::RATE * sec).unwrap();
    for i in 0..voice::RATE * sec { w.put(if i / voice::RATE % 2 == 0 { ((i as f64 * 330.0 * std::f64::consts::TAU / 48000.0).sin() * 0.3) as f32 } else { 0.0 }).unwrap(); }
    w.done().unwrap();
    let mut p = duocut_core::Project::new("project-x", None, sec as f64, 0.0);
    p.canvas = Some(vec![320, 180]);
    p.clips = Some(vec![duocut_core::Clip { id: "a".into(), path: c.engine.blank("#336699").unwrap(), face: None, start: 0.0, end: sec as f64, offset: None, volume: None, voice: None }]);
    let mut q = duocut_core::Proposal::manual(Kind::Sound, 0.0, sec as f64); q.path = Some(wav.to_string_lossy().into()); p.proposals.push(q);
    let to = dir.join("recordings/말하는 영상.mp4").to_string_lossy().to_string();
    c.engine.export(&p, &to, &|_| {}).unwrap();
    to
}

#[test]
fn 목소리를_바꾸고_되돌린다() {
    let (c, dir) = core("voices");
    let film = talking(&c, &dir, 8);
    ok(&c, "new_project", json!({ "name": "목소리" }));
    ok(&c, "add_clip", json!({ "path": film }));
    let at = |c: &Arc<Core>| c.project().unwrap().track()[0].clone();
    let id = at(&c).id;
    assert!(run(&c, Who::User, "voice_effect", &json!({ "effect": "없음" })).unwrap_err().contains("robot"));
    assert!(run(&c, Who::User, "voice_effect", &json!({ "id": "zz", "even": true })).is_err());
    ok(&c, "voice_effect", json!({ "id": id, "even": true, "denoise": true, "effect": "robot" }));
    let v = at(&c).voice.unwrap();
    assert!(Path::new(&v.path).is_file() && v.even && v.denoise && !v.clear && v.effect.as_deref() == Some("robot"));
    let row = c.view()["clips"][0].clone();
    assert!(row["voiceOff"] == false && row["voice"]["effect"] == "robot");
    assert!((c.probe(&v.path).unwrap().duration - c.probe(&film).unwrap().duration).abs() < 0.1, "시간이 그대로다");
    // 나눈 조각도 바뀐 목소리를 따르고, 같은 방법이면 다시 만들지 않는다.
    ok(&c, "split_clip", json!({ "at": 4 }));
    assert!(c.project().unwrap().track().iter().all(|k| k.voice.as_ref() == Some(&v)));
    let made = stamp_of(Path::new(&v.path));
    ok(&c, "voice_effect", json!({}));
    assert!(c.project().unwrap().track().iter().all(|k| k.voice.is_none()));
    ok(&c, "voice_effect", json!({ "even": true, "denoise": true, "effect": "robot" }));
    assert_eq!((stamp_of(Path::new(&v.path)), at(&c).voice), (made, Some(v.clone())));
    // 파일이 없어지면 원래 소리로 돌아갔다고 알린다.
    std::fs::remove_file(&v.path).unwrap();
    assert_eq!(c.view()["clips"][0]["voiceOff"], true);
    assert_eq!(std::fs::read_dir(c.data.join("voices")).unwrap().count(), 0, "만들다 만 것이 남지 않는다");
    // 소리 꺼내기
    let said = ok(&c, "extract_sound", json!({ "id": id }));
    assert!(said.contains("소리_말하는 영상.wav") && dir.join("assets/소리_말하는 영상.wav").is_file(), "{said}");
    // 말할 때 음악 줄이기: 말하는 곳을 스스로 찾고, 되돌리기 단계는 늘지 않는다.
    ok(&c, "set_music", json!({ "path": dir.join("assets/말.wav"), "volume": 0.5 }));
    ok(&c, "update_settings", json!({ "musicDuck": true }));
    let p = c.project().unwrap();
    assert_eq!(p.speech.as_ref().unwrap()[&film].len(), 4, "{:?}", p.speech);
    assert!(!p.duck_curve().is_empty() && c.view()["project"]["speech"].is_null());
    ok(&c, "undo", json!({}));
    assert!(!c.project().unwrap().settings.music_duck);
}

#[test]
fn 쓰지_않는_목소리만_치운다() {
    let (c, _dir) = core("sweep");
    let d = c.data.join("voices");
    std::fs::create_dir_all(&d).unwrap();
    let old = std::time::SystemTime::now() - Duration::from_secs(5 * 86_400);
    for n in ["voice-1.wav", "voice-2.wav", "voice-3.wav", "rec-1.wav", "x.tmp"] { let f = std::fs::File::create(d.join(n)).unwrap(); if n != "voice-3.wav" { f.set_modified(old).unwrap(); } }
    std::fs::write(c.data.join("projects/깨진 편집.json"), r#"{"clips":[{"voice":{"path":"/x/voice-2.wav"#).unwrap();
    crate::voices::sweep(&c.data);
    let mut left: Vec<String> = std::fs::read_dir(&d).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into()).collect();
    left.sort();
    assert_eq!(left, ["rec-1.wav", "voice-2.wav", "voice-3.wav"], "읽지 못하는 편집에 적힌 것, 새것, 녹음은 둔다");
}

#[test]
fn 자막을_읽고_올릴_준비를_한다() {
    let (c, dir) = core("social");
    ok(&c, "new_project", json!({ "name": "올릴 영상" }));
    ok(&c, "add_blank", json!({ "seconds": 60 }));
    for (t, a) in [("*첫째* 이야기", 2.0), ("둘째 이야기", 20.0), ("가까운 제목", 25.0), ("셋째 이야기", 40.0)] { ok(&c, "add_text", json!({ "kind": "title", "text": t, "start": a, "end": a + 3.0 })); }
    ok(&c, "add_text", json!({ "text": "안녕하세요", "start": 1, "end": 3 }));
    ok(&c, "add_text", json!({ "text": "이 자막은 읽는 데 시간이 *꽤* 오래 걸리는 긴 자막입니다", "start": 12, "end": 13 }));
    ok(&c, "add_text", json!({ "text": "끝입니다", "start": 14, "end": 16 }));
    ok(&c, "add_cut", json!({ "start": 5, "end": 10 }));
    // 자막 읽기
    let said = ok(&c, "captions_to_voice", json!({ "mute": true }));
    assert!(said.contains("3개") && said.contains("빨리"), "{said}");
    let sounds = |c: &Arc<Core>| c.project().unwrap().proposals.into_iter().filter(|q| q.kind == Kind::Sound).collect::<Vec<_>>();
    let s = sounds(&c);
    assert_eq!(s.iter().map(|q| q.start).collect::<Vec<_>>(), [1.0, 12.0, 14.0]);
    assert!(s.iter().all(|q| q.speaks() && q.end - q.start > 0.3) && c.project().unwrap().settings.mic_volume == 0.0);
    ok(&c, "captions_to_voice", json!({}));
    assert_eq!(sounds(&c).len(), 3, "다시 읽으면 바꾼다");
    // 챕터와 자막 파일은 잘린 만큼 당겨진 시간이다.
    assert_eq!(ok(&c, "get_chapters", json!({})), "0:00 첫째 이야기\n0:15 둘째 이야기\n0:35 셋째 이야기");
    let f = ok(&c, "export_captions", json!({}));
    let srt = std::fs::read_to_string(f.split_once(": ").unwrap().1).unwrap();
    assert!(srt.starts_with("1\n00:00:01,000 --> 00:00:03,000\n안녕하세요\n\n2\n00:00:07,000 --> 00:00:08,000\n이 자막은 읽는 데 시간이 꽤 오래"), "{srt}");
    assert!(ok(&c, "save_cover", json!({ "time": 3 })).contains("표지.jpg") && dir.join("exports/올릴 영상 표지.jpg").is_file());
    // 글과 확인
    assert!(run(&c, Who::User, "set_post", &json!({ "place": "없음", "title": "a" })).is_err());
    ok(&c, "set_post", json!({ "place": "shorts", "title": "가".repeat(101), "text": "설명", "tags": "#가 나" }));
    let look = |c: &Arc<Core>, p: &str| serde_json::from_str::<Value>(&ok(c, "check_post", json!({ "place": p }))).unwrap();
    let bad = |v: &Value| v["rows"].as_array().unwrap().iter().filter(|r| r["ok"] == false).map(|r| r["text"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let v = look(&c, "shorts");
    assert_eq!(v["body"], "설명\n\n#가 나");
    let b = bad(&v);
    assert!(b.len() == 3 && b[0].contains("가로") && b[1].contains("101자") && b[2].contains("#으로"), "{b:?}");
    assert!(bad(&look(&c, "youtube")).is_empty());
    // 쇼츠 만들기: 사본만 바뀐다.
    let was = c.project().unwrap();
    ok(&c, "make_short", json!({ "start": 11, "end": 31 }));
    let p = c.project().unwrap();
    assert!((p.duration - 20.0).abs() < 0.01 && p.canvas == Some(vec![1080, 1920]) && p.title.as_deref() == Some("올릴 영상 쇼츠") && p.screen_path != was.screen_path && p.post.is_none(), "{p:?}");
    assert!(bad(&look(&c, "shorts")).is_empty());
    ok(&c, "open_project", json!({ "id": was.screen_path }));
    assert_eq!(c.project().unwrap(), was);
}
