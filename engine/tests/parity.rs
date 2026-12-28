//! Rust 편집 계산이 맥 엔진(Swift)의 계산과 같은지, 무작위 편집으로 맞춰 본다.
#![cfg(target_os = "macos")]
use duocut_core::*;
use duocut_engine::*;
use serde_json::{json, Value};

struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as f64 / (1u64 << 53) as f64 }
    fn n(&mut self, n: usize) -> usize { (self.f() * n as f64) as usize }
}
/// 새로 만든 번호(id)는 서로 다르므로 빼고, 숫자는 아주 작은 차이만 허용한다.
fn same(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => assert!((x.as_f64().unwrap() - y.as_f64().unwrap()).abs() < 1e-6, "{at}: {x} ≠ {y}"),
        (Value::Array(x), Value::Array(y)) => { assert_eq!(x.len(), y.len(), "{at} 개수\n{a}\n{b}"); for (i, (x, y)) in x.iter().zip(y).enumerate() { same(x, y, &format!("{at}[{i}]")); } }
        (Value::Object(x), Value::Object(y)) => for k in x.keys().chain(y.keys()).filter(|k| *k != "id") { same(&a[k], &b[k], &format!("{at}.{k}")); },
        _ => assert_eq!(a, b, "{at}"),
    }
}
/// 더 띄우는 작은 화면들. 없는 소스, 같은 소스 둘, 범위를 벗어난 값도 섞는다.
fn windows(r: &mut Rng) -> Vec<Window> {
    if r.f() < 0.4 { return vec![]; }
    (0..1 + r.n(5)).map(|_| Window { src: if r.f() < 0.25 { None } else { Some(r.n(5)) }, place: if r.f() < 0.4 { Some(PLACES[r.n(7)]) } else { None }, scale: if r.f() < 0.4 { Some(r.f() * 1.2) } else { None }, x: if r.f() < 0.3 { Some(r.f() * 1.4 - 0.2) } else { None }, y: if r.f() < 0.3 { Some(r.f() * 1.4 - 0.2) } else { None } }).collect()
}
fn random(r: &mut Rng) -> Project {
    let d = 30.0 + r.f() * 60.0;
    let mut p = Project::new("/tmp/a_화면.mov", if r.f() < 0.8 { Some("/tmp/a_얼굴.mov") } else { None }, d, d - 1.0);
    let vocab = ["안녕하세요.", "음", "오늘은", "AI", "를", "소개", "합니다", "어", "개발자", "*별*"];
    let (mut t, mut w) = (r.f() * 3.0, vec![]);
    while t < d - 1.0 { let e = t + 0.1 + r.f() * 0.6; w.push(Spoken { s: t, e, t: vocab[r.n(10)].into() }); t = e + if r.f() < 0.15 { r.f() * 4.0 } else { r.f() * 0.1 }; }
    p.words = Some([(p.screen_path.clone(), w.clone())].into());
    p.settings.swap_audio = r.f() < 0.3;
    // 카메라 여러 대. 얼굴 영상 없이 카메라만 있는 녹화도 있다.
    if r.f() < 0.5 { let n = 1 + r.n(3); p.clips = Some(vec![Clip { cams: (0..n).map(|i| Cam { screen: r.f() < 0.3, ..Cam::new(format!("/tmp/a_카메라{i}.mov"), r.f() - 0.5, if r.f() < 0.5 { Some(format!("카메라 {i}")) } else { None }) }).collect(), ..p.track().remove(0) }]); }
    if r.f() < 0.5 { let (a, b) = (r.f() * d, r.f() * d); p.pieces(&[a, b]).pipe(|mut x| { let k = r.n(x.len()); x.rotate_left(k); p.arrange(&x) }); }
    for _ in 0..r.n(6) { let a = r.f() * d; let mut q = Proposal::new(Kind::Cut, a, a + r.f() * 5.0); if r.f() < 0.3 { q.status = Status::Rejected } if r.f() < 0.5 { q.origin = "manual".into() } p.proposals.push(q); }
    for _ in 0..r.n(4) { let a = r.f() * d; let mut q = Proposal::new(Kind::Layout, a, a + r.f() * 8.0); q.layout = Some([Layout::Pip, Layout::ScreenOnly, Layout::FaceFull][r.n(3)]); if r.f() < 0.5 { q.origin = "manual".into() } else if r.f() < 0.4 { q.origin = LIVE.into(); if r.f() < 0.5 { q.status = Status::Accepted } } if r.f() < 0.5 { q.cam = Some(r.n(5)) }
        // 화면을 채울 소스, 작은 화면의 자리와 크기, 바뀌는 시간. 범위를 벗어난 값도 섞는다.
        if r.f() < 0.5 { q.main = Some(r.n(5)) } if r.f() < 0.4 { q.place = Some(PLACES[r.n(7)]) } if r.f() < 0.4 { q.scale = Some(r.f() * 1.2) } if r.f() < 0.3 { q.x = Some(r.f() * 1.4 - 0.2) } if r.f() < 0.3 { q.y = Some(r.f() * 1.4 - 0.2) } if r.f() < 0.4 { q.fade = Some(if r.f() < 0.3 { 0.0 } else { r.f() * 3.0 }) }
        // 바뀌는 모습. 모르는 이름도 섞는다(두 엔진 모두 없는 것으로 친다).
        if r.f() < 0.4 { q.transition = Some(["cross", "dip", "slide", "cut", "wipe"][r.n(5)].into()) }
        q.windows = windows(r);
        p.proposals.push(q); }
    if r.f() < 0.3 { (p.settings.pip_x, p.settings.pip_y) = (Some(r.f()), Some(r.f())); }
    for i in 0..r.n(3) { p.scenes.push(Scene { place: Some(PLACES[r.n(7)]), scale: Some(0.1 + r.f() * 0.8), x: if r.f() < 0.5 { Some(r.f()) } else { None }, fade: if r.f() < 0.5 { Some(r.f() * 2.0) } else { None }, transition: if r.f() < 0.5 { Some(TURNS[r.n(4)].into()) } else { None }, windows: windows(r), ..Scene::new(format!("장면 {i}"), [Layout::Pip, Layout::ScreenOnly, Layout::FaceFull][r.n(3)], if r.f() < 0.5 { Some(r.n(4)) } else { None }, if r.f() < 0.5 { Some(1 + r.n(3)) } else { None }) }); }
    for _ in 0..r.n(4) { let a = r.f() * d; let mut q = Proposal::manual(Kind::Speed, a, a + r.f() * 9.0); q.scale = Some([0.1, 0.5, 1.0, 1.5, 2.0, 4.0, 20.0][r.n(7)]); if r.f() < 0.3 { q.volume = Some(0.0) } if r.f() < 0.2 { q.status = Status::Rejected } p.proposals.push(q); }
    for c in w.chunks(5) { let mut q = Proposal::new(Kind::Caption, c[0].s, c.last().unwrap().e + 0.05); q.text = Some(c.iter().skip(r.n(2)).map(|x| x.t.as_str()).collect::<Vec<_>>().join(" ")); if q.end < d { p.proposals.push(q) } }
    p
}
const PLACES: [Place; 7] = [Place::Top, Place::Center, Place::Bottom, Place::TopLeft, Place::TopRight, Place::BottomLeft, Place::BottomRight];
trait Pipe: Sized { fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T { f(self) } }
impl<T> Pipe for T {}

