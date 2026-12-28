//! 도구를 아무렇게나, 종류마다, 한꺼번에 불러도 편집이 상하지 않는지.
use super::*;

/// 화면·얼굴 녹화 한 쌍, 다른 영상, 소리, 그림이 있는 앱
struct Room { c: Arc<Core>, a: PathBuf, b: PathBuf, face: PathBuf, sound: PathBuf, picture: PathBuf, dir: Dir }
fn room(name: &str) -> Room {
    let (c, _, dir) = begin(name);
    let at = |p: &str| dir.join(p);
    let (a, b, face, sound, picture) = (at("recordings/A 화면.mp4"), at("recordings/B.mp4"), at("recordings/A 얼굴.mp4"), at("assets/소리.wav"), at("assets/그림.jpg"));
    fs::create_dir_all(at("assets")).unwrap();
    wav(&sound, 6);
    film(&c, &a, 12.0, Some(&sound)); film(&c, &face, 12.0, Some(&sound)); film(&c, &b, 7.0, None);
    open(&c, &a);
    fs::copy(ok(&c, "snapshot", json!({ "time": 0 })), &picture).unwrap();
    Room { c, a, b, face, sound, picture, dir }
}
/// 저장된 모양. 넣은 영상이 없으면 파일에는 clips를 적지 않는다.
fn plain(p: &Project) -> Value { let mut p = p.clone(); if p.clips.as_ref().is_some_and(Vec::is_empty) { p.clips = None; } p.screen_duration = None; serde_json::to_value(p).unwrap() }
fn saved(c: &Core, p: &Project) -> Value { plain(&Project::load(&fs::read(c.file(&p.screen_path)).unwrap()).unwrap()) }

