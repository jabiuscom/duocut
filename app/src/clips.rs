//! 영상 이어 붙이기·나누기·바꾸기와 레이어 넣기. 순서 계산은 core의 Project::arrange가 한다.
use crate::state::*;
use duocut_core::{Cam, Clip, Clipboard, Kind, Project, Proposal, Scene, Window, CAMS};
use duocut_engine::Engine;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// 안내 글에 적는 붙이기 단축키
pub const PASTE: &str = if cfg!(target_os = "macos") { "⌘V" } else { "Ctrl+V" };

fn select(c: &Core, what: Value) { (c.emit)("select", what); }
fn reveal(c: &Core, id: &str) {
    if let Some((a, _)) = c.project().and_then(|p| range(&p, id).ok()) { select(c, json!({ "clip": id })); c.seek(a + 0.01); }
}
pub fn range(p: &Project, id: &str) -> Res<(f64, f64)> {
    let i = p.track().iter().position(|k| k.id == id).ok_or("그런 영상이 없습니다")?;
    let a = p.clip_starts()[i];
    Ok((a, a + p.track()[i].length()))
}

/// 이어 붙일 수 있는 영상인지 보고 그 정보를 준다.
pub fn check(c: &Core, path: &str) -> Res<duocut_engine::Probe> {
    if !is_video(path) { return Err(unusable(path)); }
    if !Path::new(path).is_file() { return Err(format!("파일이 없습니다: {}", file_name(path))); }
    let x = c.probe(path).map_err(|e| format!("읽을 수 없는 영상입니다: {} ({e})", file_name(path)))?;
    if x.duration <= 0.1 || x.width < 1.0 { return Err(format!("재생할 수 없는 영상입니다: {}", file_name(path))); }
    Ok(x)
}
/// 파일로 영상 하나를 만들고 얼굴이 있으면 붙여 싱크를 맞춘다. face는 정해 준 얼굴(빈 글자면 얼굴 없이), 말하지 않았으면 pair(녹화 폴더에서 찾은 짝)를 쓴다.
fn make(c: &Core, path: &str, face: Option<&str>, pair: Option<String>) -> Res<Clip> {
    let x = check(c, path)?;
    let mut k = Clip { id: duocut_core::new_id(), path: path.into(), face: None, start: 0.0, end: x.duration, offset: None, volume: None, voice: None, cams: vec![] };
    let p = c.need()?;
    // 처음 연 녹화를 제 얼굴과 함께 또 넣으면, 맞춰 둔 싱크를 따르게 값을 적지 않는다.
    if path == p.screen_path && face.is_none_or(|f| p.face_path.as_deref() == Some(f)) { k.face = p.face_path; return Ok(k); }
    let Some(f) = face.map(String::from).or(pair).filter(|f| !f.is_empty()) else { return Ok(k) };
    if let Err(e) = c.face(&f) {
        if face.is_some() { return Err(e); }
        (c.emit)("error", json!(format!("얼굴 영상을 읽지 못해 빼고 넣었습니다: {}", file_name(&f))));
        return Ok(k);
    }
    k.offset = Some(c.engine.sync(path, p.settings.swap_audio as usize, &f).ok().flatten().filter(|r| r.1 >= 0.3).map_or(0.0, |r| r.0));
    k.face = Some(f);
    Ok(k)
}
pub fn add(c: &Core, paths: &[String], at: Option<f64>, face: Option<&str>) -> Res<Vec<String>> {
    let was = c.need()?;
    let face = face.filter(|_| paths.len() == 1);
    crate::rank::warm(c, paths);
    let pairs = if face.is_none() { c.partners(paths) } else { vec![None] };
    let new = paths.iter().zip(pairs).map(|(p, pair)| make(c, p, face, pair)).collect::<Res<Vec<_>>>()?;
    if new.is_empty() { return Err("영상을 골라 주세요".into()); }
    let ids: Vec<String> = new.iter().map(|k| k.id.clone()).collect();
    c.edit_same(&was, |p| { let t = at.unwrap_or(p.duration).clamp(0.0, p.duration); p.insert(new, t) })?;
    reveal(c, &ids[0]);
    Ok(ids)
}
pub fn add_blank(c: &Core, seconds: f64, color: Option<&str>, at: Option<f64>) -> Res<String> {
    let p = c.need()?;
    let path = c.engine.blank(&crate::projects::check_color(&color.map_or_else(|| crate::state::color(&p), String::from))?)?;
    let k = Clip { id: duocut_core::new_id(), path, face: None, start: 0.0, end: seconds.clamp(0.2, 600.0), offset: None, volume: None, voice: None, cams: vec![] };
    let id = k.id.clone();
    c.edit_same(&p, |p| { let t = at.unwrap_or(p.duration).clamp(0.0, p.duration); p.insert(vec![k], t) })?;
    reveal(c, &id);
    Ok(id)
}
pub fn split(c: &Core, t: f64) -> Res<()> {
    let p = c.need()?;
    let ps = p.pieces(&[t]);
    if ps.len() <= p.track().len() { return Err("이미 나뉘어 있거나 끝에 너무 가깝습니다".into()); }
    c.edit(|p| p.arrange(&ps))?;
    Ok(())
}
pub fn reorder(c: &Core, id: &str, to: i64) -> Res<()> {
    c.edit(|p| {
        let mut ps = p.pieces(&[]);
        let Some(i) = ps.iter().position(|x| x.clip.id == id) else { return };
        let x = ps.remove(i);
        ps.insert((to.max(0) as usize).min(ps.len()), x);
        p.arrange(&ps);
    })?;
    reveal(c, id);
    Ok(())
}
pub fn remove(c: &Core, id: &str) -> Res<()> {
    let p = c.need()?;
    range(&p, id)?;
    if p.track().len() <= 1 && !p.standalone() { return Err("마지막 남은 영상은 뺄 수 없습니다".into()); }
    c.edit(|p| { let ps: Vec<_> = p.pieces(&[]).into_iter().filter(|x| x.clip.id != id).collect(); p.arrange(&ps); })?;
    Ok(())
}
/// 자리와 길이는 두고 파일만 바꾼다.
pub fn replace(c: &Core, id: &str, path: &str, face: Option<&str>) -> Res<()> {
    let p = c.need()?;
    let len = { let r = range(&p, id)?; r.1 - r.0 };
    let new = make(c, path, face, if face.is_none() { c.partner(path) } else { None })?;
    c.edit_same(&p, |p| {
        let mut ps = p.pieces(&[]);
        if let Some(x) = ps.iter_mut().find(|x| x.clip.id == id) { x.clip = Clip { id: id.into(), end: new.end.min(len), volume: x.clip.volume, ..new }; }
        p.arrange(&ps);
    })?;
    Ok(())
}
pub fn trim(c: &Core, id: &str, start: Option<f64>, end: Option<f64>) -> Res<()> {
    let p = c.need()?;
    let k = p.track().into_iter().find(|k| k.id == id).ok_or("그런 영상이 없습니다")?;
    let limit = c.probe(&k.path).map_or(k.end, |x| x.duration.max(k.end));
    let a = start.unwrap_or(k.start).max(0.0).min((limit - 0.2).max(0.0));
    let b = end.unwrap_or(k.end).max(a + 0.2).min(limit);
    c.edit(|p| p.trim(id, a, b))?;
    Ok(())
}
pub fn tune(c: &Core, id: &str, volume: Option<f64>, offset: Option<f64>) -> Res<()> {
    range(&c.need()?, id)?;
    c.edit(|p| {
        let mut t = p.track();
        if let Some(k) = t.iter_mut().find(|k| k.id == id) {
            if let Some(v) = volume { k.volume = Some(v.clamp(0.0, 2.0)); }
            if let Some(o) = offset { k.offset = Some(o.clamp(-10.0, 10.0)); }
        }
        p.clips = Some(t);
    })?;
    Ok(())
}

