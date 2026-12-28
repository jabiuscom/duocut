//! 이 컴퓨터에서만 쓰는 앱 설정: 폴더, 바깥 연결 스위치, 받아쓸 언어. 데이터 폴더의 settings.json에 둔다. 열쇠는 적지 않는다.
use crate::{state::{lock, Core, Res}, tools};
use duocut_core::{Project, Settings};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{collections::BTreeMap, path::{Path, PathBuf}};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Prefs {
    /// 비어 있으면 기본 폴더를 쓴다.
    pub recordings: Option<PathBuf>, pub assets: Option<PathBuf>, pub exports: Option<PathBuf>,
    /// 바깥 AI(MCP)의 지시를 받을지
    pub outside: bool,
    /// 받아쓸 말. 비어 있으면 한국어.
    pub language: String,
    /// 화면에 쓸 말: ko, en. 비어 있으면 컴퓨터의 말을 따른다.
    pub screen: String,
    /// 바꾼 단축키: 하는 일의 이름 → 글쇠(비어 있으면 쓰지 않는 것). 바꾸지 않은 것은 적지 않는다.
    pub keys: BTreeMap<String, String>,
    /// 새로 여는 편집에 처음부터 넣을 설정. 처음 값과 다른 것만 적는다.
    pub start: Map<String, Value>,
    /// AI에게 부탁할 때마다 함께 알려 줄 말
    pub manner: String,
    /// 허락을 기다리는 시간(분). 0이면 5분.
    pub minutes: u64,
    /// 바깥 AI에게 보기만 허락할지
    pub look: bool,
    /// 바깥 AI가 찾아올 번호. 0이면 정해 둔 번호.
    pub port: u16,
    /// Shift와 화살표로 옮길 때의 초, 새로 넣는 글자와 효과의 길이(초). 0이면 1초와 3초.
    pub jump: f64, pub length: f64,
    /// 다 내보내면 폴더를 열어 보일지
    pub reveal: bool,
    /// 내보낸 파일의 이름 뒤에 붙일 말. 정한 적이 없으면 _edit.
    pub tail: Option<String>,
    /// 이름을 붙여 저장해 둔 촬영 구성과, 마지막으로 쓴 구성
    #[serde(skip_serializing_if = "Vec::is_empty")] pub setups: Vec<crate::capture::Saved>,
    #[serde(skip_serializing_if = "Option::is_none")] pub setup: Option<duocut_engine::Setup>,
}
/// 허락을 가장 오래 기다릴 수 있는 시간(분). Claude Code와 Codex는 도구 하나를 30분까지만 기다린다(ai/src/cli.rs).
const LONGEST: u64 = 25;
/// 환경 변수로 정한 폴더. 비워 둔 변수는 없는 것으로 친다.
pub fn env_dir(name: &str) -> Option<PathBuf> { std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from) }
/// 동영상 폴더 아래의 기본 자리
pub fn movies(base: &str) -> PathBuf { let v = dirs::video_dir().unwrap_or_else(|| dirs::home_dir().unwrap_or_default()); if base.is_empty() { v } else { v.join(base) } }
/// 환경 변수, 사용자가 고른 폴더, 기본 폴더의 차례로 본다.
fn dir(env: &str, picked: &Option<PathBuf>, base: &str) -> PathBuf { env_dir(env).or_else(|| picked.clone()).unwrap_or_else(|| movies(base)) }
impl Prefs {
    pub fn load(data: &Path) -> Prefs { std::fs::read(data.join("settings.json")).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default() }
}
impl Core {
    /// 화면·얼굴 녹화를 찾는 폴더. 기본은 동영상 폴더(바로 아래 폴더까지 본다).
    pub fn recordings(&self) -> PathBuf { dir("DUOCUT_RECORDINGS", &lock(&self.prefs).recordings, "") }
    /// 만든 것과 자주 쓰는 재료를 모아 두는 폴더(보관함)
    pub fn assets(&self) -> PathBuf { dir("DUOCUT_ASSETS", &lock(&self.prefs).assets, "DuoCut/Assets") }
    /// 내보낸 영상이 가는 폴더
    pub fn exports(&self) -> PathBuf { dir("DUOCUT_EXPORTS", &lock(&self.prefs).exports, "DuoCut") }
    pub fn language(&self) -> String { Some(lock(&self.prefs).language.clone()).filter(|l| !l.is_empty()).unwrap_or(crate::lang::now().heard.into()) }

