//! 순위 쇼츠: 고른 영상들을 한꺼번에 살펴보고, 쓸 자리와 소리 크기를 정해 세로 영상으로 만든다. 놓는 자리는 core의 rank가 셈한다.
use crate::{clips, projects, state::*};
use duocut_core::{analysis::WINDOW, rank::{self, Part, Tone}, sound, Project, Rank, ACCENTS};
use serde_json::{json, Value};
use std::{path::Path, sync::atomic::{AtomicUsize, Ordering}};

/// 이름 속의 숫자를 크기대로 늘어놓기 위한 열쇠: 2.mp4가 10.mp4보다 앞에 온다.
fn natural(s: &str) -> String {
    let (mut out, mut run) = (String::new(), String::new());
    for c in s.to_lowercase().chars().chain(['\0']) {
        if c.is_ascii_digit() { run.push(c); continue; }
        if !run.is_empty() { out += &format!("{:0>20}", run); run.clear(); }
        out.push(c);
    }
    out
}
/// 여러 파일의 정보를 한꺼번에(넷씩) 읽어 둔다. 읽은 것은 기억되므로 뒤에 하나씩 보는 일이 금세 끝난다.
pub fn warm(c: &Core, paths: &[String]) {
    if paths.len() < 2 { return; }
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| for _ in 0..paths.len().min(4) { s.spawn(|| while let Some(p) = paths.get(next.fetch_add(1, Ordering::Relaxed)) { let _ = c.probe(p); }); });
}
/// 고르거나 끌어다 놓은 파일과 폴더를 살펴본다. 폴더는 바로 안의 영상만 이름 차례로 꺼낸다. 못 쓰는 것은 까닭을 적어 준다.
pub fn look(c: &Core, paths: &[String]) -> Vec<Value> {
    let mut all: Vec<String> = vec![];
    for p in paths {
        if !Path::new(p).is_dir() { all.push(p.clone()); continue; }
        let mut v: Vec<String> = entries(Path::new(p)).1.iter().map(|e| e.path().to_string_lossy().into_owned()).filter(|f| is_video(f) && !file_name(f).starts_with('.')).collect();
        v.sort_by_key(|f| natural(&file_name(f)));
        all.extend(v);
    }
    let mut seen = std::collections::HashSet::new();
    all.retain(|p| seen.insert(p.clone()));
    all.truncate(200);
    warm(c, &all);
    all.iter().map(|p| {
        let name = Path::new(&file_name(p)).file_stem().unwrap_or_default().to_string_lossy().replace('_', " ");
        match clips::check(c, p) { Ok(x) => json!({ "path": p, "name": name, "seconds": x.duration, "wide": x.width > x.height }), Err(e) => json!({ "path": p, "name": name, "error": e }) }
    }).collect()
}

/// 앱이 만들 수 있는 소리는 보관함에 한 번만 만들어 두고 계속 쓴다. (파일, 길이)
fn tone(c: &Core, name: &str, make: impl FnOnce() -> Vec<[f32; 2]>) -> Res<Tone> {
    let f = c.assets().join(format!("{}_{name}.wav", if crate::lang::foreign() { "Ranking" } else { "순위" }));
    let path = f.to_string_lossy().into_owned();
    if let Ok(x) = c.probe(&path) { if x.duration > 0.05 { return Ok(Tone { path, length: x.duration }); } }
    let x = make();
    std::fs::create_dir_all(c.assets()).and_then(|_| std::fs::write(&f, sound::wav(&x))).map_err(|e| format!("소리를 저장하지 못했습니다: {e}"))?;
    Ok(Tone { path, length: x.len() as f64 / 48000.0 })
}
fn effect(c: &Core, id: &str) -> Res<Tone> {
    let x = sound::effect(id).ok_or_else(|| format!("무료 효과음은 {} 가운데 고를 수 있습니다", sound::EFFECTS.map(|e| e.0).join(", ")))?;
    tone(c, id, || sound::both(x))
}
fn music(c: &Core, m: &str) -> Res<Option<String>> {
    if m.is_empty() { return Ok(None); }
    if sound::MOODS.iter().any(|x| x.0 == m) { return tone(c, m, || sound::music(m, 60.0)).map(|t| Some(t.path)); }
    if Path::new(m).is_file() && (is_sound(m) || is_video(m)) { return Ok(Some(m.into())); }
    Err(format!("배경음은 {} 가운데 고르거나 소리 파일을 고릅니다", sound::MOODS.map(|x| x.0).join(", ")))
}