/// 이 얼굴 영상을 쓰는 곳에서 모두 뺀다. 얼굴 파일이 없어지면 그것 때문에 전체가 재생되지 않는다.
pub fn drop_face(c: &Core, face: &str) -> Res<bool> {
    c.edit(|p| {
        let mut row = p.track();
        if !row.iter().any(|k| k.face.as_deref() == Some(face)) { return; }
        for k in row.iter_mut().filter(|k| k.face.as_deref() == Some(face)) { k.face = None; k.offset = None; }
        // 자르지 않은 녹화에도 영상 줄을 적어 둔다. 비워 두면 얼굴 없이 열었던 것으로 보여, 다시 열 때 녹화 폴더의 짝이 또 붙는다.
        p.clips = Some(row);
        if p.face_path.as_deref() == Some(face) { (p.face_path, p.face_duration) = (None, 0.0); p.proposals.retain(|q| q.kind != Kind::Sync); }
    })
}

/// 고른 영상(말하지 않았으면 재생 위치의 영상)
fn target(c: &Core, p: &Project, id: Option<&str>) -> Res<Clip> {
    let (track, at) = (p.track(), lock(&c.at).0);
    match id { Some(id) => track.into_iter().find(|k| k.id == id), None => { let i = p.clip_starts().iter().rposition(|a| *a <= at + 0.0005).unwrap_or(0); track.into_iter().nth(i) } }.ok_or("그런 영상이 없습니다".into())
}
/// 영상에 카메라를 하나 더 붙인다. 같은 파일을 나눈 조각에는 모두 붙인다(번호가 조각마다 달라지지 않게). 싱크를 주지 않으면 얼굴처럼 소리로 맞춘다.
/// (카메라 번호, 싱크, 소리로 맞추려다 못 맞췄는지)를 준다.
pub fn add_camera(c: &Core, clip: Option<&str>, path: &str, name: Option<&str>, offset: Option<f64>) -> Res<(usize, f64, bool)> { add_source(c, clip, path, name, offset, false) }
/// screen: 카메라가 아니라 함께 찍은 다른 모니터인가(촬영에서 "화면2"로 쓴 파일)
pub fn add_source(c: &Core, clip: Option<&str>, path: &str, name: Option<&str>, offset: Option<f64>, screen: bool) -> Res<(usize, f64, bool)> {
    let p = c.need()?;
    let k = target(c, &p, clip)?;
    if blank_color(&k.path).is_some() { return Err("빈 화면에는 카메라를 붙일 수 없습니다".into()); }
    check(c, path)?;
    if k.path == path || k.face.as_deref() == Some(path) || k.cams.iter().any(|x| x.path == path) { return Err(format!("이미 이 영상에 쓰고 있는 파일입니다: {}", file_name(path))); }
    if k.cams.len() >= CAMS { return Err(format!("카메라는 영상 하나에 {CAMS}대까지 붙일 수 있습니다")); }
    let found = if offset.is_some() { None } else { c.engine.sync(&k.path, p.settings.swap_audio as usize, path).ok().flatten().filter(|r| r.1 >= 0.3).map(|r| r.0) };
    let cam = Cam { screen, ..Cam::new(path, offset.or(found).unwrap_or(0.0).clamp(-10.0, 10.0), name.map(|n| n.trim().chars().take(30).collect::<String>()).filter(|n| !n.is_empty())) };
    let (n, off, first) = (k.cams.len() + 1, cam.offset, k.face.is_none() && k.cams.is_empty());
    c.edit_same(&p, |p| {
        let mut row = p.track();
        for x in row.iter_mut().filter(|x| x.path == k.path && x.cams == k.cams) { x.cams.push(cam.clone()); }
        p.clips = Some(row);
        // 소스가 처음 둘이 된 편집에는 기본 장면을 만들어 둔다. 장면이 있으면 건드리지 않는다.
        if first && p.scenes.is_empty() { p.scenes = starter_scenes(p); }
    })?;
    Ok((n, off, offset.is_none() && found.is_none()))
}
/// 붙여 둔 카메라의 싱크(카메라 시간 − 화면 시간)를 직접 정한다. 같은 파일을 나눈 조각에서도 바꾼다. 0번(얼굴 영상)은 set_sync_offset과 edit_clip이 맡는다.
pub fn set_camera_offset(c: &Core, clip: Option<&str>, n: usize, seconds: f64) -> Res<f64> {
    let p = c.need()?;
    let k = target(c, &p, clip)?;
    if n == 0 { return Err("0번은 얼굴 영상입니다. set_sync_offset이나 edit_clip의 faceOffset을 쓰세요".into()); }
    if !seconds.is_finite() { return Err("seconds 값이 올바르지 않습니다".into()); }
    let (path, v) = (k.cams.get(n - 1).ok_or("그 영상에 그런 카메라가 없습니다")?.path.clone(), seconds.clamp(-10.0, 10.0));
    c.edit(|p| {
        let mut row = p.track();
        for m in row.iter_mut().filter(|x| x.path == k.path).filter_map(|x| x.cams.get_mut(n - 1)).filter(|m| m.path == path) { m.offset = v; }
        p.clips = Some(row);
    })?;
    Ok(v)
}
/// n번 소스를 뺐을 때 구성에 적힌 번호를 고친다. 그것을 띄우던 작은 화면은 없앤다.
fn renumber(cam: &mut Option<usize>, main: &mut Option<usize>, windows: &mut Vec<Window>, n: usize) {
    let fix = |v: Option<usize>| v.filter(|m| *m != n).map(|m| if m > n { m - 1 } else { m });
    (*cam, *main) = (fix(*cam), fix(*main));
    windows.retain(|w| w.src != Some(n));
    for w in windows { w.src = fix(w.src); }
}
/// 카메라 하나를 뺀다. 같은 파일을 나눈 조각에서도 빼고, 뒤 번호의 카메라를 고른 구성은 번호를 하나씩 당긴다. 0번은 얼굴 영상이다.
pub fn remove_camera(c: &Core, clip: Option<&str>, n: usize) -> Res<()> {
    let p = c.need()?;
    let k = target(c, &p, clip)?;
    let gone = k.cam_path(n).ok_or("그 영상에 그런 카메라가 없습니다")?.to_string();
    if n == 0 { return drop_face(c, &gone).map(|_| ()); }
    c.edit(|p| {
        let (mut row, starts) = (p.track(), p.clip_starts());
        let mut spans = vec![];
        for (x, a) in row.iter_mut().zip(starts).filter(|(x, _)| x.path == k.path && x.cams.get(n - 1).is_some_and(|m| m.path == gone)) { x.cams.remove(n - 1); spans.push((a, a + x.length())); }
        p.clips = Some(row);
        for q in p.proposals.iter_mut().filter(|q| q.kind == Kind::Layout && spans.iter().any(|s| q.start < s.1 && q.end > s.0)) { renumber(&mut q.cam, &mut q.main, &mut q.windows, n); }
        // 장면도 같은 번호를 쓴다. 이 카메라를 가진 영상이 더 없을 때만 당긴다(다른 영상의 번호는 그대로다).
        if !p.track().iter().any(|x| x.cams.iter().any(|m| m.path == gone)) { for q in p.scenes.iter_mut() { renumber(&mut q.cam, &mut q.main, &mut q.windows, n); } }
    })?;
    Ok(())
}
/// 기본 장면. 이름은 지금 화면의 말로 적는다(장면의 이름은 편집에 저장되는 글이라 나중에 옮기지 않는다).
pub fn starter_scenes(p: &Project) -> Vec<Scene> {
    let say = |t: &str| crate::lang::told(t);
    p.default_scenes().into_iter().map(|mut s| { s.name = match s.name.strip_suffix(" 크게") { Some(x) => say(&format!("{} 크게", say(x))), None => s.name.split(" + ").map(say).collect::<Vec<_>>().join(" + ") }; s }).collect()
}
/// 붙여 둔 소스의 이름을 바꾸거나, 화면을 찍은 영상인지를 정한다. 같은 파일을 나눈 조각에서도 바꾼다.
pub fn edit_camera(c: &Core, clip: Option<&str>, n: usize, name: Option<&str>, screen: Option<bool>) -> Res<()> {
    let p = c.need()?;
    let k = target(c, &p, clip)?;
    if n == 0 { return Err("0번은 얼굴 영상입니다. 이름과 종류는 붙여 둔 카메라(1번부터)에만 정할 수 있습니다".into()); }
    let path = k.cams.get(n - 1).ok_or("그 영상에 그런 카메라가 없습니다")?.path.clone();
    let name = name.map(|x| x.trim().chars().take(30).collect::<String>());
    c.edit(|p| {
        let mut row = p.track();
        for m in row.iter_mut().filter(|x| x.path == k.path).filter_map(|x| x.cams.get_mut(n - 1)).filter(|m| m.path == path) {
            if let Some(x) = &name { m.name = Some(x.clone()).filter(|x| !x.is_empty()); }
            if let Some(x) = screen { m.screen = x; }
        }
        p.clips = Some(row);
    })?;
    Ok(())
}

