//! 앱 안에서 바로 촬영하기. 화면 하나, 카메라 여러 대, 마이크, 컴퓨터 소리를 파일마다 따로 쓰고, 마치면 그 녹화를 편집으로 연다.
//! 사람만 쓴다: AI와 메신저가 부르는 도구(tools.rs)에는 넣지 않는다. 카메라와 화면을 남이 볼 수 있게 되기 때문이다.
use crate::{asks::Who, awake::Awake, clips, lang, state::*, tools};
use duocut_engine::{Engine, Setup, Shot, Taken};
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
    /// 시험에서만 정한다: 녹화 폴더의 빈 자리(바이트)
    #[cfg(test)] pub free: Option<u64>,
}

/// 카메라는 화면과 함께면 얼굴 하나와 여덟 대, 화면 없이면 중심 영상 하나와 여덟 대까지다.
const MOST: usize = duocut_core::CAMS + 1;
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
/// 쓸 파일의 이름들. 중심 영상은 "화면"이고, 화면과 함께 찍은 첫 카메라는 "얼굴", 그 뒤는 "카메라2"부터다. 화면 없이 찍으면 첫 카메라가 "화면"이다.
/// 한국어가 아니면 screen, face, cam2로 적는다. 녹화 목록(state.rs)이 이 이름으로 한 녹화로 묶는다.
pub fn names(stamp: &str, live: &[String]) -> Vec<String> {
    let (screen, en) = (live.first().is_some_and(|l| l.starts_with("screen:")), lang::foreign());
    (0..live.len()).map(|i| {
        let n = if screen { i } else { i + 1 };   // 카메라 번호(1부터). 0은 화면이다
        let word = match (i, n) { (0, _) => if en { "screen" } else { "화면" }.to_string(), (_, 1) => if en { "face" } else { "얼굴" }.into(), _ => format!("{}{n}", if en { "cam" } else { "카메라" }) };
        format!("{stamp} {word}.mov")
    }).collect()
}

/// 받을 수 있는 값으로 다듬는다.
fn tidy(mut s: Setup) -> Res<Setup> {
    if s.cameras.len() > MOST { return Err(format!("카메라는 {MOST}대까지 고를 수 있습니다")); }
    let mut seen = std::collections::HashSet::new();
    s.cameras.retain(|k| !k.id.is_empty() && seen.insert(k.id.clone()));
    for k in &mut s.cameras { k.name = k.name.trim().chars().take(30).collect(); }
    if let Some(x) = &mut s.screen { x.fps = if x.fps == 60 { 60 } else { 30 }; }
    s.screen = s.screen.filter(|x| !x.id.is_empty());
    (s.mic, s.height) = (s.mic.filter(|m| !m.is_empty()), s.height.filter(|h| [1080, 2160].contains(h)));
    Ok(s)
}

/// 고를 수 있는 장치들과 저장해 둔 구성. 늘어놓기만 하므로 운영체제가 허락을 묻지 않는다.
pub fn sources(c: &Core) -> Res<Value> {
    let (s, p) = (c.engine.capture_sources()?, lock(&c.prefs).clone());
    Ok(json!({ "sources": s, "setups": p.setups, "last": p.setup }))
}
/// 구성대로 장치를 열어 미리보기를 시작한다. 열지 못한 장치는 problems에 까닭과 함께 적고 나머지는 연다. 마지막으로 쓴 구성으로 기억한다.
pub fn open(c: &Core, setup: Setup) -> Res<Value> {
    let setup = tidy(setup)?;
    if c.engine.capture_state().recording { return Err("촬영하는 동안에는 구성을 바꿀 수 없습니다".into()); }
    // 카메라의 이름만 바꿨으면 장치를 다시 열지 않는다. 다시 열면 미리보기가 잠깐 끊긴다.
    let bare = |s: &Setup| { let mut s = s.clone(); for k in &mut s.cameras { k.name.clear(); } s };
    let same = { let l = lock(&c.capture); l.opened.clone().filter(|_| bare(&l.setup) == bare(&setup)) };
    let o = match same { Some(o) => o, None => c.engine.capture_open(&setup)? };
    { let mut l = lock(&c.capture); (l.opened, l.setup) = (Some(o.clone()), setup.clone()); }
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
    let turn = { let mut l = lock(&c.capture); (l.files, l.awake, l.stopped) = (files.clone(), Some(Awake::hold()), None); l.turn += 1; l.turn };
    // 찍는 동안 빈 자리와 쓰는 쪽의 문제를 지켜본다. 그대로 두면 파일이 깨진 채 끝난다.
    let c2 = c.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(if cfg!(test) { 100 } else { 1000 }));
        if lock(&c2.capture).turn != turn { return; }
        let s = c2.engine.capture_state();
        if !s.recording { return; }
        let why = if !s.error.is_empty() { s.error } else if free(&c2, &dir).is_some_and(|n| n < LEAST) { "디스크에 빈 자리가 얼마 남지 않아 촬영을 멈췄습니다. 여기까지 찍은 것은 저장했습니다".into() } else { continue };
        if lock(&c2.capture).turn != turn { return; }
        let r = stop(&c2).unwrap_or_else(|e| json!({ "error": e }));
        let mut l = lock(&c2.capture);
        if l.turn == turn + 1 { let mut r = r; r["why"] = json!(why); l.stopped = Some(r); }   // 마치면서 번호가 하나 올랐다
        return;
    });
    Ok(files)
}
/// 찍는 중인지, 시간, 마이크 소리 크기, 버린 장면의 수. 앱이 스스로 멈췄으면 그 결과(stopped)를 한 번 준다.
pub fn state(c: &Core) -> Value {
    let mut v = json!(c.engine.capture_state());
    if let Some(s) = lock(&c.capture).stopped.take() { v["stopped"] = s; }
    v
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
pub fn stop(c: &Arc<Core>) -> Res<Value> {
    let t = end(c)?;
    let files: Vec<&str> = t.screen.iter().chain(&t.cameras).map(|f| f.path.as_str()).collect();
    let (opened, note) = match adopt(c, &t) { Ok(n) => (true, n), Err(e) => (false, e) };
    c.changed();
    Ok(json!({ "files": files, "folder": c.recordings(), "seconds": t.seconds, "dropped": t.dropped, "notes": t.notes, "opened": opened, "note": note }))
}
/// 방금 찍은 것을 편집으로 연다: 중심 영상에, 화면과 함께 찍은 첫 카메라를 얼굴로, 나머지를 카메라로 붙인다.
/// 싱크는 소리로 찾지 않고 파일이 시작한 시각의 차이를 그대로 쓴다(카메라 시간 − 화면 시간 = −늦게 시작한 만큼).
fn adopt(c: &Arc<Core>, t: &Taken) -> Res<String> {
    let main = t.screen.as_ref().ok_or("촬영한 영상이 없습니다")?;
    let setup = lock(&c.capture).setup.clone();
    let (face, rest): (Option<&Shot>, &[Shot]) = if main.id.starts_with("screen:") { (t.cameras.first(), t.cameras.get(1..).unwrap_or_default()) } else { (None, &t.cameras) };
    let _b = c.busy("여는 중…")?;
    let note = c.open(&main.path, Some(face.map_or("", |f| f.path.as_str())))?;
    if let Some(f) = face { tools::run(c, Who::User, "set_sync_offset", &json!({ "seconds": -f.start }))?; }
    for k in rest {
        let name = setup.cameras.iter().find(|d| d.id == k.id).map(|d| d.name.as_str()).filter(|n| !n.is_empty());
        clips::add_camera(c, None, &k.path, name, Some(-k.start))?;
    }
    Ok(note)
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
