//! 프로젝트 목록과 새로 만들기, 옮겨진 원본 다시 잇기.
//! 공개 전의 맥용 앱(DuoCut 1)에서 하던 편집이 있으면 목록에 함께 보인다. 그 파일은 읽기만 한다.
use crate::{clips, prefs, state::*};
use duocut_core::{Clip, Project, Shape};
use duocut_engine::Engine;
use serde_json::{json, Value};
use std::{collections::{BTreeMap, HashMap, HashSet}, io::ErrorKind, path::{Path, PathBuf}, sync::Arc, time::UNIX_EPOCH};

pub fn old_dir() -> PathBuf { prefs::env_dir("DUOCUT_OLD").unwrap_or_else(|| dirs::data_dir().unwrap_or_default().join("DuoCut/projects")) }
/// 예전 앱에서 하던 이 녹화의 편집. 목록에서 지운 것은 없는 것으로 친다.
pub fn old_file(c: &Core, id: &str) -> Option<PathBuf> {
    let (dir, name) = (lock(&c.files_of).old.clone(), file_name(id) + ".json");
    (!hidden(c).contains(&name)).then(|| dir.join(name)).filter(|f| f.is_file())
}
/// 목록에서 감춘 예전 편집의 파일 이름들
fn hidden(c: &Core) -> HashSet<String> { std::fs::read(c.data.join("hidden.json")).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default() }
fn hide(c: &Core, id: &str) -> Res<()> {
    let mut h = hidden(c);
    h.insert(file_name(id) + ".json");
    prefs::write(&c.data.join("hidden.json"), json!(h).to_string().as_bytes()).map_err(|e| format!("목록에서 지우지 못했습니다: {}", prefs::why(&e)))
}

/// 저장된 편집 하나에서 목록과 파일 찾기에 쓰는 것만 추린 것
pub struct Card {
    pub file: PathBuf,
    /// 편집의 주인(녹화나 프로젝트)을 가리는 이름
    key: String,
    id: String, name: String, date: f64, length: f64, recording: bool,
    /// 편집이 쓰는 파일들과, 그 가운데 목록에 그림으로 보일 첫 영상
    used: Vec<String>, first: Option<String>,
    /// 처음 연 녹화 파일의 길이
    own: f64,
    /// 열어 보기만 하고 아무것도 하지 않은 편집인지
    empty: bool,
}
impl Card {
    fn new(c: &Core, file: &Path, at: Stamp, p: &Project) -> Card {
        let new = Project { screen_duration: p.screen_duration, ..Project::new(&p.screen_path, p.face_path.as_deref(), p.duration, p.face_duration) };
        let mut begun = new.clone();
        c.begin(&mut begun);   // 처음 설정을 정해 두었으면, 열어 보기만 한 편집에도 그 설정이 들어 있다
        // 길이를 적어 두기 전의 편집이면 짐작한다. 자르지 않았으면 그 길이이고, 잘랐으면 쓴 데까지만 안다.
        let own = p.screen_duration.unwrap_or_else(|| p.track().iter().filter(|k| k.path == p.screen_path).map(|k| k.end).fold(0.0, f64::max));
        Card { file: file.into(), key: key_of(&p.screen_path), id: p.screen_path.clone(), name: name(p), date: at.and_then(|x| x.0.duration_since(UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64()), length: out_len(&p.segments()), recording: !p.standalone(),
            used: used(p), first: p.track().iter().find(|c| blank_color(&c.path).is_none()).map(|c| c.path.clone()), own, empty: *p == new || *p == begun }
    }
}
/// 폴더에 있는 편집 파일들을 추려 준다. 지난번 그대로인 파일은 다시 읽지 않는다. 읽지 못한 것은 None.
fn cards(c: &Core, dir: &Path) -> Vec<(PathBuf, Option<Arc<Card>>)> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "json"));
    files.filter_map(|f| {
        let now = stamp_of(&f);
        now?;
        let known = lock(&c.files_of).cards.get(&f).filter(|x| x.0 == now).map(|x| x.1.clone());
        if let Some(x) = known { return Some((f, x)); }
        let Ok(d) = std::fs::read(&f) else { return Some((f, None)) };   // 잠깐 못 읽은 것일 수 있어 기억하지 않는다
        let x = Project::load(&d).map(|p| Arc::new(Card::new(c, &f, now, &p)));
        lock(&c.files_of).cards.insert(f.clone(), (now, x.clone()));
        Some((f, x))
    }).collect()
}
fn ours(c: &Core) -> Vec<(PathBuf, Option<Arc<Card>>)> { cards(c, &c.data.join("projects")) }
/// 저장된 편집들(편집의 주인 → 추린 것). 주인이 같은 파일이 둘이면 쓰고 있는 것, 무언가 해 둔 것, 새것의 차례로 고른다.
pub fn saved(c: &Core) -> BTreeMap<String, Arc<Card>> {
    let at = lock(&c.files_of).at.clone();
    let rank = |x: &Card| (at.get(&x.key) == Some(&x.file), !x.empty, x.date);
    let mut out: BTreeMap<String, Arc<Card>> = BTreeMap::new();
    for x in ours(c).into_iter().filter_map(|x| x.1) { if out.get(&x.key).is_none_or(|y| rank(&x) > rank(y)) { out.insert(x.key.clone(), x); } }
    out
}
/// 저장된 편집 가운데 이 파일을 쓰는 것이 있는지
pub fn uses(c: &Core, path: &str) -> bool { ours(c).into_iter().filter_map(|x| x.1).any(|x| x.used.iter().any(|f| f == path)) }
/// 읽지 못한 편집 파일들. 건드리지 않고 시작 화면에 이름만 보인다.
pub fn broken(c: &Core) -> Vec<PathBuf> { ours(c).into_iter().filter(|x| x.1.is_none()).map(|x| x.0).collect() }
/// 그 가운데 이름으로 보아 이 녹화의 편집인 것. 내용이 깨진 것이면 그 이름을 주고, 잠깐 못 읽는 것이면 여는 일을 그만두게 한다.
pub fn damaged(c: &Core, screen: &str) -> Res<Option<String>> {
    let (n, name) = (short_name(screen), |f: &PathBuf| file_name(&f.to_string_lossy()));
    let Some(f) = broken(c).into_iter().find(|f| name(f).strip_prefix(&n).is_some_and(|x| x == ".json" || x.starts_with('-'))) else { return Ok(None) };
    match std::fs::read(&f) { Err(e) if e.kind() != ErrorKind::NotFound => Err(unread(screen, &e)), _ => Ok(Some(name(&f))) }
}
pub fn unread(screen: &str, e: &std::io::Error) -> String { format!("저장된 편집을 읽지 못했습니다. 잠시 뒤 다시 열어 주세요: {} ({})", file_name(screen), prefs::why(e)) }

