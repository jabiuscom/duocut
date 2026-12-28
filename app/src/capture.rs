//! 앱 안에서 바로 촬영하기. 화면 여러 개, 카메라 여러 대, 마이크, 컴퓨터 소리를 파일마다 따로 쓰고, 마치면 그 녹화를 편집으로 연다.
//! 찍으면서 장면을 바꾸면 그 시각을 적어 두었다가 편집의 화면 구성 제안으로 옮긴다(파일에는 아무것도 합치지 않는다). 구성에 적어 둔 영상들은 다 찍은 뒤에 뒤에서 내보낸다.
//! 사람만 쓴다: AI와 메신저가 부르는 도구(tools.rs)에는 넣지 않는다. 카메라와 화면을 남이 볼 수 있게 되기 때문이다.
use crate::{asks::Who, awake::Awake, clips, lang, state::*, tools};
use duocut_core::{model::LIVE, Cam, Layout, Project, Proposal, Scene, Shape, Status, Window};
use duocut_engine::{Engine, Output, Setup, Taken};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{path::Path, sync::Arc, time::Duration};

/// 이름을 붙여 저장해 둔 촬영 구성
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved { pub name: String, pub setup: Setup }

/// 열어 둔 촬영
#[derive(Default)]
pub struct Live {
    /// 열면서 받은 답: 영상이 오는 것들(화면이 먼저)과 열지 못한 장치들. 열지 않았으면 None.
    opened: Option<duocut_engine::Opened>, setup: Setup,
    /// 쓰고 있는 파일들과, 그동안 맥을 깨워 두는 것
    files: Vec<String>, awake: Option<Awake>, turn: u64,
    /// 빈 자리가 없거나 쓰다가 문제가 생겨 앱이 스스로 멈췄을 때의 결과. 화면이 한 번 가져간다.
    stopped: Option<Value>,
    /// 지금 보이는 장면과, 찍는 동안 장면을 바꾼 기록(시작한 뒤의 초, 장면의 id). 처음 것은 0초다.
    scene: String, log: Vec<(f64, String)>,
    /// 다 찍은 뒤 만들어 두는 영상: 아직 남은 수와, 끝난 것들(이름, 파일이나 안 된 까닭)
    pub making: usize, pub made: Vec<(String, Res<String>)>,
    /// 시험에서만 정한다: 녹화 폴더의 빈 자리(바이트)
    #[cfg(test)] pub free: Option<u64>,
}

/// 편집은 영상 하나에 얼굴과 소스 여덟 개를 붙인다. 그래서 중심 영상 말고 아홉 개까지 찍는다: 화면 없이면 카메라 아홉 대, 화면이 있으면 화면과 카메라를 합쳐 열 개.
const MOST: usize = duocut_core::CAMS + 1;
const SCREENS: usize = 4;
const OUTPUTS: usize = 8;
/// 이만큼은 비어 있어야 시작하고, 이만큼도 남지 않으면 멈춘다.
const ROOM: u64 = 2 << 30;
const LEAST: u64 = 300 << 20;