/// 거절한 일은 아무것도 바꾸지 않고, 한 일은 바로 저장되고, 시간은 언제나 편집 안에 있다. 앱을 다시 켜도 그대로다.
#[test]
fn 아무_도구나_불러도_편집이_상하지_않는다() {
    let Room { c, a, b, face, sound, picture, dir } = room("many-random");
    let mut r = 0x9E3779B97F4A7C15u64;
    let mut next = move || { r ^= r << 13; r ^= r >> 7; r ^= r << 17; r };
    let mut done = 0;
    for round in 0..8 {
        if round % 2 == 0 { open(&c, &a); } else { ok(&c, "new_project", json!({ "name": format!("{round}번째") })); ok(&c, "add_blank", json!({ "seconds": 3 })); }
        for _ in 0..60 {
            let was = c.need().unwrap();
            let mut num = |lo: f64, hi: f64| lo + (hi - lo) * (next() % 100_000) as f64 / 100_000.0;
            let d = was.duration;
            let (x, y, z, pick) = (num(-2.0, d + 3.0), num(-2.0, d + 3.0), num(-1.0, d + 2.0), num(0.0, 1.0));
            let clip = was.track().get((pick * was.track().len() as f64) as usize).map_or("없음".into(), |k| k.id.clone());
            let item = was.proposals.get((pick * was.proposals.len() as f64) as usize).map_or("없음".into(), |q| q.id.clone());
            let scene = was.scenes.get((pick * was.scenes.len() as f64) as usize).map_or("없음".into(), |q| q.id.clone());
            let (name, args) = match num(0.0, 47.0) as usize {
                0 => ("add_blank", json!({ "seconds": num(-1.0, 4.0), "at": x })),
                1 => ("add_clip", json!({ "path": b, "at": x })),
                2 => ("add_clip", json!({ "path": a, "face": face })),
                3 => ("split_clip", json!({ "at": x })),
                4 => ("move_clip", json!({ "id": clip, "index": num(-2.0, 6.0) as i64 })),
                5 => ("remove_clip", json!({ "id": clip })),
                6 => ("duplicate_clip", json!({ "id": clip })),
                7 => ("edit_clip", json!({ "id": clip, "fileStart": num(-1.0, 8.0), "fileEnd": num(-1.0, 15.0) })),
                8 => ("edit_clip", json!({ "id": clip, "volume": num(-1.0, 4.0), "faceOffset": num(-20.0, 20.0) })),
                9 => ("copy_range", json!({ "start": x, "end": y, "pasteAt": z })),
                10 => ("move_range", json!({ "start": x, "end": y, "to": z })),
                11 => ("delete_range", json!({ "start": x, "end": x + 1.0 })),
                12 => ("add_effect", json!({ "start": x, "end": y, "effect": "zoom", "scale": num(0.0, 9.0) })),
                13 => ("add_image", json!({ "start": x, "end": y, "path": picture, "scale": num(-1.0, 3.0) })),
                14 => ("add_sound", json!({ "path": sound, "at": x, "volume": num(-1.0, 4.0) })),
                15 => ("add_cut", json!({ "start": x, "end": y })),
                16 => ("set_layout", json!({ "start": x, "end": y, "layout": "faceFull" })),
                17 => ("add_text", json!({ "kind": if z > 3.0 { "title" } else { "caption" }, "text": "글자 *강조* 줄", "start": x, "end": y })),
                18 | 19 => ("update_layer", json!({ "id": item, "start": x, "end": y })),
                20 => ("update_layer", json!({ "id": item, "x": num(-1.0, 2.0), "y": num(-1.0, 2.0), "scale": num(-1.0, 9.0) })),
                21 => ("remove_proposal", json!({ "id": item })),
                22 => ("review_proposals", json!({ "action": if x > y { "accept" } else { "reject" } })),
                23 => ("update_settings", json!({ "pipScale": num(-1.0, 3.0), "silenceMin": num(-1.0, 20.0), "captionSize": num(-1.0, 9.0) })),
                24 => ("set_project", json!({ "background": "#336699", "shape": if x > y { "tall" } else { "wide" } })),
                25 | 26 => ("undo", json!({})),
                27 => ("redo", json!({})),
                28 => ("copy", json!({ "range": [x.min(y).max(0.0), x.max(y).min(d)] })),
                29 => ("paste", json!({ "at": z })),
                30 => ("duplicate", json!({ "item": item })),
                31 => ("cut_out", json!({ "item": item })),
                33 => ("set_speed", json!({ "start": x, "end": y, "speed": num(0.1, 9.0), "mute": x > y - 2.0 })),
                32 => ("set_sync_offset", json!({ "seconds": num(-20.0, 20.0) })),
                35 => ("add_camera", json!({ "clip": clip, "path": if x > y { &b } else { &face }, "offset": num(-20.0, 20.0) })),
                36 => ("remove_camera", json!({ "clip": clip, "cam": num(0.0, 4.0) as i64 })),
                37 => ("set_layout", json!({ "start": x, "end": y, "layout": "pip", "cam": num(-1.0, 4.0) as i64 })),
                38 => ("set_layout", json!({ "start": x, "layout": if pick > 0.5 { "pip" } else { "screenOnly" }, "main": num(0.0, 3.0) as i64, "cam": num(0.0, 3.0) as i64, "scale": num(-1.0, 2.0), "x": num(-1.0, 2.0), "fade": num(-1.0, 4.0), "transition": if x > y { "dip" } else { "cross" } })),
                39 => ("save_scene", json!({ "name": format!("장면 {}", z as i64), "layout": "pip", "main": num(0.0, 12.0) as i64, "cam": num(0.0, 12.0) as i64, "scale": num(-1.0, 2.0), "number": num(0.0, 40.0) as i64, "transition": "slide" })),
                40 => ("apply_scene", json!({ "id": scene, "start": x })),
                41 => ("remove_scene", json!({ "id": scene })),
                42 => ("update_layer", json!({ "id": item, "main": num(0.0, 3.0) as i64, "place": "topLeft", "scale": num(-1.0, 2.0), "fade": num(-1.0, 4.0), "clear": ["position"], "transition": "cut" })),
                43 => ("default_scenes", json!({})),
                44 => ("set_source", json!({ "start": x, "end": y, "src": num(0.0, 4.0) as i64, "show": (["full", "window", "hidden"][(pick * 3.0) as usize % 3]), "x": num(-1.0, 2.0) })),
                45 => ("set_source", json!({ "start": x, "show": (["full", "window", "hidden"][(pick * 3.0) as usize % 3]) })),
                46 => ("set_layout", json!({ "start": x, "end": y, "layout": "pip", "windows": [{ "src": num(0.0, 4.0) as i64 }, { "scale": num(-1.0, 2.0), "place": "top" }] })),
                _ => ("auto_improve", json!({ "features": ["silence"] })),
            };
            let got = run(&c, Who::User, name, &args);
            let now = c.need().unwrap();
            if got.is_ok() { done += 1; } else { assert_eq!(now, was, "{name} {args}: 거절했는데 바뀌었다"); }
            assert_eq!(saved(&c, &now), plain(&now), "{name} {args}: 저장된 것이 다르다");
            assert!((now.track().iter().map(|k| k.end - k.start).sum::<f64>() - now.duration).abs() < 0.001, "{name} {args}: 길이가 다르다");
            for q in now.proposals.iter().filter(|q| q.kind != Kind::Sync) { assert!(q.start >= -0.001 && q.start < q.end && q.end <= now.duration + 0.001, "{name} {args}: {}초를 벗어났다 {q:?}", now.duration); }
            assert!(c.view()["outputDuration"].as_f64().is_some(), "{name} {args}");
        }
        let was = c.need().unwrap();
        ok(&c, "close_project", json!({}));
        let (new, _) = again(&dir);
        ok(&new, "open_project", json!({ "id": was.screen_path }));
        assert_eq!(plain(&new.need().unwrap()), plain(&was), "다시 켠 뒤에 다르다");
    }
    assert!(done > 200, "거의 다 거절해서 본 것이 없다: {done}");
}