/// 파일에 적혀 있던 것(was)이 다시 쓰면(now) 사라지거나 달라지는지. 비어 있는 값과 새로 생긴 이름은 치지 않는다.
fn loses(was: &Value, now: &Value) -> bool {
    match was {
        Value::Null => false,
        Value::Object(o) => o.iter().any(|(k, v)| loses(v, now.get(k).unwrap_or(&Value::Null))),
        Value::Array(a) => a.iter().enumerate().any(|(i, v)| loses(v, now.get(i).unwrap_or(&Value::Null))),
        Value::Number(n) => n.as_f64().zip(now.as_f64()).is_none_or(|(a, b)| (a - b).abs() > 1e-6),
        _ => was != now,
    }
}
/// 편집 파일을 덮어쓰기 전에 부른다. 이 앱이 쓴 그대로가 아니고, 이 버전이 읽지 못하는 것(더 새 버전의 값, 깨진 항목)이 들어 있으면 원래 파일을 옆에 남긴다.
/// 남기지 못하면 덮어쓰지도 않는다.
pub fn spare(c: &Core, f: &Path) -> Res<()> {
    if lock(&c.files_of).kept.get(f).is_some_and(|x| *x == stamp_of(f)) { return Ok(()); }
    match std::fs::read(f) {
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(prefs::why(&e)),
        Ok(raw) => if serde_json::from_slice(&raw).ok().zip(Project::load(&raw)).is_none_or(|(was, p)| loses(&was, &json!(p))) {
            let to = prefs::aside(f).map_err(|e| format!("원래 파일을 남겨 두지 못했습니다: {}", prefs::why(&e)))?;
            (c.emit)("error", json!(format!("이 버전이 읽지 못하는 내용이 편집 파일에 들어 있습니다. 읽은 것만 열었고, 원래 파일은 따로 남겨 두었습니다: {}", file_name(&to.to_string_lossy()))));
        }
    }
    Ok(())
}