pub fn copy(c: &Core, item: Option<&str>, clip: Option<&str>, r: Option<(f64, f64)>) -> Res<String> {
    let p = c.need()?;
    if let Some(q) = p.proposals.iter().find(|q| Some(q.id.as_str()) == item && !q.kind.reviewable()) {
        let len = q.end - q.start;
        *lock(&c.board) = Clipboard { clips: vec![], items: vec![Proposal { start: 0.0, end: len, ..q.clone() }], length: len, ..Default::default() };
        c.changed();
        return Ok(format!("복사했습니다. {PASTE}로 재생 위치에 붙입니다"));
    }
    let (a, b) = match clip { Some(id) => range(&p, id)?, None => r.ok_or("복사할 영상이나 레이어를 먼저 고르세요")? };
    if b - a < 0.05 { return Err("구간이 너무 짧습니다".into()); }
    *lock(&c.board) = p.copy_range(a, b);
    c.changed();
    Ok(format!("영상 {:.1}초를 복사했습니다. {PASTE}로 재생 위치에 붙입니다", b - a))
}
pub fn paste(c: &Core, at: f64) -> Res<()> {
    let b = lock(&c.board).clone();
    if b.clips.is_empty() && b.items.is_empty() { return Err("복사해 둔 것이 없습니다".into()); }
    let had: Vec<String> = c.need()?.track().into_iter().map(|k| k.id).collect();
    let mut ids = vec![];
    let to = if b.clips.is_empty() { at + b.length } else { 0.0 };
    if !c.edit_grow(to, |p| ids = p.paste(&b, at))? { return Err("여기에는 붙일 자리가 없습니다".into()); }
    if b.clips.is_empty() { if let Some(i) = ids.first() { select(c, json!({ "item": i })); } }
    else if let Some(k) = c.need()?.track().iter().find(|k| !had.contains(&k.id)) { reveal(c, &k.id); }
    Ok(())
}
pub fn duplicate(c: &Core, item: Option<&str>, clip: Option<&str>, r: Option<(f64, f64)>) -> Res<()> {
    let p = c.need()?;
    let keep = lock(&c.board).clone();
    copy(c, item, clip, r)?;
    let at = match p.proposals.iter().find(|q| Some(q.id.as_str()) == item) { Some(q) => if p.standalone() { q.end } else { q.end.min(p.duration - 0.2) }, None => match clip { Some(id) => range(&p, id)?.1, None => r.map_or(0.0, |r| r.1) } };
    let done = paste(c, at);
    *lock(&c.board) = keep;   // 복제는 복사해 둔 것을 바꾸지 않는다
    done
}

