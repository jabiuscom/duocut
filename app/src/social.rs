//! 올릴 준비: 곳마다의 규칙 확인, 제목과 설명 적어 두기, 챕터, 자막 파일, 표지, 쇼츠 만들기. 올리는 일은 사람이 한다(유튜브는 youtube.rs로, 나머지는 그곳의 화면에서).
use crate::{connect::Temp, projects, state::*};
use duocut_core::{voice, Kind, Post, Project};
use duocut_engine::Engine;
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::{Path, PathBuf}};

/// 올릴 곳의 규칙. 공식 안내에서 확인한 것만 적는다(2026-12-25). 확인하지 못한 값은 None이고, 화면에도 모른다고 적는다.
pub struct Place { pub id: &'static str, pub label: &'static str, pub title: Option<usize>, pub text: Option<usize>, pub tags: Option<usize>, pub tall: bool, pub long: Option<(f64, f64)>, pub size: Option<u64>, pub source: &'static str }
pub const PLACES: [Place; 4] = [
    // https://support.google.com/youtube/answer/57407 , https://support.google.com/youtube/answer/6390658
    Place { id: "youtube", label: "유튜브", title: Some(100), text: Some(5000), tags: Some(60), tall: false, long: None, size: None, source: "https://support.google.com/youtube/answer/57407" },
    // https://support.google.com/youtube/answer/15424877
    Place { id: "shorts", label: "쇼츠", title: Some(100), text: Some(5000), tags: Some(60), tall: true, long: Some((0.0, 180.0)), size: None, source: "https://support.google.com/youtube/answer/15424877" },
    // 바깥 프로그램이 올릴 때의 규칙이다. 앱에서 올릴 때는 조금 다를 수 있다.
    Place { id: "reels", label: "릴스", title: None, text: Some(2200), tags: Some(30), tall: true, long: Some((3.0, 900.0)), size: Some(300_000_000), source: "https://developers.facebook.com/docs/instagram-platform/instagram-graph-api/reference/ig-user/media" },
    // 길이는 계정마다 다르다.
    Place { id: "tiktok", label: "틱톡", title: None, text: None, tags: None, tall: true, long: Some((0.0, 600.0)), size: Some(4_000_000_000), source: "https://developers.tiktok.com/doc/content-posting-api-media-requirements" },
];
pub fn place(id: &str) -> Res<&'static Place> { PLACES.iter().find(|p| p.id == id).ok_or_else(|| format!("그런 곳은 없습니다: {id} (쓸 수 있는 이름: {})", PLACES.iter().map(|p| p.id).collect::<Vec<_>>().join(", "))) }

/// 결과 영상에서 본 영상이 시작하는 자리(인트로의 길이)
pub fn intro(c: &Core, p: &Project) -> f64 { p.settings.intro_path.as_ref().and_then(|f| c.probe(f).ok()).map_or(0.0, |x| x.duration) }
fn total(c: &Core, p: &Project) -> f64 { intro(c, p) + out_len(&p.segments()) + p.settings.outro_path.as_ref().and_then(|f| c.probe(f).ok()).map_or(0.0, |x| x.duration) }
fn clock(t: f64) -> String { let t = t.max(0.0) as u64; if t >= 3600 { format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60) } else { format!("{}:{:02}", t / 60, t % 60) } }
fn tags(text: &str) -> usize { text.split_whitespace().filter(|w| w.starts_with('#') && w.chars().count() > 1).count() }
/// 글자 수. 이모지처럼 두 칸으로 세는 곳이 있을 수 있어 넉넉히 센다.
fn count(s: &str) -> usize { s.encode_utf16().count() }