    pub(crate) fn set_prefs(&self, f: impl FnOnce(&mut Prefs)) -> Res<()> {
        let mut now = lock(&self.prefs);
        let mut p = now.clone();
        f(&mut p);
        write(&self.data.join("settings.json"), &serde_json::to_vec_pretty(&p).unwrap()).map_err(|e| format!("설정을 저장하지 못했습니다: {}", why(&e)))?;
        *now = p;
        drop(now);
        self.changed();
        Ok(())
    }
    /// 고른 AI를 바꾼다. 저장하지 못했으면 바꾸지 않는다.
    pub fn set_ai(&self, f: impl FnOnce(&mut duocut_ai::Config) -> Res<()>) -> Res<()> {
        let mut now = lock(&self.ai);
        let mut a = now.clone();
        f(&mut a)?;
        write(&self.data.join("ai.json"), &serde_json::to_vec_pretty(&a).unwrap()).map_err(|e| format!("설정을 저장하지 못했습니다: {}", why(&e)))?;
        *now = a;
        Ok(())
    }
    /// what: recordings, assets, exports. to가 없으면 기본 폴더로 돌린다.
    pub fn set_folder(&self, what: &str, to: Option<PathBuf>) -> Res<()> {
        if to.as_ref().is_some_and(|t| !t.is_dir()) { return Err("폴더를 찾지 못했습니다".into()); }
        if !["recordings", "assets", "exports"].contains(&what) { return Err("모르는 폴더입니다".into()); }
        self.set_prefs(|p| *(match what { "recordings" => &mut p.recordings, "assets" => &mut p.assets, _ => &mut p.exports }) = to)
    }
    pub fn set_language(&self, l: &str) -> Res<()> { self.set_prefs(|p| p.language = l.trim().chars().take(20).collect()) }
    pub fn minutes(&self) -> u64 { match lock(&self.prefs).minutes { 0 => 5, m => m.min(LONGEST) } }
    pub fn tail(&self) -> String { lock(&self.prefs).tail.clone().unwrap_or("_edit".into()) }
    /// 새로 만드는 편집에, 정해 둔 처음 설정을 넣는다. 그 사이에 없어진 인트로 파일 같은 것은 빼고 넣는다.
    pub fn begin(&self, p: &mut Project) {
        for (k, v) in lock(&self.prefs).start.clone() { match tools::merge(&p.settings, &Map::from_iter([(k, v)])) { Ok(s) => p.settings = s, Err(e) => crate::state::log(&format!("새 편집의 처음 설정: {e}")) } }
    }
    /// 새 편집의 처음 설정을 바꾼다. change가 없으면 모두 처음 값으로 돌린다.
    pub fn set_start(&self, change: Option<&Map<String, Value>>) -> Res<()> {
        let Some(change) = change else { return self.set_prefs(|p| p.start.clear()) };
        let mut p = Project::new("", None, 0.0, 0.0);
        self.begin(&mut p);
        let d = differs(&p.settings, Some(change))?;
        self.set_prefs(|x| x.start = d)
    }
    /// 지금 열린 편집의 설정을 새 편집의 처음 설정으로 삼는다. 배경 음악은 영상마다 달라서 뺀다.
    pub fn start_here(&self) -> Res<()> {
        let mut s = self.need()?.settings;
        s.music_path = None;
        let d = differs(&s, None).unwrap_or_default();   // 바꾸는 것이 없으면 틀릴 일도 없다
        self.set_prefs(|p| p.start = d)
    }
    /// 폴더와 바깥 연결 말고 나머지 설정 하나를 바꾼다. 받을 수 없는 값이면 바꾸지 않는다.
    pub fn set_pref(&self, key: &str, v: &Value) -> Res<()> {
        fn read<T: serde::de::DeserializeOwned>(v: &Value) -> Res<T> { serde_json::from_value(v.clone()).map_err(|_| "받을 수 없는 값입니다".into()) }
        let words = |max: usize| read::<String>(v).map(|s| s.trim().chars().take(max).collect::<String>());
        let number = |lo: f64, hi: f64| read::<f64>(v).map(|n| n.clamp(lo, hi));
        match key {
            "keys" => { let m: BTreeMap<String, String> = read(v)?; if m.len() > 200 || m.iter().any(|(k, s)| k.len() > 40 || s.len() > 40) { return Err("받을 수 없는 값입니다".into()); } self.set_prefs(|p| p.keys = m) }
            "manner" => { let t = words(2000)?; self.set_prefs(|p| p.manner = t) }
            "minutes" => { let n = read::<u64>(v)?.clamp(1, LONGEST); self.set_prefs(|p| p.minutes = n) }
            "screen" => { let t = words(5)?; if !t.is_empty() && !crate::lang::LANGS.iter().any(|l| l.code == t) { return Err("받을 수 없는 값입니다".into()); } self.set_prefs(|p| p.screen = t.clone())?; crate::lang::set(&t); Ok(()) }
            "look" => { let on = read(v)?; self.set_prefs(|p| p.look = on) }
            "port" => { let n: u16 = read::<u16>(v).ok().filter(|n| *n == 0 || *n >= 1024).ok_or("1024부터 65535까지의 수를 적어 주세요")?; self.set_prefs(|p| p.port = if n == crate::mcp::PORT { 0 } else { n }) }
            "jump" => { let n = number(0.1, 60.0)?; self.set_prefs(|p| p.jump = n) }
            "length" => { let n = number(0.5, 30.0)?; self.set_prefs(|p| p.length = n) }
            "reveal" => { let on = read(v)?; self.set_prefs(|p| p.reveal = on) }
            "tail" => { let t = words(30)?; if t.chars().any(|c| r#"/\:*?"<>|"#.contains(c) || c.is_control()) { return Err(r#"파일 이름에 쓸 수 없는 글자(/ \ : * ? " < > |)가 있습니다"#.into()); } self.set_prefs(|p| p.tail = Some(t)) }
            _ => Err("모르는 설정입니다".into()),
        }
    }
    /// 화면이 늘 알고 있어야 하는 것
    pub fn habits(&self) -> Value {
        let p = lock(&self.prefs).clone();
        let or = |v: f64, usual: f64| if v > 0.0 { v } else { usual };
        let mut new = Project::new("", None, 0.0, 0.0);
        self.begin(&mut new);
        json!({ "keys": p.keys, "manner": p.manner, "minutes": self.minutes(), "look": p.look, "port": if p.port == 0 { crate::mcp::PORT } else { p.port }, "jump": or(p.jump, 1.0), "length": or(p.length, 3.0), "reveal": p.reveal, "tail": self.tail(), "start": new.settings, "started": !p.start.is_empty() })
    }
    /// 바깥 AI의 지시를 받을지 정한다. fresh면 열쇠를 새로 만든다.
    pub fn set_outside(&self, on: bool, fresh: bool) -> Res<()> {
        self.door.open(&self.data, on, fresh)?;
        if !on || fresh { self.asks.forget(crate::asks::Who::Outside); }   // "앱을 끌 때까지" 허락한 것은 그때 연결한 프로그램에 한 것이다
        self.set_prefs(|p| p.outside = on)
    }
    /// 설정 화면의 "일반"에 보일 것. 바깥 열쇠는 켰을 때만 준다.
    pub fn general(&self) -> Value {
        let folder = |k: &str, env: &str, now: PathBuf| json!({ "id": k, "path": now, "picked": match k { "recordings" => lock(&self.prefs).recordings.is_some(), "assets" => lock(&self.prefs).assets.is_some(), _ => lock(&self.prefs).exports.is_some() }, "fixed": env_dir(env).is_some() });
        json!({ "version": env!("CARGO_PKG_VERSION"), "data": self.data, "language": self.language(), "screen": lock(&self.prefs).screen, "speaks": crate::lang::now().code, "langs": crate::lang::LANGS.iter().map(|l| (l.code, l.name)).collect::<Vec<_>>(),
            "folders": [folder("recordings", "DUOCUT_RECORDINGS", self.recordings()), folder("assets", "DUOCUT_ASSETS", self.assets()), folder("exports", "DUOCUT_EXPORTS", self.exports())],
            "outside": lock(&self.prefs).outside || self.door.outside().is_some(), "key": self.door.outside(), "busyPort": self.door.moved(), "url": self.door.port().filter(|_| !self.door.moved()).map(crate::mcp::url) })
    }
}

/// 처음 값과 다른 설정만 추린다. change가 있으면 그것을 바꾼 다음에 본다.
fn differs(s: &Settings, change: Option<&Map<String, Value>>) -> Res<Map<String, Value>> {
    let s = match change { Some(a) => tools::merge(s, a)?, None => s.clone() };
    let (now, usual) = (json!(s), json!(Settings::default()));
    Ok(now.as_object().unwrap().iter().filter(|(k, v)| usual[k.as_str()] != **v).map(|(k, v)| (k.clone(), v.clone())).collect())
}

/// 저장 폴더를 준비하고, 앱이 하나만 켜지게 쥐고 있을 파일을 함께 준다. 쓸 수 없는 폴더면 그 까닭을 알린다. 켜 놓고 나면 고친 것이 하나도 저장되지 않는다.
pub fn home() -> Res<(PathBuf, std::fs::File)> { home_in(env_dir("DUOCUT_DATA").or_else(|| Some(dirs::data_dir()?.join("DuoCutRust"))).ok_or("저장 폴더를 찾지 못했습니다")?) }
pub fn home_in(data: PathBuf) -> Res<(PathBuf, std::fs::File)> {
    let key = std::fs::create_dir_all(data.join("projects")).and_then(|_| std::fs::File::create(data.join("lock"))).map_err(|e| format!("저장 폴더를 쓸 수 없습니다: {}\n{}", why(&e), data.display()))?;
    Ok((data, key))
}

/// 쓰다가 꺼져도 예전 내용이 남게, 옆에 쓴 뒤 바꿔 넣는다.
pub fn write(f: &Path, d: &[u8]) -> std::io::Result<()> { put(f, d, false) }
/// 맥에서는 나만 읽을 수 있는 파일로 쓴다. 윈도우의 데이터 폴더는 본디 그 사용자만 읽는다.
pub fn write_private(f: &Path, d: &[u8]) -> std::io::Result<()> { put(f, d, true) }
fn put(f: &Path, d: &[u8], #[allow(unused)] private: bool) -> std::io::Result<()> {
    use std::io::{ErrorKind::NotFound, Write};
    // 창과 AI가 같은 편집을 한꺼번에 저장하면 옆에 쓴 파일이 서로 섞인다. 한 번에 하나씩 쓴다.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let (_one, tmp) = (lock(&ONE), f.with_extension("tmp"));
    let _ = std::fs::remove_file(&tmp);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)] if private { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); }
    let go = || {
        // 쓰는 동안 사용자가 폴더를 지웠으면 다시 만든다.
        let mut t = o.open(&tmp).or_else(|e| match f.parent() { Some(d) if e.kind() == NotFound => std::fs::create_dir_all(d).and_then(|_| o.open(&tmp)), _ => Err(e) })?;
        t.write_all(d)?;
        ordered(&t)?;
        drop(t);
        // 윈도우에서는 백신이나 백업 프로그램이 예전 파일을 잠깐 쥐고 있으면 바꾸지 못한다.
        let waits: &[u64] = if cfg!(windows) { &[20, 60, 180, 400] } else { &[] };
        for ms in waits { if std::fs::rename(&tmp, f).is_ok() { return Ok(()); } std::thread::sleep(std::time::Duration::from_millis(*ms)); }
        std::fs::rename(&tmp, f)
    };
    go().inspect_err(|_| { let _ = std::fs::remove_file(&tmp); })
}
/// 내용이 디스크에 적힌 뒤에 이름이 바뀌게 한다. 이름만 먼저 바뀐 채로 전기가 나가면 예전 내용까지 잃는다.
fn ordered(t: &std::fs::File) -> std::io::Result<()> {
    // 맥의 sync_all은 디스크의 캐시를 다 비울 때까지 기다린다(재어 보니 5ms, 이것은 1ms). 슬라이더를 끄는 동안에도 저장하므로 차례만 지켜 주는 것을 쓴다.
    // 네트워크 폴더에는 둘 다 모르는 것이 있다. 그런 곳에서도 저장은 되어야 하므로 어디에나 있는 fsync를 쓴다.
    #[cfg(target_os = "macos")] { let fd = std::os::fd::AsRawFd::as_raw_fd(t); if unsafe { libc::fcntl(fd, libc::F_BARRIERFSYNC) != -1 || libc::fsync(fd) == 0 } { return Ok(()); } }
    t.sync_all()
}
/// 파일을 쓰거나 읽지 못한 까닭. 흔한 것은 할 일을 알 수 있게 우리말로 적는다.
pub fn why(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() { StorageFull | QuotaExceeded => "디스크에 빈 자리가 없습니다".into(), PermissionDenied => "그 폴더나 파일을 쓸 권한이 없거나, 다른 프로그램이 쓰고 있습니다".into(), ReadOnlyFilesystem => "읽기만 할 수 있는 디스크입니다".into(), NotFound => "폴더나 파일을 찾을 수 없습니다".into(), _ => e.to_string() }
}
/// 파일을 덮어쓰기 전에 옆에 남겨 둔다. 이미 남겨 둔 것은 덮지 않고 번호를 올린다. 남긴 파일의 자리를 준다.
pub fn aside(f: &Path) -> std::io::Result<PathBuf> {
    let to = (1..).map(|n| f.with_extension(format!("{n}.bak"))).find(|b| !b.exists()).unwrap();
    std::fs::copy(f, &to).inspect_err(|_| { let _ = std::fs::remove_file(&to); })?;
    Ok(to)
}
/// 깨진 설정 파일을 옆으로 치우고 그 이름들을 준다. 두면 처음 값으로 켜졌다가 다음에 설정을 바꿀 때 말없이 덮어쓴다.
/// 깨진 것이 아니라 지금 읽지 못하는 것이면 그 까닭을 준다. 그대로 켜도 똑같이 덮어쓰게 된다.
pub fn damaged(data: &Path) -> Res<Vec<String>> {
    fn reads<T: serde::de::DeserializeOwned>(d: &[u8]) -> bool { serde_json::from_slice::<T>(d).is_ok() }
    let mut out = vec![];
    for f in std::fs::read_dir(data).into_iter().flatten().flatten().map(|e| e.path()).filter(|f| f.extension().is_some_and(|e| e == "json") && f.is_file()) {
        let n = crate::state::file_name(&f.to_string_lossy());
        let d = std::fs::read(&f).map_err(|e| format!("설정 파일을 읽지 못했습니다. 잠시 뒤 다시 켜 주세요: {n}\n{}", why(&e)))?;
        let good = match n.as_str() { "settings.json" => reads::<Prefs>(&d), "ai.json" => reads::<duocut_ai::Config>(&d), _ => reads::<Value>(&d) };
        if !good && aside(&f).is_ok() && std::fs::remove_file(&f).is_ok() { out.push(n); }
    }
    Ok(out)
}