/// 놓을 구간을 영상 안에 맞춘다. 직접 만든 프로젝트는 뒤로 늘어날 수 있다.
pub fn fit(p: &Project, s: f64, e: f64) -> (f64, f64) {
    let (mut s, mut e) = (s.min(e).max(0.0), s.max(e));
    if p.standalone() { if e - s < 0.2 { e = s + 3.0; } return (s, e.min(7200.0)); }
    e = e.min(p.duration); s = s.min(p.duration);
    if e - s < 0.2 { e = p.duration.min(s + 1.0); s = (e - 1.0).max(0.0); }
    (s, e)
}
/// 레이어를 넣고 고른다. 같은 구간에 효과가 이미 있으면 겹쳐 쌓지 않고 종류만 바꾼다.
pub fn put(c: &Core, mut q: Proposal) -> Res<String> {
    let p = c.need()?;
    (q.start, q.end) = fit(&p, q.start, q.end);
    if q.end - q.start < 0.05 { return Err("놓을 자리가 없습니다. 영상을 먼저 넣어 주세요".into()); }
    q.scale = q.scale.map(|x| x.clamp(0.05, 5.0));
    let mut id = q.id.clone();
    let same = p.proposals.iter().find(|x| q.kind == Kind::Effect && x.kind == Kind::Effect && (x.start - q.start).abs() < 0.05 && (x.end - q.end).abs() < 0.05).map(|x| x.id.clone());
    c.edit_grow(q.end, |p| match same.as_ref().and_then(|s| p.proposals.iter_mut().find(|x| &x.id == s)) {
        Some(x) => { id = x.id.clone(); x.effect = q.effect; x.scale = q.scale; }
        None => p.proposals.push(q),
    })?;
    select(c, json!({ "item": id }));
    Ok(id)
}
/// 얹을 수 있는 소리인지 보고 그 길이를 준다.
fn heard(c: &Core, path: &str) -> Res<f64> {
    if !(is_sound(path) || is_video(path)) { return Err(unusable(path)); }
    if !Path::new(path).is_file() { return Err(format!("파일이 없습니다: {}", file_name(path))); }
    c.probe(path).ok().filter(|x| x.duration > 0.02 && x.audio > 0).map(|x| x.duration.max(0.1)).ok_or_else(|| format!("소리 파일을 읽지 못했습니다: {}", file_name(path)))
}
pub fn sound(c: &Core, path: &str, at: f64, volume: Option<f64>) -> Res<String> {
    let (len, p) = (heard(c, path)?, c.need()?);
    let a = if p.standalone() { at.max(0.0) } else { at.max(0.0).min((p.duration - 0.2).max(0.0)) };
    let mut q = Proposal::manual(Kind::Sound, a, if p.standalone() { a + len } else { p.duration.min(a + len) });
    q.path = Some(path.into());
    q.volume = volume.map(|v| v.clamp(0.0, 2.0));
    let id = q.id.clone();
    c.edit_grow(q.end, |p| p.proposals.push(q))?;
    select(c, json!({ "item": id }));
    Ok(id)
}
/// 그림이나 영상을 레이어로 얹는다.
pub fn picture(c: &Core, path: &str, start: f64, end: Option<f64>, scale: Option<f64>, at: Option<(f64, f64)>, place: Option<duocut_core::Place>) -> Res<String> {
    let video = is_video(path);
    if !(video || is_image(path)) { return Err(unusable(path)); }
    if !Path::new(path).is_file() { return Err(format!("파일이 없습니다: {}", file_name(path))); }
    let (p, len) = (c.need()?, if video { c.probe(path)?.duration } else { 3.0 });
    if video && len <= 0.1 { return Err("재생할 수 없는 영상입니다".into()); }
    let s = if p.standalone() { start.max(0.0) } else { start.max(0.0).min((p.duration - 0.5).max(0.0)) };
    let mut q = Proposal::manual(Kind::Image, s, match end { Some(e) if video => e.min(s + len), Some(e) => e, None => s + len });
    q.path = Some(path.into());
    q.scale = Some(scale.unwrap_or(if video { 0.35 } else { 0.2 }));
    q.place = place;
    if let Some((x, y)) = at { q.x = Some(x.clamp(0.02, 0.98)); q.y = Some(y.clamp(0.02, 0.98)); }
    put(c, q)
}