/// 제목 레이어로 만든 챕터. 유튜브의 규칙(0:00부터, 셋 이상, 하나에 10초 이상)에 맞춘다. https://support.google.com/youtube/answer/9884579
pub fn chapters(c: &Core, p: &Project) -> Res<Vec<(f64, String)>> {
    let (segs, before, end) = (p.segments(), intro(c, p), total(c, p));
    let mut v: Vec<(f64, String)> = p.proposals.iter().filter(|q| q.kind == Kind::Text && q.active() && segs.iter().any(|s| s.start < q.end && q.start < s.end))
        .filter_map(|q| { let t = q.text.as_deref()?.replace('*', "").split_whitespace().collect::<Vec<_>>().join(" "); (!t.is_empty()).then(|| ((before + Project::out_time(&segs, q.start)).floor(), t)) }).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    match v.first_mut() { Some(f) if f.0 < 10.0 => f.0 = 0.0, Some(_) => v.insert(0, (0.0, "시작".into())), None => {} }
    let mut out: Vec<(f64, String)> = vec![];
    for x in v { if out.last().is_none_or(|l| x.0 - l.0 >= 10.0) && end - x.0 >= 10.0 { out.push(x); } }
    if out.len() < 3 { return Err("챕터를 만들려면 제목이 셋 이상, 서로 10초 넘게 떨어져 있어야 합니다. 이야기가 바뀌는 곳마다 텍스트 탭에서 제목을 넣어 주세요".into()); }
    Ok(out)
}
pub fn chapter_text(c: &Core, p: &Project) -> Res<String> { Ok(chapters(c, p)?.iter().map(|(t, n)| format!("{} {n}", clock(*t))).collect::<Vec<_>>().join("\n")) }