#[test]
fn 무작위_편집이_맥_엔진과_같다() {
    let mut r = Rng(0x9E3779B97F4A7C15);
    for n in 0..400 {
        let p = random(&mut r);
        let ts = p.tokens();
        let s = call("compare", json!({ "project": p }), None).unwrap();
        same(&json!(p.segments()), &s["segments"], &format!("{n} 조각"));
        same(&json!(p.segments().iter().map(|s| p.windows_at(s)).collect::<Vec<_>>()), &s["windows"], &format!("{n} 작은 화면"));
        same(&json!(ts), &s["tokens"], &format!("{n} 대본"));
        same(&json!(p.spoken_layers()), &s["layers"], &format!("{n} 레이어"));
        let mut picked = transcript::Picked::new();
        for _ in 0..1 + r.n(8) { let i = r.n(ts.len()); picked.extend(i..(i + 1 + r.n(3)).min(ts.len())); }
        for edit in ["cut", "restore"] {
            let mut q = p.clone();
            if edit == "cut" { q.cut_tokens(&ts, &picked, &|t, lo, hi| t.max(lo).min(lo.max(hi))); } else { q.restore_tokens(&ts, &picked); }
            same(&json!(q), &call("compareEdit", json!({ "project": p, "edit": edit, "picked": picked }), None).unwrap(), &format!("{n} {edit}"));
        }
        let (a, b, t) = (r.f() * p.duration * 0.5, p.duration * (0.55 + r.f() * 0.2), p.duration * (0.8 + r.f() * 0.2));
        let mut q = p.clone(); q.move_range(a, b, t);
        same(&json!(q), &call("compareEdit", json!({ "project": p, "edit": "move", "a": a, "b": b, "t": t }), None).unwrap(), &format!("{n} 옮기기"));
        let mut q = p.clone(); q.remove_range(a, b);
        same(&json!(q), &call("compareEdit", json!({ "project": p, "edit": "remove", "a": a, "b": b }), None).unwrap(), &format!("{n} 빼기"));
        let mut q = p.clone(); let board = q.copy_range(a, b); q.paste(&board, t);
        same(&json!(q), &call("compareEdit", json!({ "project": p, "edit": "paste", "a": a, "b": b, "t": t }), None).unwrap(), &format!("{n} 복사해 붙이기"));
        let track = p.track();
        let c = &track[r.n(track.len())];
        let (x, y) = (c.start + (r.f() - 0.5) * c.length() * 0.8, c.end + (r.f() - 0.3) * 3.0);
        let mut q = p.clone(); q.trim(&c.id, x, y);
        same(&json!(q), &call("compareEdit", json!({ "project": p, "edit": "trim", "clip": c.id, "a": x, "b": y }), None).unwrap(), &format!("{n} 길이 바꾸기"));
    }
}