/// 어떤 편집이든 되돌리면 그 앞과 똑같고, 다시 하면 그 뒤와 똑같다.
#[test]
fn 종류마다_되돌리고_다시_한다() {
    let Room { c, b, face, sound, picture, dir: _dir, .. } = room("many-undo");
    write_down(&c, &c.need().unwrap(), &[Heard { end: 12.0, words: (0..12).map(|i| (i as f64 + 0.1, i as f64 + 0.6, format!("말{i}"))).collect() }], true).unwrap();
    let first = || c.need().unwrap().track()[0].id.clone();
    let item = |k: Kind| c.need().unwrap().proposals.iter().find(|q| q.kind == k).unwrap().id.clone();
    type Args<'a> = Box<dyn Fn() -> Value + 'a>;
    let fixed = |v: Value| -> Args { Box::new(move || v.clone()) };
    let steps: Vec<(&str, Args)> = vec![
        ("split_clip", fixed(json!({ "at": 4 }))),
        ("add_camera", fixed(json!({ "path": b, "offset": 0.2, "name": "옆" }))),
        ("add_text", fixed(json!({ "kind": "title", "text": "제목", "start": 1, "end": 3 }))),
        ("add_effect", fixed(json!({ "effect": "zoom", "start": 2, "end": 5 }))),
        ("add_image", fixed(json!({ "path": picture, "start": 2, "end": 4 }))),
        ("add_sound", fixed(json!({ "path": sound, "at": 3 }))),
        ("add_blank", fixed(json!({ "seconds": 2, "at": 0 }))),
        ("add_clip", fixed(json!({ "path": b }))),
        ("move_clip", Box::new(|| json!({ "id": first(), "index": 1 }))),
        ("duplicate_clip", Box::new(|| json!({ "id": first() }))),
        ("add_cut", fixed(json!({ "start": 6, "end": 7 }))),
        ("set_layout", fixed(json!({ "start": 1, "end": 9, "layout": "faceFull", "cam": 1 }))),
        ("update_layer", Box::new(|| json!({ "id": item(Kind::Layout), "cam": 0 }))),
        ("set_speed", fixed(json!({ "start": 2, "end": 8, "speed": 2 }))),
        ("cut_words", fixed(json!({ "ranges": [[1, 3]] }))),
        ("restore_words", fixed(json!({ "ranges": [[1, 3]] }))),
        ("fix_word", Box::new(|| json!({ "index": c.need().unwrap().tokens().iter().position(|t| !t.is_pause()).unwrap(), "text": "고친말" }))),
        ("auto_captions", fixed(json!({}))),
        ("copy_range", fixed(json!({ "start": 1, "end": 3, "pasteAt": 8 }))),
        ("move_range", fixed(json!({ "start": 1, "end": 3, "to": 9 }))),
        ("delete_range", fixed(json!({ "start": 3, "end": 5 }))),
        ("auto_improve", fixed(json!({ "features": ["silence", "layout"] }))),
        ("review_proposals", fixed(json!({ "action": "reject" }))),
        ("update_settings", fixed(json!({ "pipScale": 0.5 }))),
        ("set_music", fixed(json!({ "path": sound }))),
        ("set_project", fixed(json!({ "name": "새 이름", "shape": "tall", "background": "#336699" }))),
        ("update_layer", Box::new(|| json!({ "id": item(Kind::Caption), "text": "다른 글", "scale": 2 }))),
        ("remove_proposal", Box::new(|| json!({ "id": item(Kind::Text) }))),
        ("clear_kind", fixed(json!({ "kind": "caption" }))),
        ("remove_camera", Box::new(|| json!({ "clip": c.need().unwrap().track().iter().find(|k| !k.cams.is_empty()).unwrap().id, "cam": 1 }))),
        ("drop_face", fixed(json!({ "path": face }))),
        ("remove_clip", Box::new(|| json!({ "id": first() }))),
    ];
    for (name, args) in steps {
        std::thread::sleep(Duration::from_millis(610));   // 잇달아 고친 것은 한 번에 되돌린다. 저마다 한 걸음이 되게 띄운다
        let was = c.need().unwrap();
        let r = run(&c, Who::User, name, &args());
        let now = c.need().unwrap();
        assert!(r.is_ok() && was != now, "{name}: {r:?}");
        ok(&c, "undo", json!({}));
        assert!(c.need().unwrap() == was, "{name}: 되돌려도 앞과 다르다");
        ok(&c, "redo", json!({}));
        assert!(c.need().unwrap() == now, "{name}: 다시 해도 뒤와 다르다");
    }
}