/// 자막을 결과 영상의 시간으로 적은 SRT
pub fn srt(p: &Project, before: f64) -> Res<String> {
    let segs = p.segments();
    let mut v: Vec<(f64, f64, String)> = p.spoken_layers().iter().filter(|q| q.kind == Kind::Caption && q.active() && segs.iter().any(|s| s.start < q.end && q.start < s.end))
        .filter_map(|q| { let t = q.text.as_deref()?.replace('*', "").lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n"); let (a, b) = (Project::out_time(&segs, q.start), Project::out_time(&segs, q.end)); (!t.is_empty() && b - a > 0.05).then_some((a + before, b + before, t)) }).collect();
    if v.is_empty() { return Err("자막이 없습니다. 자막을 먼저 만들어 주세요".into()); }
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    for i in 1..v.len() { if v[i - 1].1 > v[i].0 && v[i].0 > v[i - 1].0 { v[i - 1].1 = v[i].0; } }   // 겹치면 받아 주지 않는 곳이 있다
    let at = |t: f64| { let ms = (t * 1000.0).round() as u64; format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000) };
    Ok(v.iter().enumerate().map(|(i, x)| format!("{}\n{} --> {}\n{}\n", i + 1, at(x.0), at(x.1), x.2)).collect::<Vec<_>>().join("\n"))
}
/// 완성 영상을 두는 폴더에 새 이름을 잡는다.
fn spot(c: &Core, p: &Project, tail: &str, ext: &str) -> Res<PathBuf> {
    let dir = c.exports();
    std::fs::create_dir_all(&dir).map_err(|e| format!("폴더를 만들지 못했습니다: {e}"))?;
    let base: String = name(p).chars().map(|c| if r#"/\:*?"<>|"#.contains(c) || c.is_control() { '-' } else { c }).collect();
    Ok((1..).map(|n| dir.join(if n == 1 { format!("{base} {tail}.{ext}") } else { format!("{base} {tail} {n}.{ext}") })).find(|f| !f.exists()).unwrap())
}
pub fn save_srt(c: &Core) -> Res<String> {
    let p = c.need()?;
    let (text, to) = (srt(&p, intro(c, &p))?, spot(c, &p, "자막", "srt")?);
    std::fs::write(&to, text).map_err(|e| format!("자막 파일을 저장하지 못했습니다: {e}"))?;
    Ok(to.to_string_lossy().into())
}
/// 그 시간의 장면을 표지로 쓸 그림으로 저장한다.
pub fn cover(c: &Core, time: f64) -> Res<String> {
    let p = c.need()?;
    let to = spot(c, &p, "표지", "jpg")?.to_string_lossy().to_string();
    c.engine.snapshot(&p, time.clamp(0.0, p.duration), None, &to)?;
    Ok(to)
}
/// 구간만 남긴 세로 사본을 만들어 연다. 원래 편집은 그대로 있다.
pub fn short(c: &Core, s: f64, e: f64) -> Res<String> {
    let p = c.need()?;
    let len = Project::out_time(&p.segments(), e) - Project::out_time(&p.segments(), s);
    if len < 0.5 { return Err("그 구간은 거의 다 잘려 있습니다. 다른 구간을 골라 주세요".into()); }
    c.flush()?;   // 저장하지 못한 편집을 두고 다른 것을 열지 않는다
    let id = projects::duplicate(c, &p.screen_path)?;
    c.open(&id, Some(""))?;
    let title = format!("{} 쇼츠", name(&p));
    c.edit(|q| {
        let d = q.duration;
        if e < d - 0.01 { q.remove_range(e, d); }
        if s > 0.01 { q.remove_range(0.0, s); }
        (q.canvas, q.quality, q.title, q.post, q.script, q.rank, q.settings.intro_path, q.settings.outro_path) = (Some(vec![1080, 1920]), None, Some(title), None, None, None, None, None);
    })?;
    Ok(format!("{len:.0}초짜리 세로 사본을 만들어 열었습니다{}. 원래 편집은 그대로 있습니다", if len > 180.0 { ". 쇼츠는 3분까지라서 더 줄여야 합니다" } else { "" }))
}

/// 올릴 글을 적어 둔다. 준 것만 바뀐다.
pub fn write(c: &Core, id: &str, title: Option<String>, text: Option<String>, tag: Option<String>) -> Res<()> {
    let id = place(id)?.id;
    if [&title, &text, &tag].into_iter().flatten().any(|t| t.chars().count() > 10_000) { return Err("글이 너무 깁니다".into()); }
    c.edit(|p| {
        let m = p.post.get_or_insert_default();
        let x = m.entry(id.into()).or_default();
        if let Some(t) = title { x.title = t; }
        if let Some(t) = text { x.text = t; }
        if let Some(t) = tag { x.tags = t; }
        if *x == Post::default() { m.remove(id); }
        if m.is_empty() { p.post = None; }
    })?;
    Ok(())
}
/// 그대로 붙여 넣을 글: 설명 다음에 해시태그
fn whole(x: &Post) -> String { [x.text.trim(), x.tags.trim()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n") }

/// 올릴 제목과 설명(해시태그까지)
pub fn words(c: &Core, id: &str) -> Res<(String, String)> { let x = c.need()?.post.and_then(|m| m.get(id).cloned()).unwrap_or_default(); Ok((x.title.trim().into(), whole(&x))) }

/// 올리기 전에 볼 것들. ok가 true면 맞음, false면 고칠 것, null이면 알림. heard면 마지막으로 내보낸 영상의 소리 크기도 잰다(긴 영상은 조금 걸린다).
pub fn check(c: &Core, id: &str, heard: bool) -> Res<Value> {
    let (at, p) = (place(id)?, c.need()?);
    let (len, (w, h)) = (total(c, &p), c.canvas(&p));
    let mut v: Vec<Value> = vec![];
    let mut say = |ok: Option<bool>, text: String| v.push(json!({ "ok": ok, "text": text }));
    if len <= 0.0 { say(Some(false), "영상이 비어 있습니다".into()); }
    let time = if len >= 60.0 { format!("{}분 {}초", (len / 60.0) as u64, (len % 60.0) as u64) } else { format!("{len:.0}초") };
    let span = |t: f64| if t >= 60.0 { format!("{}분", t / 60.0) } else { format!("{t}초") };
    match at.long {
        Some((_, hi)) if len > hi => say(Some(false), format!("길이가 {time}입니다. {}까지 올릴 수 있습니다", span(hi))),
        Some((lo, _)) if len < lo => say(Some(false), format!("길이가 {time}입니다. {} 넘게 만들어 주세요", span(lo))),
        Some((_, hi)) => say(Some(true), format!("길이 {time} ({}까지){}", span(hi), if at.id == "tiktok" { ". 계정마다 더 짧을 수 있습니다" } else { "" })),
        None => say(Some(true), format!("길이 {time}{}", if len <= 180.0 && h >= w { ". 정사각형이나 세로이고 3분을 넘지 않아서 쇼츠로 올라갑니다" } else { "" })),
    }
    let shape = if w > h { "가로" } else if w == h { "정사각형" } else { "세로" };
    match (at.tall, w > h) {
        (true, true) => say(Some(false), format!("화면이 가로({w}×{h})입니다. 세로로 바꾸거나 '쇼츠 만들기'로 사본을 만드세요")),
        (true, false) if w == h && at.id != "shorts" => say(None, format!("화면이 정사각형({w}×{h})입니다. 세로(9:16)를 권합니다")),
        _ => say(Some(true), format!("화면 {shape} {w}×{h}")),
    }
    let x = p.post.as_ref().and_then(|m| m.get(at.id)).cloned().unwrap_or_default();
    if let Some(n) = at.title { let k = count(x.title.trim()); say(if k == 0 { None } else { Some(k <= n) }, if k == 0 { "제목을 아직 적지 않았습니다".into() } else { format!("제목 {k}자 ({n}자까지)") }); if x.title.contains(['<', '>']) { say(Some(false), "제목에 < 나 >가 있으면 유튜브가 받지 않습니다".into()); } }
    let (body, k) = (whole(&x), count(&whole(&x)));
    if k == 0 { say(None, "설명을 아직 적지 않았습니다".into()); } else if let Some(n) = at.text { say(Some(k <= n), format!("설명 {k}자 ({n}자까지, 해시태그 포함)")); }
    let (n, many) = (tags(&body), tags(&x.tags));
    if let Some(m) = at.tags { if n > 0 { say(Some(n <= m), format!("해시태그 {n}개 ({m}개까지){}", if at.id == "youtube" || at.id == "shorts" { ". 앞의 셋이 제목 옆에 보입니다" } else { "" })); } }
    if !x.tags.trim().is_empty() && many < x.tags.split_whitespace().count() { say(Some(false), "해시태그 칸에 #으로 시작하지 않는 말이 있습니다".into()); }
    if at.id == "youtube" { match chapters(c, &p) { Ok(v) => { let on = v.iter().all(|x| body.contains(&clock(x.0))); say(on.then_some(true), if on { format!("챕터 {}개가 설명에 있습니다", v.len()) } else { format!("제목으로 챕터 {}개를 만들 수 있습니다", v.len()) }); } Err(_) => say(None, "챕터 없음 (제목을 셋 이상 넣으면 만들 수 있습니다)".into()) } }
    let caps = p.proposals.iter().filter(|q| q.kind == Kind::Caption).count();
    say(if caps > 0 { Some(true) } else { None }, if caps > 0 { format!("자막 {caps}개가 영상에 들어 있습니다") } else { "자막이 없습니다. 소리를 끄고 보는 사람이 많습니다".into() });
    let last = lock(&c.export).last.clone().filter(|f| Path::new(f).is_file());
    match &last {
        None => say(None, "이번에 켠 뒤로 내보낸 영상이 없습니다".into()),
        Some(f) => {
            let size = std::fs::metadata(f).map_or(0, |m| m.len());
            say(at.size.map(|m| size <= m).or(Some(true)), format!("내보낸 파일 {:.*}MB{}", (size < 10_000_000) as usize, size as f64 / 1e6, at.size.map_or(String::new(), |m| format!(" ({}까지)", if m >= 1_000_000_000 { format!("{}GB", m / 1_000_000_000) } else { format!("{}MB", m / 1_000_000) }))));
            if heard { match loudness(c, f)? { None => say(None, "내보낸 영상에 소리가 거의 없습니다".into()), Some((l, _)) => say(Some((-18.0..=-12.0).contains(&l)), format!("소리 크기 {l:.1} LUFS. {}", if l < -18.0 { "작은 편입니다. 목소리 탭의 '크기 맞추기'를 켜 보세요" } else if l > -12.0 { "큰 편이라 올린 곳에서 줄여서 틀 수 있습니다" } else { "알맞습니다" })) } }
        }
    }
    Ok(json!({ "place": at.id, "label": at.label, "rows": v, "source": at.source, "last": last, "title": x.title.trim(), "body": body }))
}
/// 파일의 소리 크기(LUFS)와 꼭대기(dB)
fn loudness(c: &Core, f: &str) -> Res<Option<(f64, f64)>> {
    if c.probe(f)?.audio == 0 { return Ok(None); }
    let raw = Temp::new(".pcm");
    let ch = c.engine.pcm(f, 0, &raw.0.to_string_lossy())?;
    voice::measure(&raw.0, ch)
}
/// 화면이 보여 줄 곳들
pub fn options() -> Value { json!(PLACES.iter().map(|p| (p.id, json!({ "label": p.label, "title": p.title, "text": p.text, "source": p.source }))).collect::<BTreeMap<_, _>>()) }