/// 이 폴더가 있는 디스크의 빈 자리(바이트). 모르면 None.
fn free(#[allow(unused)] c: &Core, #[allow(unused)] dir: &Path) -> Option<u64> {
    #[cfg(test)] if let Some(n) = lock(&c.capture).free { return Some(n); }
    #[cfg(unix)] {
        use std::os::unix::ffi::OsStrExt;
        let (p, mut s) = (std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?, unsafe { std::mem::zeroed::<libc::statvfs>() });
        if unsafe { libc::statvfs(p.as_ptr(), &mut s) } == 0 { return Some(s.f_bavail as u64 * s.f_frsize as u64); }
    }
    None
}
/// 파일 이름에 적을 지금 시각: "2026-01-02 03-04-05". 이 컴퓨터의 시간대로 적는다(OBS와 같은 꼴이라 녹화 목록이 짝을 알아본다).
fn stamp() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    #[cfg(unix)] let (y, mo, d, h, mi, s) = { let mut t = unsafe { std::mem::zeroed::<libc::tm>() }; unsafe { libc::localtime_r(&(now as libc::time_t), &mut t) }; (t.tm_year as i64 + 1900, t.tm_mon as i64 + 1, t.tm_mday as i64, t.tm_hour as i64, t.tm_min as i64, t.tm_sec as i64) };
    #[cfg(not(unix))] let (y, mo, d, h, mi, s) = { let (days, r) = ((now / 86400) as i64, (now % 86400) as i64); let z = days + 719_468; let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097)); let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153; let m = if mp < 10 { mp + 3 } else { mp - 9 }; (yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1, r / 3600, r % 3600 / 60, r % 60) };
    format!("{y:04}-{mo:02}-{d:02} {h:02}-{mi:02}-{s:02}")
}
/// 쓸 파일의 이름들. 중심 영상은 "화면"이고 다른 화면은 "화면2"부터, 화면과 함께 찍은 첫 카메라는 "얼굴", 그 뒤는 "카메라2"부터다. 화면 없이 찍으면 첫 카메라가 "화면"이다.
/// 한국어가 아니면 screen, screen2, face, cam2로 적는다. 녹화 목록(state.rs)이 이 이름으로 한 녹화로 묶는다.
pub fn names(stamp: &str, live: &[String]) -> Vec<String> {
    let (screens, en) = (live.iter().filter(|l| l.starts_with("screen:")).count(), lang::foreign());
    let (mut shown, mut cams) = (0, if screens > 0 { 0 } else { 1 });   // 화면 없이 찍으면 첫 카메라가 중심 영상이라 카메라 번호는 2부터다
    live.iter().enumerate().map(|(i, id)| {
        let word = if i == 0 { shown += 1; if en { "screen" } else { "화면" }.to_string() }
            else if id.starts_with("screen:") { shown += 1; format!("{}{shown}", if en { "screen" } else { "화면" }) }
            else { cams += 1; if cams == 1 { if en { "face" } else { "얼굴" }.into() } else { format!("{}{cams}", if en { "cam" } else { "카메라" }) } };
        format!("{stamp} {word}.mov")
    }).collect()
}
/// 편집에서 보일 소스 번호. ids는 영상이 오는 차례(화면들, 그 뒤에 카메라들)다. 첫째가 중심 영상(None)이고, 화면과 함께 찍은 첫 카메라가 얼굴(0번), 1번부터는 다른 화면들과 나머지 카메라들이다.
pub fn slots(ids: &[String]) -> Vec<Option<usize>> {
    let screen = |i: &String| i.starts_with("screen:");
    let face = ids.iter().position(|i| !screen(i)).filter(|_| ids.first().is_some_and(screen));
    let (mut out, mut n) = (vec![None; ids.len()], 0);
    for kind in [true, false] { for i in (1..ids.len()).filter(|&i| screen(&ids[i]) == kind && Some(i) != face) { n += 1; out[i] = Some(n); } }
    if let Some(f) = face { out[f] = Some(0); }
    out
}
fn ids_of(s: &Setup) -> Vec<String> { s.screens.iter().map(|x| x.id.clone()).chain(s.cameras.iter().map(|k| k.id.clone())).collect() }
/// 이 구성으로 찍으면 편집에 생길 영상을 미리 지어 본다. 소스의 이름과 기본 장면을 편집과 같은 규칙으로 정하려는 것이다.
fn mock(s: &Setup) -> Option<(Project, Vec<String>, Vec<Option<usize>>)> {
    let ids = ids_of(s);
    let nums = slots(&ids);
    if ids.is_empty() { return None; }
    let p = Project::new("main", nums.contains(&Some(0)).then_some("face"), 1.0, 1.0);
    let (mut row, mut extra, mut shown) = (p.track(), vec![], 1);
    for (id, n) in ids.iter().zip(&nums).filter_map(|(id, n)| Some((id, (*n).filter(|n| *n > 0)?))) {
        let screen = id.starts_with("screen:");
        let name = if screen { shown += 1; Some(lang::told(&format!("화면 {shown}"))) } else { s.cameras.iter().find(|k| k.id == *id).map(|k| k.name.clone()).filter(|x| !x.is_empty()) };
        extra.push((n, Cam { screen, ..Cam::new(id.clone(), 0.0, name) }));
    }
    extra.sort_by_key(|x| x.0);
    row[0].cams = extra.into_iter().map(|x| x.1).collect();
    Some((Project { clips: Some(row), ..p }, ids, nums))
}
/// 이 구성의 소스들(편집에서 보일 번호와 이름)과 기본 장면. 화면(UI)은 번호를 스스로 세지 않고 이것을 쓴다.
/// 기본 장면의 id는 auto1, auto2…로 늘 같다. 화면이 받아 간 것과 여기서 다시 지은 것이 같은 장면이어야 한다.
pub fn plan(s: &Setup) -> Value {
    let neat = tidy(s.clone());
    let s = neat.as_ref().unwrap_or(s);
    let Some((p, ids, nums)) = mock(s) else { return json!({ "sources": [], "scenes": [] }) };
    let k = &p.track()[0];
    let label = |id: &str, n: Option<usize>| match n { Some(0) | None => s.cameras.iter().find(|x| x.id == id).map(|x| x.name.clone()).filter(|x| !x.is_empty()), _ => None }.unwrap_or_else(|| lang::told(&if n.is_none() && !id.starts_with("screen:") { "카메라 1".into() } else { Project::source_name(k, n) }));
    json!({ "sources": ids.iter().zip(&nums).map(|(id, n)| json!({ "id": id, "number": n, "label": label(id, *n), "screen": id.starts_with("screen:") })).collect::<Vec<_>>(), "scenes": starters(&p) })
}
fn starters(p: &Project) -> Vec<Scene> { clips::starter_scenes(p).into_iter().enumerate().map(|(i, mut x)| { x.id = format!("auto{}", i + 1); x }).collect() }
/// 찍으면서 쓸 장면들: 구성에 적어 둔 것, 없으면 기본 장면.
pub fn scenes_of(s: &Setup) -> Vec<Scene> { if s.scenes.is_empty() { mock(s).map(|m| starters(&m.0)).unwrap_or_default() } else { s.scenes.clone() } }