pub fn list(c: &Core) -> Vec<Value> {
    let (skip, now, old) = (hidden(c), c.project().map(|p| key_of(&p.screen_path)), lock(&c.files_of).old.clone());
    let mut found: BTreeMap<String, Arc<Card>> = cards(c, &old).into_iter().filter(|(f, _)| !skip.contains(&file_name(&f.to_string_lossy()))).filter_map(|x| x.1).map(|x| (x.key.clone(), x)).collect();
    found.extend(saved(c));   // 뒤엣것(이 앱의 편집)이 이긴다
    // 여러 편집이 같은 파일을 쓴다. 네트워크 폴더에서는 하나 보는 데도 오래 걸려서 파일마다 한 번만 본다.
    let mut seen: HashMap<String, bool> = HashMap::new();
    let mut gone = |f: &String| *seen.entry(f.clone()).or_insert_with(|| !Path::new(f).is_file());
    let mut out: Vec<Value> = found.into_values().map(|x| {
        let pic = x.file.with_extension("jpg");
        json!({ "id": x.id, "name": x.name, "date": x.date, "duration": x.length, "recording": x.recording, "open": now.as_ref() == Some(&x.key),
            // lost: 편집이 쓰는데 옮기거나 지워서 찾을 수 없는 파일의 자리. gone: 그 가운데 처음 연 녹화가 있어서 열 수도 없는지.
            "lost": x.used.iter().filter(|f| gone(f)).collect::<Vec<_>>(), "gone": x.recording && x.used.contains(&x.id) && gone(&x.id),
            "picture": pic.is_file().then(|| pic.to_string_lossy().to_string()).or(x.first.clone()), "old": !x.file.starts_with(&c.data) })
    }).collect();
    out.sort_by(|a, b| b["date"].as_f64().unwrap_or(0.0).total_cmp(&a["date"].as_f64().unwrap_or(0.0)));
    out
}

fn title(s: &str) -> Option<String> { Some(s.trim().chars().take(60).collect::<String>()).filter(|s| !s.is_empty()) }
pub fn check_color(s: &str) -> Res<String> {
    let s = s.trim();
    if s.len() == 7 && s.strip_prefix('#').is_some_and(|h| h.chars().all(|c| c.is_ascii_hexdigit())) { Ok(s.to_uppercase()) } else { Err("색은 #RRGGBB로 적어 주세요".into()) }
}

pub fn create(c: &Core, name: &str, canvas: (i64, i64), background: &str) -> Res<String> {
    let color = check_color(background)?;
    c.engine.blank(&color)?;
    let id = format!("project-{}", duocut_core::new_id() + &duocut_core::new_id());
    let mut p = Project::new(&id, None, 0.0, 0.0);
    p.clips = Some(vec![]);
    p.title = title(name);
    p.canvas = Some(vec![canvas.0, canvas.1]);
    p.background = Some(color);
    c.begin(&mut p);
    c.show(p)?;
    Ok(id)
}
/// 영상 파일들로 시작한다. 크기는 첫 영상을 따른다.
pub fn from_videos(c: &Core, paths: &[String]) -> Res<String> {
    let first = paths.first().ok_or("영상을 골라 주세요")?;
    // 하나라도 쓸 수 없으면 시작하지 않는다. 먼저 만들고 넣다가 실패하면 빈 프로젝트가 남는다.
    crate::rank::warm(c, paths);
    let x = paths.iter().map(|p| clips::check(c, p)).collect::<Res<Vec<_>>>()?.remove(0);
    let even = |v: f64| ((v / 2.0).round() as i64 * 2).clamp(64, 8192);
    let id = create(c, Path::new(&file_name(first)).file_stem().unwrap_or_default().to_string_lossy().as_ref(), (even(x.width), even(x.height)), "#101014")?;
    clips::add(c, paths, None, None)?;
    c.seek(0.0);
    Ok(id)
}