/// 창에 파일을 끌어다 놓았을 때. pos는 미리보기 안의 자리, time은 타임라인에서 놓은 시각. main이면 본 영상으로 끼운다.
pub fn drop(c: &Core, paths: &[String], pos: Option<(f64, f64)>, time: Option<f64>, main: bool) -> Res<String> {
    let (videos, rest): (Vec<String>, Vec<String>) = paths.iter().cloned().partition(|p| is_video(p));
    let (rest, no): (Vec<String>, Vec<String>) = rest.into_iter().partition(|p| is_image(p) || is_sound(p));
    if let Some(p) = no.first() { return Err(unusable(p)); }
    if videos.is_empty() && rest.is_empty() { return Err("넣을 파일이 없습니다".into()); }
    let Some(p) = c.project() else {
        // 하나라도 쓸 수 없으면 새로 만들지 않는다. 만든 다음에 넣다가 실패하면 빈 프로젝트가 남는다.
        for f in rest.iter().filter(|f| is_sound(f)) { heard(c, f)?; }
        if let Some((s, f)) = match &videos[..] { [a, b] if is_face(b) && !is_face(a) => Some((a, b)), [a, b] if is_face(a) && !is_face(b) => Some((b, a)), _ => None } {
            let said = c.open(s, Some(f))?;
            if !rest.is_empty() { drop(c, &rest, None, Some(0.0), false)?; }
            return Ok(said);
        }
        if !videos.is_empty() { crate::projects::from_videos(c, &videos)?; } else { crate::projects::create(c, "", (1920, 1080), "#101014")?; }
        if !rest.is_empty() { drop(c, &rest, None, Some(0.0), false)?; }
        return Ok("새 프로젝트를 만들었습니다".into());
    };
    if !videos.is_empty() && (main || (p.standalone() && p.track().is_empty())) {
        add(c, &videos, time, None)?;
        if !rest.is_empty() { drop(c, &rest, None, Some(time.unwrap_or(0.0)), false)?; }
        return Ok(format!("영상 {}개를 넣었습니다", videos.len()));
    }
    let at = time.unwrap_or(lock(&c.at).0);
    for f in videos.iter().chain(&rest) { if is_sound(f) { sound(c, f, at, None)?; } else { picture(c, f, at, None, None, pos, None)?; } }
    Ok(format!("레이어 {}개를 넣었습니다. 미리보기에서 끌어 옮길 수 있습니다", videos.len() + rest.len()))
}