/// 고르지 않았을 때 0초부터 보일 장면: 화면과 카메라를 함께 보여 주는 첫 장면, 그런 것이 없으면 첫 장면.
fn first_scene(all: &[Scene]) -> Option<&Scene> { all.iter().find(|x| x.layout == Layout::Pip).or(all.first()) }

/// 받을 수 있는 값으로 다듬는다.
fn tidy(mut s: Setup) -> Res<Setup> {
    if s.screens.is_empty() && s.cameras.len() > MOST { return Err(format!("카메라는 {MOST}대까지 고를 수 있습니다")); }
    let mut seen = std::collections::HashSet::new();
    s.screens.retain(|x| !x.id.is_empty() && seen.insert(x.id.clone()));
    s.cameras.retain(|k| !k.id.is_empty() && seen.insert(k.id.clone()));
    if s.screens.len() > SCREENS { return Err(format!("화면은 {SCREENS}개까지 고를 수 있습니다")); }
    if s.screens.len() + s.cameras.len() > MOST + 1 { return Err(format!("화면과 카메라는 합쳐서 {}개까지 고를 수 있습니다", MOST + 1)); }
    for k in &mut s.cameras { k.name = k.name.trim().chars().take(30).collect(); }
    for x in &mut s.screens { x.fps = if x.fps == 60 { 60 } else { 30 }; }
    (s.mic, s.height) = (s.mic.filter(|m| !m.is_empty()), s.height.filter(|h| [1080, 2160].contains(h)));
    // 장면: 편집의 장면과 같은 범위로 맞춘다. id가 없거나 겹치면 새로 붙인다.
    let mut ids = std::collections::HashSet::new();
    s.scenes.truncate(duocut_core::model::SCENES);
    for x in &mut s.scenes { x.tidy(); if x.id.is_empty() || !ids.insert(x.id.clone()) { x.id = duocut_core::new_id(); ids.insert(x.id.clone()); } if x.name.is_empty() { x.name = lang::told("장면"); } }
    // 만들어 둘 영상: 이름은 파일 이름에 들어간다.
    s.outputs.truncate(OUTPUTS);
    for o in &mut s.outputs {
        o.name = o.name.trim().chars().map(|c| if r#"/\:*?"<>|"#.contains(c) || c.is_control() { '-' } else { c }).take(40).collect();
        if !["wide", "tall", "square", "original"].contains(&o.shape.as_str()) { o.shape = "wide".into(); }
        (o.quality, o.scene) = (o.quality.filter(|q| [1080, 2160].contains(q)), o.scene.take().filter(|x| !x.is_empty()));
    }
    s.outputs.retain(|o| !o.name.is_empty());
    Ok(s)
}

/// 고를 수 있는 장치들과 저장해 둔 구성. 늘어놓기만 하므로 운영체제가 허락을 묻지 않는다.
pub fn sources(c: &Core) -> Res<Value> {
    let (s, p) = (c.engine.capture_sources()?, lock(&c.prefs).clone());
    Ok(json!({ "sources": s, "setups": p.setups, "last": p.setup, "free": free(c, &c.recordings()) }))
}
/// 구성대로 장치를 열어 미리보기를 시작한다. 열지 못한 장치는 problems에 까닭과 함께 적고 나머지는 연다. 마지막으로 쓴 구성으로 기억한다.
pub fn open(c: &Core, setup: Setup) -> Res<Value> {
    let setup = tidy(setup)?;
    if c.engine.capture_state().recording { return Err("촬영하는 동안에는 구성을 바꿀 수 없습니다".into()); }
    // 카메라의 이름이나 장면, 만들어 둘 영상만 바꿨으면 장치를 다시 열지 않는다. 다시 열면 미리보기가 잠깐 끊긴다.
    let bare = |s: &Setup| { let mut s = s.clone(); for k in &mut s.cameras { k.name.clear(); } (s.scenes, s.outputs) = (vec![], vec![]); s };
    let same = { let l = lock(&c.capture); l.opened.clone().filter(|_| bare(&l.setup) == bare(&setup)) };
    let o = match same { Some(o) => o, None => c.engine.capture_open(&setup)? };
    let all = scenes_of(&setup);
    { let mut l = lock(&c.capture); (l.opened, l.setup) = (Some(o.clone()), setup.clone()); if !all.iter().any(|x| x.id == l.scene) { l.scene = first_scene(&all).map(|x| x.id.clone()).unwrap_or_default(); } }
    if lock(&c.prefs).setup.as_ref() != Some(&setup) { let _ = c.set_prefs(|p| p.setup = Some(setup)); }
    Ok(json!(o))
}
/// 촬영 화면을 닫는다. 찍고 있었으면 파일을 마무리하고 닫는다.
pub fn close(c: &Core) {
    if c.engine.capture_state().recording { let _ = end(c); }
    c.engine.capture_close();
    lock(&c.capture).opened = None;
}
/// 찍기 시작한다. 나레이션을 녹음하고 있거나 녹화 폴더에 빈 자리가 2GB보다 적으면 시작하지 않는다.
pub fn start(c: &Arc<Core>) -> Res<Vec<String>> {
    if lock(&c.taking).is_some() || c.engine.recording().is_some() { return Err("나레이션을 녹음하고 있습니다. 녹음을 마친 뒤에 촬영해 주세요".into()); }
    let live = lock(&c.capture).opened.as_ref().map(|o| o.live.clone()).ok_or("촬영 화면이 열려 있지 않습니다")?;
    if live.is_empty() { return Err("촬영할 화면이나 카메라가 없습니다. 화면이나 카메라를 하나 이상 골라 주세요".into()); }
    if c.engine.capture_state().recording { return Err("이미 촬영하고 있습니다".into()); }
    let dir = c.recordings();
    std::fs::create_dir_all(&dir).map_err(|e| format!("녹화 폴더를 만들지 못했습니다: {}", crate::prefs::why(&e)))?;
    if let Some(n) = free(c, &dir).filter(|n| *n < ROOM) { return Err(format!("녹화 폴더가 있는 디스크에 빈 자리가 {:.1}GB뿐입니다. 2GB는 있어야 촬영을 시작합니다", n as f64 / (1u64 << 30) as f64)); }
    // 같은 초에 다시 시작해 이름이 겹치면 다음 초의 이름을 쓴다.
    let files = (0..3).find_map(|i| { if i > 0 { std::thread::sleep(Duration::from_millis(1000)); } let f: Vec<String> = names(&stamp(), &live).iter().map(|n| dir.join(n).to_string_lossy().to_string()).collect(); f.iter().all(|f| !Path::new(f).exists()).then_some(f) }).ok_or("같은 이름의 녹화가 이미 있습니다. 잠시 뒤 다시 해 주세요")?;
    c.engine.capture_start(&files)?;
    let turn = { let mut l = lock(&c.capture); (l.files, l.awake, l.stopped) = (files.clone(), Some(Awake::hold()), None); l.log = Some(l.scene.clone()).filter(|x| !x.is_empty()).map(|x| (0.0, x)).into_iter().collect(); l.turn += 1; l.turn };
    // 찍는 동안 빈 자리와 쓰는 쪽의 문제를 지켜본다. 그대로 두면 파일이 깨진 채 끝난다.
    let c2 = c.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(if cfg!(test) { 100 } else { 1000 }));
        if lock(&c2.capture).turn != turn { return; }
        let s = c2.engine.capture_state();
        if !s.recording { return; }
        let full = s.error.is_empty();
        let why = if !full { s.error } else if free(&c2, &dir).is_some_and(|n| n < LEAST) { "디스크에 빈 자리가 얼마 남지 않아 촬영을 멈췄습니다. 여기까지 찍은 것은 저장했습니다".into() } else { continue };
        if lock(&c2.capture).turn != turn { return; }
        // 빈 자리가 없어 멈췄으면 영상을 더 만들지 않는다.
        let r = finish(&c2, !full).unwrap_or_else(|e| json!({ "error": e }));
        let mut l = lock(&c2.capture);
        if l.turn == turn + 1 { let mut r = r; r["why"] = json!(why); l.stopped = Some(r); }   // 마치면서 번호가 하나 올랐다
        return;
    });
    Ok(files)
}
/// 찍는 중인지, 시간, 마이크 소리 크기, 버린 장면의 수(drops에는 어느 것이 버렸는지), 지금 장면, 녹화 폴더의 빈 자리, 아직 만들고 있는 영상의 수.
/// 앱이 스스로 멈췄으면 그 결과(stopped)를 한 번 준다.
pub fn state(c: &Core) -> Value {
    let (mut v, room) = (json!(c.engine.capture_state()), free(c, &c.recordings()));
    let mut l = lock(&c.capture);
    (v["scene"], v["free"], v["making"]) = (json!(l.scene), json!(room), json!(l.making));
    if let Some(s) = l.stopped.take() { v["stopped"] = s; }
    v
}
/// 장면을 바꾼다. 찍는 중이면 그 시각을 적어 둔다. 시각은 capture_state의 seconds와 같은 시계다(중심 영상의 첫 장면부터 센 초).
pub fn scene(c: &Core, id: &str) -> Res<Value> {
    let s = c.engine.capture_state();
    let mut l = lock(&c.capture);
    if l.opened.is_none() { return Err("촬영 화면이 열려 있지 않습니다".into()); }
    if !scenes_of(&l.setup).iter().any(|x| x.id == id) { return Err("그런 장면이 없습니다".into()); }
    l.scene = id.into();
    let at = s.recording.then_some(s.seconds);
    if let Some(t) = at { if l.log.last().is_none_or(|x| x.1 != id) { l.log.push((t, id.into())); } }
    Ok(json!({ "scene": id, "seconds": at }))
}
/// 쓰기만 마친다(편집으로 열지 않는다).
fn end(c: &Core) -> Res<Taken> {
    let t = c.engine.capture_stop();
    let mut l = lock(&c.capture);
    (l.awake, l.files) = (None, vec![]);
    l.turn += 1;
    t
}
/// 찍기를 마치고 그 녹화를 편집으로 연다. 파일들과, 열면서 알릴 말을 준다. 열지 못해도 파일은 남아 있고, 그 까닭을 note에 적는다.
/// 구성에 만들어 둘 영상이 있으면 뒤에서 만들기 시작하고 그 수(outputs)를 준다.
pub fn stop(c: &Arc<Core>) -> Res<Value> { finish(c, true) }
fn finish(c: &Arc<Core>, outputs: bool) -> Res<Value> {
    let (setup, log) = { let l = lock(&c.capture); (l.setup.clone(), l.log.clone()) };
    let t = end(c)?;
    let files: Vec<&str> = t.screen.iter().chain(&t.cameras).map(|f| f.path.as_str()).collect();
    let (opened, note) = match adopt(c, &t, &setup, &log) { Ok(n) => (true, n), Err(e) => (false, e) };
    let queued = if opened && outputs { produce(c, &setup) } else { 0 };
    c.changed();
    Ok(json!({ "files": files, "folder": c.recordings(), "seconds": t.seconds, "dropped": t.dropped, "notes": t.notes, "opened": opened, "note": note, "outputs": queued }))
}
/// 방금 찍은 것을 편집으로 연다: 중심 영상에, 화면과 함께 찍은 첫 카메라를 얼굴로, 다른 화면들과 나머지 카메라를 소스로 붙인다(번호는 slots).
/// 싱크는 소리로 찾지 않고 파일이 시작한 시각의 차이를 그대로 쓴다(카메라 시간 − 화면 시간 = −늦게 시작한 만큼).
/// 장면이 있으면 편집의 장면으로 옮기고, 처음 장면을 전체에 깐다. 찍으면서 바꾼 기록은 그 시각의 화면 구성 제안(대기)으로 넣어, 사람이 고를 때까지 쓰지 않는다. 원본 파일은 건드리지 않으므로 뒤에 얼마든지 고칠 수 있다.
fn adopt(c: &Arc<Core>, t: &Taken, setup: &Setup, log: &[(f64, String)]) -> Res<String> {
    let main = t.screen.as_ref().ok_or("촬영한 영상이 없습니다")?;
    let ids: Vec<String> = std::iter::once(main).chain(&t.cameras).map(|k| k.id.clone()).collect();
    let nums = slots(&ids);
    let face = nums.iter().position(|n| *n == Some(0)).map(|i| &t.cameras[i - 1]);
    let _b = c.busy("여는 중…")?;
    let note = c.open(&main.path, Some(face.map_or("", |f| f.path.as_str())))?;
    if let Some(f) = face { tools::run(c, Who::User, "set_sync_offset", &json!({ "seconds": -f.start }))?; }
    let mut rest: Vec<(usize, &duocut_engine::Shot)> = t.cameras.iter().zip(&nums[1..]).filter_map(|(k, n)| Some(((*n).filter(|n| *n > 0)?, k))).collect();
    rest.sort_by_key(|x| x.0);
    let mut shown = 1;
    for (_, k) in &rest {
        let screen = k.id.starts_with("screen:");
        let name = if screen { shown += 1; Some(lang::told(&format!("화면 {shown}"))) } else { setup.cameras.iter().find(|d| d.id == k.id).map(|d| d.name.clone()).filter(|n| !n.is_empty()) };
        clips::add_source(c, None, &k.path, name.as_deref(), Some(-k.start), screen)?;
    }
    // 장면의 소스 번호는 구성을 짤 때의 것이다. 열리지 않은 장치가 있었으면 번호가 당겨지므로, 장치의 id로 찾아 지금 번호로 고친다. 없는 소스는 뺀다(그 영상의 보통 소스가 보인다).
    let (planned, mut scenes) = (ids_of(setup), scenes_of(setup));
    let was = slots(&planned);
    let turn = |n: Option<usize>| -> Option<Option<usize>> { let id = planned.iter().zip(&was).find(|x| *x.1 == n)?.0; Some(nums[ids.iter().position(|x| x == id)?]) };
    for x in &mut scenes { (x.main, x.cam) = (turn(x.main).flatten(), turn(Some(x.cam.unwrap_or(0))).flatten().filter(|n| *n > 0)); x.windows = x.windows.iter().filter_map(|w| Some(Window { src: turn(w.src)?, ..*w })).collect(); }
    if scenes.is_empty() { if !rest.is_empty() { c.reseed(); } return Ok(note); }
    c.edit(|p| {
        let d = p.duration;
        let put = |x: &Scene, st, a, b| Proposal::scene(x, LIVE, st, a, b).note(&x.name);
        let find = |id: &String| scenes.iter().find(|x| x.id == *id);
        if let Some(x) = log.first().and_then(|l| find(&l.1)) { p.proposals.push(put(x, Status::Accepted, 0.0, d)); }
        for (i, (at, id)) in log.iter().enumerate().skip(1) {
            let (a, b) = (at.clamp(0.0, d), log.get(i + 1).map_or(d, |x| x.0.clamp(0.0, d)));
            if let Some(x) = find(id).filter(|_| b - a >= 0.05) { p.proposals.push(put(x, Status::Pending, a, b)); }
        }
        p.scenes = scenes;
    })?;
    Ok(note)
}
/// 만들어 둘 영상 하나의 편집: 지금 편집을 베껴 모양과 화질을 정하고, 장면을 하나 골랐으면 처음부터 끝까지 그 장면으로 한다. 고르지 않았으면("바꾼 대로") 찍으면서 바꾼 장면을 모두 넣는다.
fn shaped(p: &Project, o: &Output) -> Res<Project> {
    let mut q = p.clone();
    q.canvas = match o.shape.as_str() { "original" => None, x => { let k = Shape::parse(x).ok_or("모양은 wide, square, tall, original 중 하나입니다")?.size(); Some(vec![k.0, k.1]) } };
    q.quality = o.quality.map(i64::from);
    if let Some(id) = &o.scene {
        let x = q.scenes.iter().find(|x| x.id == *id).cloned().ok_or("이 영상에 쓰기로 한 장면이 없습니다")?;
        let d = q.duration;
        q.apply_scene(&x, 0.0, d);
    } else { q.take_live(); }
    Ok(q)
}
/// 구성에 적어 둔 영상들을 뒤에서 차례로 내보낸다. 방금 연 편집을 베낀 것이라, 만드는 동안 편집을 고쳐도 이 영상들은 바뀌지 않는다.
/// 하나가 안 되어도 나머지는 만든다. 결과는 하나씩 화면에 알린다. 만들기로 한 수를 준다.
fn produce(c: &Arc<Core>, setup: &Setup) -> usize {
    let (Some(p), outs) = (c.project(), setup.outputs.clone()) else { return 0 };
    if outs.is_empty() { return 0; }
    { let mut l = lock(&c.capture); if l.making == 0 { l.made.clear(); } l.making += outs.len(); }
    let (c, n, stem) = (c.clone(), outs.len(), name(&p));
    let base = stem.strip_suffix(" 화면").or_else(|| stem.strip_suffix(" screen")).unwrap_or(&stem).to_string();
    std::thread::spawn(move || for o in outs {
        let r = tools::export_wait(&c, shaped(&p, &o), &format!("{base} {}", o.name), &o.name);
        { let mut l = lock(&c.capture); l.making -= 1; l.made.push((o.name, r)); }
        c.changed();
    });
    n
}
/// 앱을 끌 때: 찍고 있었으면 파일을 마무리한다.
pub fn quit(c: &Core) { close(c) }

/// 구성을 이름으로 저장한다. 같은 이름이 있으면 바꾼다.
pub fn save(c: &Core, name: &str, setup: Setup) -> Res<Vec<Saved>> {
    let (name, setup) = (name.trim().chars().take(40).collect::<String>(), tidy(setup)?);
    if name.is_empty() { return Err("구성의 이름을 적어 주세요".into()); }
    c.set_prefs(|p| { match p.setups.iter_mut().find(|s| s.name == name) { Some(s) => s.setup = setup, None => p.setups.push(Saved { name, setup }) } p.setups.truncate(50); })?;
    Ok(lock(&c.prefs).setups.clone())
}
pub fn delete(c: &Core, name: &str) -> Res<Vec<Saved>> {
    c.set_prefs(|p| p.setups.retain(|s| s.name != name))?;
    Ok(lock(&c.prefs).setups.clone())
}