/// (편집, 그 파일, 예전 앱의 것인지)
pub fn load(c: &Core, id: &str) -> Res<(Project, PathBuf, bool)> {
    let read = |f: PathBuf, old| std::fs::read(&f).ok().and_then(|d| Project::load(&d)).filter(|p| key_of(&p.screen_path) == key_of(id)).map(|p| (p, f, old));
    read(c.file(id), false).or_else(|| read(old_file(c, id)?, true)).ok_or("그런 프로젝트가 없습니다".into())
}
pub fn rename(c: &Core, id: &str, to: &str) -> Res<()> {
    let to = title(to);
    if c.project().is_some_and(|p| p.screen_path == id) { return c.edit(|p| p.title = to).map(|_| ()); }
    let (mut p, f, old) = load(c, id)?;
    p.title = to;
    c.save(&p)?;
    if old { let _ = std::fs::copy(f.with_extension("jpg"), c.file(id).with_extension("jpg")); }
    c.changed();
    Ok(())
}
pub fn duplicate(c: &Core, id: &str) -> Res<String> {
    let (mut p, f, _) = match c.project() { Some(p) if p.screen_path == id => (p, c.file(id), false), _ => load(c, id)? };
    // 녹화의 사본은 싱크 값을 영상마다 적어 두고 독립한 프로젝트가 된다.
    let clips: Vec<Clip> = p.track().into_iter().map(|k| Clip { offset: k.face.is_some().then(|| p.face_offset(&k)), ..k }).collect();
    p.title = title(&format!("{} 사본", name(&p)));
    // 녹화가 있는 디스크가 빠져 있으면 크기를 알 수 없다. 짐작한 크기를 적으면 세로 녹화가 가로로 굳는다. 비워 두면 넣은 영상을 따른다.
    if p.canvas.is_none() && duocut_engine::leading(&p).is_some_and(|f| c.probe(&f).is_ok_and(|x| x.width > 1.0)) { let s = c.canvas(&Project { quality: None, ..p.clone() }); p.canvas = Some(vec![s.0, s.1]); }
    p.clips = Some(clips);
    p.proposals.retain(|q| q.kind != duocut_core::Kind::Sync);
    p.screen_path = format!("project-{}", duocut_core::new_id() + &duocut_core::new_id());
    p.face_path = None;
    p.screen_duration = None;
    c.save(&p)?;
    let _ = std::fs::copy(f.with_extension("jpg"), c.file(&p.screen_path).with_extension("jpg"));
    c.changed();
    Ok(p.screen_path)
}
/// 편집 파일만 휴지통으로 보낸다. 영상은 그대로다. 예전 앱의 편집은 목록에서만 감춘다.
pub fn trash(c: &Core, id: &str) -> Res<String> {
    let (_, f, old) = load(c, id)?;
    if !old {
        #[allow(unused_mut)] let mut t = trash::TrashContext::default();
        #[cfg(target_os = "macos")] { use trash::macos::{DeleteMethod, TrashContextExtMacos}; t.set_delete_method(DeleteMethod::NsFileManager); }
        t.delete(&f).map_err(|e| format!("휴지통으로 보내지 못했습니다: {e}"))?;
        // 열려 있던 것이면 저장하지 않고 닫는다. 저장하면 방금 버린 것이 되살아난다.
        if c.project().is_some_and(|p| key_of(&p.screen_path) == key_of(id)) { c.close(true)?; }
        let _ = std::fs::remove_file(f.with_extension("jpg"));
        c.forget(id);
    }
    // 예전 앱의 편집은 이름이 같아도 다른 녹화의 것일 수 있다.
    let old = old || load(c, id).is_ok_and(|x| x.2);
    if old { hide(c, id)?; }
    c.changed();
    Ok(if old { "목록에서 지웠습니다. 예전 DuoCut의 편집 파일은 그대로 있습니다" } else { "프로젝트를 휴지통으로 보냈습니다. 영상 파일은 그대로입니다" }.into())
}