/// 여러 곳에서 한꺼번에 고치고 열고 닫아도 서로 기다리다 굳지 않고, 저장된 것은 열린 것과 같다.
#[test]
fn 한꺼번에_해도_굳지_않는다() {
    let Room { c, a, b, dir: _dir, .. } = room("many-together");
    let (stop, id) = (std::sync::atomic::AtomicBool::new(false), text(&b));
    open(&c, &b);
    let quiet = |name: &str, v: Value| { let _ = run(&c, Who::User, name, &v); };
    let nap = |n| std::thread::sleep(Duration::from_millis(n));
    let jobs: [(&str, Box<dyn Fn(usize) + Sync + Send + '_>); 7] = [
        ("글", Box::new(|i| quiet("add_text", json!({ "kind": "title", "text": format!("글 {i}"), "start": i % 5, "end": i % 5 + 1 })))),
        ("나누기", Box::new(|i| { quiet("split_clip", json!({ "at": 0.5 + (i % 6) as f64 })); if let Some(k) = c.project().and_then(|p| p.track().last().cloned()) { quiet(if i % 2 == 0 { "move_clip" } else { "remove_clip" }, json!({ "id": k.id, "index": 0 })); } })),
        ("되돌리기", Box::new(|i| { quiet(if i % 3 == 0 { "redo" } else { "undo" }, json!({})); nap(15); })),
        ("보기", Box::new(|_| { let _ = (c.view(), c.doing(), c.media()); })),
        ("목록과 이름", Box::new(|i| { let _ = projects::list(&c); let _ = projects::rename(&c, &id, &format!("이름 {i}")); if i % 9 == 0 { let _ = projects::duplicate(&c, &id); } nap(60); })),
        ("여닫기", Box::new(|i| { nap(150); match i % 4 { 0 => quiet("open_recording", json!({ "screen": a })), 1 => quiet("open_recording", json!({ "screen": b })), 2 => quiet("new_project", json!({ "name": "빈것" })), _ => quiet("close_project", json!({})) } })),
        ("다듬기", Box::new(|_| { quiet("auto_improve", json!({ "features": ["silence"] })); nap(60); })),
    ];
    let count: Vec<_> = jobs.iter().map(|_| std::sync::atomic::AtomicUsize::new(0)).collect();
    use std::sync::atomic::Ordering::Relaxed;
    // 하나라도 굳으면 시험도 끝나지 않으므로, 세는 쪽에서 알아채고 프로그램을 멈춘다.
    std::thread::scope(|s| {
        let all: Vec<_> = jobs.iter().zip(&count).map(|((_, f), n)| s.spawn(|| while !stop.load(Relaxed) { f(n.fetch_add(1, Relaxed)); nap(3); })).collect();
        for _ in 0..3 {
            let was: Vec<_> = count.iter().map(|n| n.load(Relaxed)).collect();
            nap(2500);
            for ((job, _), (n, was)) in jobs.iter().zip(count.iter().zip(was)) { if n.load(Relaxed) == was { eprintln!("'{job}'이(가) 굳었습니다"); std::process::abort(); } }
        }
        stop.store(true, Relaxed);
        let t = Instant::now();
        while all.iter().any(|h| !h.is_finished()) { if t.elapsed().as_secs() > 20 { eprintln!("끝나지 않는 일이 있습니다"); std::process::abort(); } nap(20); }
    });
    open(&c, &a);
    ok(&c, "add_text", json!({ "text": "끝", "start": 0, "end": 1 }));
    let p = c.need().unwrap();
    assert_eq!(saved(&c, &p), plain(&p));
}