/// 순위 쇼츠를 만든다. again이면 지금 열린 순위 쇼츠를 고쳐 만들고(되돌리기 한 번으로 돌아간다), 아니면 새 프로젝트로 연다.
pub fn build(c: &Core, mut r: Rank, again: bool) -> Res<String> {
    r.english = crate::lang::foreign();
    if r.items.len() < 2 { return Err("순위를 매기려면 영상이 두 개는 있어야 합니다".into()); }
    if r.items.len() > rank::MOST { return Err(format!("한 번에 {}개까지 넣을 수 있습니다", rank::MOST)); }
    if !ACCENTS.contains(&r.accent.as_str()) { return Err(format!("강조 색은 {} 가운데 고릅니다", ACCENTS.join(", "))); }
    if !r.seconds.is_finite() { return Err("초가 올바르지 않습니다".into()); }
    (r.seconds, r.fill) = (r.seconds.clamp(1.0, 60.0), if r.fill.is_finite() { r.fill.clamp(0.0, 1.0) } else { 0.0 });
    let was = if again { Some(c.need()?).filter(|p| p.rank.is_some()).ok_or("지금 열린 편집은 순위 쇼츠가 아닙니다")?.into() } else { None::<Project> };
    // 여기부터는 읽기만 한다. 하나라도 쓸 수 없으면 아무것도 바꾸지 않는다.
    warm(c, &r.items.iter().map(|i| i.path.clone()).collect::<Vec<_>>());
    let (mut parts, n) = (vec![], r.items.len());
    for (k, i) in r.items.iter().enumerate() {
        let d = clips::check(c, &i.path)?.duration;
        let want = i.seconds.filter(|s| s.is_finite()).unwrap_or(r.seconds).clamp(0.5, 600.0).min(d);
        let find = i.start.is_none() && d > want + 0.5;
        let db = if find || r.even && !i.mute { c.step(&format!("영상 살펴보는 중… {}/{n}", k + 1)); c.loudness(&i.path) } else { vec![] };
        let start = match i.start { Some(s) if s.is_finite() => s.clamp(0.0, d - want), _ if find => rank::loudest(&db, WINDOW, d, want), _ => 0.0 };
        parts.push(Part { start, end: start + want, volume: if r.even { rank::even(&db, WINDOW, start, start + want) } else { 1.0 } });
    }
    let tones = if r.sound.is_empty() { None } else { Some((effect(c, &r.sound)?, effect(c, "success")?)) };
    let song = music(c, &r.music)?;
    match was {
        Some(p) => { c.edit_same(&p, |p| p.put_rank(&r, &parts, tones, song))?; }
        None => {
            let name = r.title.replace('*', "");
            projects::create(c, &if name.trim().is_empty() { crate::lang::told("순위 쇼츠") } else { name.clone() }, (1080, 1920), "#101014")?;
            c.edit(|p| p.put_rank(&r, &parts, tones, song))?;
        }
    }
    c.seek(0.0);
    let all: f64 = parts.iter().map(|p| p.end - p.start).sum();
    Ok(format!("영상 {n}개로 {all:.0}초짜리 순위 쇼츠를 만들었습니다{}", if all > 180.0 { ". 쇼츠는 3분까지라서 더 줄여야 합니다" } else { "" }))
}