/// shape: wide/square/tall, original이면 따르는 영상(duocut_engine::leading)의 크기. quality: 1080p/4k, original이면 정해 둔 크기 그대로
pub fn set(c: &Core, name: Option<String>, shape: Option<String>, quality: Option<String>, background: Option<String>) -> Res<()> {
    let p = c.need()?;
    let canvas = match shape.as_deref() {
        None => None,
        Some("original") => Some(None),
        Some(s) => { let k = Shape::parse(s).ok_or("모양은 wide, square, tall, original 중 하나입니다")?.size(); Some(Some(vec![k.0, k.1])) }
    };
    let fine = match quality.as_deref().map(str::to_ascii_lowercase).as_deref() { None => None, Some("original") => Some(None), Some("1080p") => Some(Some(1080)), Some("4k") => Some(Some(2160)), _ => return Err("해상도는 original, 1080p, 4k 중 하나입니다".into()) };
    let color = background.map(|b| check_color(&b)).transpose()?;
    let blank = match &color { Some(h) if *h != crate::state::color(&p) || p.background.is_none() => Some(c.engine.blank(h)?), _ => None };
    let was = crate::state::color(&p);   // 따로 색을 고른 빈 화면은 그대로 둔다
    c.edit(|p| {
        if let Some(n) = name { p.title = title(&n); }
        if let Some(k) = canvas { p.canvas = k; }
        if let Some(q) = fine { p.quality = q; }
        if let Some(h) = color { p.background = Some(h); }
        if let (Some(b), Some(cs)) = (blank, p.clips.as_mut()) { for k in cs { if blank_color(&k.path).is_some_and(|h| h.eq_ignore_ascii_case(&was)) { k.path = b.clone(); } } }
    })?;
    Ok(())
}

// 원본 파일의 자리