/// 실제로 저장된 편집들. DUOCUT_PROJECTS에 폴더를 주면 읽기만 한다.
#[test]
fn 저장된_편집을_그대로_읽는다() {
    // 통과한 시험의 글은 감춰지므로(eprintln!) 바로 쓴다.
    let Ok(dir) = std::env::var("DUOCUT_PROJECTS") else { use std::io::Write; let _ = writeln!(std::io::stderr(), "건너뜀: DUOCUT_PROJECTS에 편집 폴더를 적어 주어야 하는 시험입니다"); return };
    let mut n = 0;
    for f in std::fs::read_dir(dir).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "json")) {
        let raw = std::fs::read(f.path()).unwrap();
        let p = Project::load(&raw).expect("읽기");
        // 파일에 있던 값은 모두 그대로여야 한다. 예전 버전에 없던 설정은 기본값으로 채워진다.
        let (old, mut now): (Value, Value) = (serde_json::from_slice(&raw).unwrap(), json!(p));
        let had = old["settings"].as_object().unwrap().clone();
        now["settings"].as_object_mut().unwrap().retain(|k, _| had.contains_key(k));
        same(&now, &old, &f.file_name().to_string_lossy());
        let s = call("compare", json!({ "project": p }), None).unwrap();
        same(&json!(p.segments()), &s["segments"], "조각");
        n += 1;
    }
    println!("저장된 편집 {n}개 확인");
}

/// 무음 찾기. DUOCUT_VIDEO에 소리가 있는 영상을 주면 실제 소리로, 늘 무작위 소리로도 맞춰 본다.
#[test]
fn 무음_찾기가_맥_엔진과_같다() {
    let mut r = Rng(77);
    let mut all: Vec<Vec<f32>> = (0..200).map(|_| { let mut v = vec![]; while v.len() < 1500 { let (l, n) = (if r.f() < 0.5 { -20.0 } else { -60.0 }, 1 + r.n(90)); for _ in 0..n { v.push((l + r.f() * 14.0) as f32); } } v }).collect();
    if let Ok(f) = std::env::var("DUOCUT_VIDEO") {
        let e = Native::default();
        let (a, b) = (e.envelopes(&f).unwrap(), e.envelopes(&f).unwrap());
        let diff = a[0].iter().zip(&b[0]).filter(|(x, y)| x != y).count();
        println!("소리 두 번 읽기: {}칸 중 {diff}칸 다름", a[0].len());
        all.extend([a[0].clone(), b[0].clone()]);
    }
    for (n, db) in all.iter().enumerate() {
        let d = db.len() as f64 * analysis::WINDOW + 0.01;
        let mut p = Project::new("a", None, d, 0.0);
        if n % 3 == 0 { p.settings.silence_min = 0.5; p.settings.silence_pad = 0.1; }
        let s = call("compareSilence", json!({ "project": p, "db": db, "duration": d }), None).unwrap();
        let m = analysis::silences(db, &p.settings, d).map_or(Value::Null, |s| json!({ "ranges": s.ranges, "threshold": s.threshold }));
        if n >= 200 { println!("{m}"); }
        same(&m, &s, &format!("무음 {n}"));
    }
}