// 보관함

pub fn assets(c: &Core) -> Vec<Value> {
    let mut v: Vec<(std::time::SystemTime, Value)> = std::fs::read_dir(c.assets()).into_iter().flatten().flatten().filter_map(|e| {
        let p = e.path().to_string_lossy().to_string();
        let kind = if is_video(&p) { "video" } else if is_image(&p) { "image" } else if is_sound(&p) { "sound" } else { return None };
        Some((e.metadata().ok()?.modified().ok()?, json!({ "path": p, "name": file_name(&p), "kind": kind })))
    }).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|x| x.1).collect()
}
/// 보관함에 자리를 잡는다. 같은 이름이 있으면 번호를 붙인다.
pub fn asset_path(c: &Core, name: &str) -> Res<PathBuf> {
    let dir = c.assets();
    std::fs::create_dir_all(&dir).map_err(|e| format!("보관함 폴더를 만들지 못했습니다: {e}"))?;
    let name: String = name.chars().map(|c| if r#"/\:*?"<>|"#.contains(c) || c.is_control() || cfg!(windows) && "&%^".contains(c) { '-' } else { c }).collect();   // 윈도우의 배치 파일은 이름에 든 &와 %도 명령으로 푼다
    let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, ""));
    Ok((1..).map(|n| dir.join(if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} {n}.{ext}") })).find(|f| !f.exists()).unwrap())
}
pub fn keep(c: &Core, paths: &[String]) -> Res<Vec<String>> {
    let mut out = vec![];
    for p in paths {
        if !(is_video(p) || is_image(p) || is_sound(p)) { return Err(unusable(p)); }
        if Path::new(p).starts_with(c.assets()) { out.push(p.clone()); continue; }
        // 다 복사한 다음에 제 이름을 붙인다. 도중에 디스크가 차거나 빠지면 재생되지 않는 영상이 보관함에 남는다.
        let part = asset_path(c, &format!("{}.part", duocut_core::new_id()))?;
        let done = std::fs::copy(p, &part).and_then(|_| { let to = asset_path(c, &file_name(p)).map_err(std::io::Error::other)?; std::fs::rename(&part, &to)?; Ok(to) });
        let to = done.map_err(|e| { let _ = std::fs::remove_file(&part); format!("복사하지 못했습니다: {} ({})", file_name(p), crate::prefs::why(&e)) })?;
        out.push(to.to_string_lossy().into());
    }
    c.changed();
    Ok(out)
}