/// 편집에 적힌 파일 자리를 하나씩 보여 준다(빈 화면은 뺀다).
fn each(p: &mut Project, mut f: impl FnMut(&mut String)) {
    let mut f = |x: &mut String| if blank_color(x).is_none() { f(x) };
    if !p.standalone() { f(&mut p.screen_path); }
    let s = &mut p.settings;
    for x in [&mut p.face_path, &mut s.music_path, &mut s.intro_path, &mut s.outro_path].into_iter().flatten() { f(x); }
    for k in p.clips.iter_mut().flatten() { f(&mut k.path); if let Some(x) = &mut k.face { f(x); } for x in &mut k.cams { f(&mut x.path); } }
    for x in p.proposals.iter_mut().filter_map(|q| q.path.as_mut()) { f(x); }
}
/// 편집이 쓰는 파일들. 같은 것은 한 번만. 처음 연 녹화와 그 얼굴은 타임라인에서 다 뺐으면 이제 쓰지 않는 파일이다.
pub fn used(p: &Project) -> Vec<String> {
    let (mut v, mut q, track): (Vec<String>, _, _) = (vec![], p.clone(), p.track());
    if !track.iter().any(|k| k.path == p.screen_path) { q.screen_path = "project-".into(); }
    if !track.iter().any(|k| k.face == p.face_path) { q.face_path = None; }
    each(&mut q, |f| if !v.contains(f) { v.push(f.clone()); });
    v
}
/// 없어진 파일을 find가 찾아 준 새 자리로 바꾼다.
fn rewire(p: &mut Project, find: impl Fn(&str) -> Option<String>) {
    let new = |f: &str| if Path::new(f).is_file() { None } else { find(f) };
    each(p, |f| if let Some(t) = new(f) { *f = t; });
    for i in p.rank.iter_mut().flat_map(|r| &mut r.items) { if let Some(t) = new(&i.path) { i.path = t; } }
    if let Some(w) = p.words.take() { p.words = Some(w.into_iter().map(|(k, v)| (new(&k).unwrap_or(k), v)).collect()); }
}
/// 찾을 수 없는 파일이 있으면, 그래서 어떻게 되는지 알려 주는 말.
/// 이어 붙인 영상이나 그 얼굴이 하나라도 없으면 엔진은 전체를 만들지 못한다. 위에 얹은 그림이나 소리가 없으면 그것만 빠진다.
pub fn lost(p: &Project) -> Vec<String> {
    let (track, gone) = (p.track(), used(p).into_iter().filter(|f| !Path::new(f).is_file()).collect::<Vec<_>>());
    let names = |ok: &dyn Fn(&str) -> bool| gone.iter().filter(|f| ok(f)).map(|f| file_name(f)).collect::<Vec<_>>().join(", ");
    let (clip, face, cam) = (|f: &str| track.iter().any(|k| k.path == f), |f: &str| track.iter().any(|k| k.face.as_deref() == Some(f)), |f: &str| track.iter().any(|k| k.cams.iter().any(|x| x.path == f)));
    let (clips, faces, cams) = (names(&clip), names(&|f| face(f) && !clip(f)), names(&|f| cam(f) && !face(f) && !clip(f)));
    let rest = names(&|f| !clip(f) && !face(f) && !cam(f));
    let again = "시작 화면에서 이 프로젝트의 '파일 다시 찾기'로 이을 수 있습니다";
    [(!clips.is_empty()).then(|| format!("영상 파일을 찾을 수 없어 미리보기와 내보내기가 되지 않습니다: {clips}. {again}")),
        (!faces.is_empty()).then(|| format!("얼굴 영상을 찾을 수 없어 미리보기와 내보내기가 되지 않습니다: {faces}. {again}. 얼굴 없이 계속하려면 영상을 고르고 오른쪽의 '얼굴 빼기'를 누르세요")),
        (!cams.is_empty()).then(|| format!("카메라 영상을 찾을 수 없어 미리보기와 내보내기가 되지 않습니다: {cams}. {again}. 그 카메라 없이 계속하려면 영상을 고르고 오른쪽에서 그 카메라를 빼세요")),
        (!rest.is_empty()).then(|| format!("찾을 수 없는 파일은 빠진 채로 보입니다: {rest}"))].into_iter().flatten().collect()
}
/// 파일이 있던 디스크가 지금 연결되어 있는지. 디스크를 빼 두었을 뿐이면 파일이 없어진 것이 아니다.
fn there(path: &str) -> bool {
    let p = Path::new(path);
    // 맥은 바깥 디스크와 네트워크 폴더를 /Volumes 아래에 붙인다. 윈도우에서는 드라이브나 네트워크 폴더가 통째로 사라진다.
    match p.strip_prefix("/Volumes").ok().and_then(|r| r.components().next()) { Some(v) => Path::new("/Volumes").join(v).exists(), None => p.ancestors().last().is_none_or(Path::exists) }
}
/// 없어진 파일(was) 대신 이 파일을 써도 되는지. 이름만 보고 찾은 것(guess)이면, 길이를 아는 영상은 길이도 같아야 한다.
fn fits(c: &Core, p: &Project, was: &str, file: &str, guess: bool) -> Res<()> {
    let (track, n) = (p.track(), file_name(file));
    let end = track.iter().filter(|k| k.path == was).map(|k| k.end).fold(0.0, f64::max);
    let (screen, face) = (p.screen_path == was, p.face_path.as_deref() == Some(was));
    if end == 0.0 && !screen && !face && !track.iter().any(|k| k.face.as_deref() == Some(was) || k.cams.iter().any(|x| x.path == was)) {
        // 얹은 그림이나 소리는 같은 종류면 된다.
        return if !Path::new(file).is_file() { Err(format!("파일이 없습니다: {n}")) } else if [is_video, is_image, is_sound].iter().any(|k| k(was) && k(file)) { Ok(()) } else { Err(format!("{}과(와) 종류가 다른 파일입니다: {n}", file_name(was))) };
    }
    let len = clips::check(c, file)?.duration;
    let own = if screen { p.screen_duration.or(p.clips.is_none().then_some(p.duration)) } else if face { Some(p.face_duration).filter(|d| *d > 0.0) } else { None };
    if len + 0.1 < end { return Err(format!("편집에 쓴 것보다 짧은 영상입니다: {n} ({end:.1}초까지 썼는데 이 파일은 {len:.1}초입니다)")); }
    if guess && own.is_some_and(|d| (d - len).abs() > 0.1) { return Err(format!("이름은 같지만 길이가 다른 영상이라 잇지 않았습니다: {n}")); }
    Ok(())
}
/// 두 경로가 뒤에서부터 몇 마디나 같은지. 파일 이름이 다르면 0.
fn tail(a: &str, b: &str) -> usize {
    let parts = |x: &str| Path::new(x).components().rev().map(|c| key_of(&c.as_os_str().to_string_lossy())).collect::<Vec<_>>();
    parts(a).iter().zip(&parts(b)).take_while(|x| x.0 == x.1).count()
}
/// 파일 하나가 was에서 now로 옮겨졌을 때 다른 파일들도 있을 만한 곳의 파일들: 폴더째 옮겼으면 앞부분만 다른 같은 자리, 아니면 그 파일의 옆.
fn around(was: &str, now: &str, gone: &[String]) -> Vec<PathBuf> {
    let (n, up) = (tail(was, now), |x: &str, n: usize| Path::new(x).ancestors().nth(n).map(Path::to_path_buf));
    let mut dirs: Vec<PathBuf> = up(now, 1).into_iter().collect();
    if let (true, Some(from), Some(to)) = (n > 0, up(was, n), up(now, n)) { dirs.extend(gone.iter().filter_map(|g| Some(to.join(Path::new(g).strip_prefix(&from).ok()?).parent()?.to_path_buf()))); }
    dirs.sort();
    dirs.dedup();
    dirs.iter().flat_map(|d| entries(d).1).map(|e| e.path()).filter(|f| f != Path::new(now)).collect()
}
/// 없어진 파일마다 files에서 이름이 같고 써도 되는 것을 찾는다. (이은 것, 잇지 못한 까닭)
/// 카메라 파일은 폴더마다 이름이 같아서 위쪽 폴더의 이름까지 더 길게 같은 것을 고르고, 우열이 없으면 고르지 않는다. 한 파일을 두 자리에 주지도 않는다.
fn seek(c: &Core, p: &Project, gone: &[String], files: &[PathBuf]) -> (BTreeMap<String, String>, Vec<String>) {
    let (mut all, mut new, mut why, used): (Vec<(&String, String, usize)>, _, _, _) = (vec![], BTreeMap::new(), vec![], used(p));
    for g in gone {
        let (n, mut bad) = (all.len(), None);
        for f in files.iter().map(|f| f.to_string_lossy().to_string()).filter(|f| tail(g, f) > 0 && !used.contains(f)) {
            match fits(c, p, g, &f, true) { Ok(_) => { let t = tail(g, &f); all.push((g, f, t)); } Err(e) => bad = Some(e) }
        }
        if all.len() == n { why.extend(bad); }
    }
    while let Some((g, f, _)) = all.iter().find(|x| all.iter().all(|y| (y.0 != x.0) == (y.1 != x.1) || y.2 < x.2)).cloned() {
        all.retain(|y| y.0 != g && y.1 != f);
        new.insert(g.clone(), f);
    }
    for g in gone {
        let v: Vec<String> = all.iter().filter(|x| x.0 == g).filter_map(|x| Path::new(&x.1).parent()).map(|d| file_name(&d.to_string_lossy())).collect();
        if !v.is_empty() { why.push(format!("이름이 같은 파일이 여럿이라 고르지 못했습니다: {} ({})", file_name(g), v.join(", "))); }
    }
    (new, why)
}
/// 이 녹화가 다른 폴더에서 옮겨 온 것이면, 옮기기 전에 하던 편집에 새 자리를 적어서 준다. 파일은 하던 것을 그대로 쓴다.
/// 이름과 길이가 같고 예전 자리에서 정말로 없어졌을 때만 그렇게 본다. 디스크를 빼 두었거나, 그 녹화를 이제 쓰지 않는 편집이거나, 맞는 편집이 둘 이상이면 건드리지 않는다.
pub fn moved_here(c: &Core, screen: &str, length: f64, said: &mut Vec<String>) -> Option<Project> {
    let mut all: Vec<Arc<Card>> = saved(c).into_values().filter(|x| x.recording && x.used.contains(&x.id) && tail(&x.id, screen) > 0 && (x.own - length).abs() < 0.1 && matches!(Path::new(&x.id).try_exists(), Ok(false)) && there(&x.id)).collect();
    if all.iter().any(|x| !x.empty) { all.retain(|x| !x.empty); }
    let [x] = &all[..] else { return None };
    let old = Project::load(&std::fs::read(&x.file).ok()?)?;
    // 함께 옮긴 다른 파일들도 찾는다.
    let gone: Vec<String> = used(&old).into_iter().filter(|f| *f != x.id && !Path::new(f).is_file() && there(f)).collect();
    let mut new = seek(c, &old, &gone, &around(&x.id, screen, &gone)).0;
    new.insert(x.id.clone(), screen.into());
    let mut p = old;
    rewire(&mut p, |f| new.get(f).cloned());
    p.screen_duration = Some(length);
    // 하던 파일에 새 자리를 적는다. 그래도 다른 녹화였을 때를 위해 원래 것을 옆에 남긴다. 남기거나 적지 못했으면 하던 파일은 그대로 두고 새 파일에 저장하게 된다.
    if prefs::aside(&x.file).is_ok() { let _ = c.save_to(&x.file, &p); }
    if !x.empty { said.push(format!("다른 폴더에서 옮긴 녹화로 보고, 전에 하던 편집을 이어서 열었습니다. 예전 자리: {}", x.id)); }
    Some(p)
}
/// 옮긴 파일들을 다시 잇는다. folder를 주면 그 폴더와 바로 아래 폴더에서 이름으로 찾는다.
/// file을 주면 이름이 달라도 lost(편집에 적힌 자리) 대신 쓰고, 함께 없어진 다른 파일은 그 둘레에서 이름으로 찾는다.
/// 잘못 이으면 자른 곳과 자막이 엉뚱한 영상에 놓이므로, 어느 것인지 분명하지 않으면 잇지 않고 까닭을 알려 준다.
pub fn relink(c: &Core, id: &str, folder: Option<&str>, file: Option<&str>, lost: Option<&str>) -> Res<String> {
    let open = |id: &str| c.project().is_some_and(|p| key_of(&p.screen_path) == key_of(id));
    if open(id) { return Err("열려 있는 프로젝트입니다. 시작 화면으로 나간 뒤 다시 해 주세요".into()); }
    let (was, from, old) = load(c, id)?;
    let gone: Vec<String> = used(&was).into_iter().filter(|f| !Path::new(f).is_file()).collect();
    let (new, why) = match (file, folder) {
        (Some(f), _) => {
            let g = gone.iter().find(|g| lost.map_or(gone.len() == 1, |l| l == *g)).ok_or("어느 파일을 대신할지 다시 골라 주세요")?;
            fits(c, &was, g, f, false)?;
            let rest: Vec<String> = gone.iter().filter(|x| *x != g).cloned().collect();
            let (mut new, why) = seek(c, &was, &rest, &around(g, f, &rest));
            new.insert(g.clone(), f.into());
            (new, why)
        }
        (None, Some(d)) => { let (below, top) = entries(Path::new(d)); seek(c, &was, &gone, &top.into_iter().chain(below.iter().flat_map(|d| entries(&d.path()).1)).map(|e| e.path()).collect::<Vec<_>>()) }
        (None, None) => return Err("폴더나 파일을 골라 주세요".into()),
    };
    let left: Vec<String> = gone.iter().filter(|g| !new.contains_key(*g)).map(|g| file_name(g)).collect();
    let why = if why.is_empty() { String::new() } else { format!("\n{}\n맞는 파일이 있으면 '파일 고르기'로 직접 골라 주세요", why.join("\n")) };
    if new.is_empty() { return Err(format!("그 폴더에서 이을 파일을 찾지 못했습니다: {}{why}", left.join(", "))); }
    let n = new.len();
    let mut p = was.clone();
    rewire(&mut p, |f| new.get(f).cloned());
    if p.screen_path != was.screen_path { let d = c.probe(&p.screen_path)?.duration; p.screen_duration = Some(d); if p.clips.is_none() { p.duration = d; } }
    if let Some(f) = p.face_path.clone().filter(|f| was.face_path.as_ref() != Some(f)) { p.face_duration = c.probe(&f)?.duration; }
    // 찾은 녹화를 그 사이에 열어 보았으면 빈 편집이 생겨 있다. 무언가 해 둔 편집이면 덮지 않는다.
    let other = saved(c).remove(&key_of(&p.screen_path)).filter(|x| x.key != key_of(id));
    if other.as_ref().is_some_and(|x| !x.empty) || other.is_some() && open(&p.screen_path) { return Err("찾은 녹화에는 이미 다른 편집이 있습니다. 그 편집을 먼저 휴지통으로 옮겨 주세요".into()); }
    if old { c.save(&p)?; hide(c, id)?; } else {
        c.save_to(&from, &p)?;
        if let Some(x) = other { for f in [x.file.clone(), x.file.with_extension("jpg")] { let _ = std::fs::remove_file(f); } }
    }
    c.changed();
    Ok(format!("파일 {n}개를 다시 이었습니다{}{why}", if left.is_empty() { String::new() } else { format!(". 아직 잇지 못한 것: {}", left.join(", ")) }))
}
