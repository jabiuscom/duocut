//! 순위 쇼츠를 실제 파일로 만들어 본다.
use super::*;
use duocut_engine::Engine;

/// 색이 있는 짧은 영상. 앱이 만든 빈 화면 파일(600초)을 이름만 바꿔 쓴다. 소리는 없다.
fn films(c: &Core, dir: &Dir, names: &[&str]) -> Vec<String> { names.iter().map(|n| { let f = dir.join("recordings").join(n); video(c, &f); f.to_string_lossy().into_owned() }).collect() }

#[test]
fn 여러_영상을_한꺼번에_살펴본다() {
    let (c, dir) = core("rank-look");
    let v = films(&c, &dir, &["묶음/영상 10.mp4", "묶음/영상 2.mp4", "묶음/영상 1.mp4", "따로.mp4"]);
    std::fs::write(dir.join("recordings/묶음/깨짐.mp4"), b"no").unwrap();
    std::fs::write(dir.join("recordings/묶음/글.txt"), b"no").unwrap();
    let r = crate::rank::look(&c, &[v[3].clone(), dir.join("recordings/묶음").to_string_lossy().into(), v[2].clone(), "/없음.mp4".into()]);
    let names: Vec<_> = r.iter().map(|x| x["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["따로", "깨짐", "영상 1", "영상 2", "영상 10", "없음"], "폴더 안은 숫자 차례, 같은 파일은 한 번만");
    assert!(r[1]["error"].as_str().unwrap().contains("깨짐") && r[5]["error"].as_str().unwrap().contains("파일이 없습니다"));
    assert!((r[2]["seconds"].as_f64().unwrap() - 600.0).abs() < 1.0);
}

#[test]
fn 순위_쇼츠를_만들고_고친다() {
    let (c, dir) = core("rank-build");
    let v = films(&c, &dir, &["가.mp4", "나.mp4", "다.mp4"]);
    let items = |n: usize| (0..n).map(|i| json!({ "path": v[i], "name": format!("이름{}", i + 1), "start": if i == 0 { json!(7.5) } else { Value::Null } })).collect::<Vec<_>>();
    // 쓸 수 없는 것이 있으면 빈 프로젝트도, 소리 파일도 남기지 않는다.
    let mut bad = items(3); bad[1]["path"] = json!("/없음.mp4");
    for (a, why) in [(json!({ "items": bad }), "없음.mp4"), (json!({ "items": items(1) }), "두 개"), (json!({ "items": items(3), "sound": "삐" }), "whoosh"), (json!({ "items": items(3), "music": "/없음.mp3" }), "calm"), (json!({ "items": items(3), "accent": "검정" }), "yellow"), (json!({ "items": items(3), "again": true }), "")] {
        let e = run(&c, Who::User, "make_ranking", &a).unwrap_err();
        assert!(e.contains(why) && c.project().is_none(), "{a}: {e}");
    }
    let said = ok(&c, "make_ranking", json!({ "title": "빠른 *동물* TOP 3", "items": items(3), "seconds": 4, "music": "bright", "fill": 1, "accent": "teal" }));
    assert!(said.contains("3개") && said.contains("12초"), "{said}");
    let p = c.project().unwrap();
    assert_eq!((p.canvas.clone(), p.title.as_deref(), p.duration, p.settings.fill, p.settings.caption_accent.as_str()), (Some(vec![1080, 1920]), Some("빠른 동물 TOP 3"), 12.0, 1.0, "teal"));
    assert_eq!(p.track().iter().map(|k| k.path.clone()).collect::<Vec<_>>(), [&v[2], &v[1], &v[0]].map(Clone::clone));
    assert_eq!((p.track()[2].start, p.track()[1].start), (7.5, 298.0), "정한 자리, 소리가 없으면 가운데");
    let files: Vec<_> = p.proposals.iter().filter_map(|q| q.path.clone()).chain(p.settings.music_path.clone()).collect();
    assert!(files.len() == 4 && files.iter().all(|f| Path::new(f).is_file()), "{files:?}");
    // 글자 하나를 직접 넣고 순위를 바꿔 다시 만든다. 한 번에 되돌아온다.
    ok(&c, "add_text", json!({ "kind": "title", "text": "내 글", "start": 1, "end": 3 }));
    let was = c.project().unwrap();
    let mut two = items(3); two.swap(0, 2);
    ok(&c, "make_ranking", json!({ "title": "바꿈", "items": two, "seconds": 2, "sound": "", "again": true, "countdown": false }));
    let q = c.project().unwrap();
    assert!(q.screen_path == p.screen_path && q.duration == 6.0 && q.track()[0].path == v[2] && q.proposals.iter().any(|x| x.text.as_deref() == Some("내 글")) && q.settings.music_path.is_none());
    ok(&c, "undo", json!({}));
    assert_eq!(c.project().unwrap(), was);
    // 저장했다 열어도 고칠 수 있다. 완성 장면도 그려진다.
    c.flush().unwrap(); c.close(false).unwrap();
    ok(&c, "open_project", json!({ "id": p.screen_path }));
    assert_eq!(c.project().unwrap().rank.unwrap().items.len(), 3);
    let shot = dir.join("장면.jpg");
    c.engine.snapshot(&c.project().unwrap(), 1.0, None, &shot.to_string_lossy()).unwrap();
    assert!(shot.is_file());
}
