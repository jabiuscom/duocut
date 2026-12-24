//! 바깥 MCP 연결과 바깥에서 만든 결과 가져오기. 바깥 도구는 쓸 때마다 앱이 먼저 허락을 받는다.
use crate::{asks::{self, cut, Keep, Who}, clips, state::*, talk};
use base64::{prelude::BASE64_STANDARD as B64, Engine as _};
use duocut_ai::{vault, Links};
use duocut_engine::Engine;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{path::{Path, PathBuf}, sync::Mutex};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Server { pub id: String, pub name: String, /// https://… 또는 명령
    pub target: String, /// 명령이 열쇠를 읽는 환경 변수의 이름. 주소로 잇는 것은 쓰지 않는다.
    pub env: String, pub on: bool }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved { pub servers: Vec<Server>, /// claude.ai에 연결해 둔 것들
    pub known: Vec<String>, pub on: Vec<String> }

impl Server {
    fn is_url(&self) -> bool { self.target.starts_with("http://") || self.target.starts_with("https://") }
    fn var(&self) -> String { format!("DUOCUT_MCP_{}", self.id.to_uppercase()) }
    fn takes_key(&self) -> bool { self.is_url() || !self.env.is_empty() }
    pub fn problem(&self) -> Res<()> {
        let n = &self.name;
        if n.is_empty() || n.len() > 30 || n.contains("__") || !n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') { return Err("이름은 영문·숫자로 적어 주세요".into()); }
        if n.eq_ignore_ascii_case("duocut") || n.to_lowercase().starts_with("claude") { return Err("다른 이름을 써 주세요".into()); }
        if self.target.trim().is_empty() { return Err("주소나 명령을 적어 주세요".into()); }
        if self.target.contains("${") { return Err("${ } 는 쓸 수 없습니다".into()); }
        if !self.id.chars().all(|c| c.is_ascii_alphanumeric()) { return Err("연결 번호가 올바르지 않습니다".into()); }
        let e = &self.env;
        // 프로그램을 바꿔치기할 수 있는 이름(PATH, LD_…, NODE_OPTIONS 등)은 열쇠 자리로 받지 않는다.
        if !e.is_empty() && (e.len() > 60 || e.starts_with(|c: char| c.is_ascii_digit()) || !e.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || !["KEY", "TOKEN", "SECRET", "PASSWORD", "AUTH"].iter().any(|w| e.to_uppercase().contains(w))) { return Err("키 변수의 이름은 SOME_API_KEY처럼 KEY나 TOKEN이 들어간 영문으로 적어 주세요".into()); }
        if self.is_url() {
            let u = Url::parse(&self.target).map_err(|_| "주소가 올바르지 않습니다")?;
            if u.scheme() == "http" && !here(&u) { return Err("바깥 주소는 https여야 합니다".into()); }
        }
        Ok(())
    }
    /// claude에 넘길 설정. 열쇠는 적지 않고 환경 변수 이름만 적는다. 명령줄에 적은 열쇠는 다른 프로그램도 볼 수 있다.
    fn config(&self, key: bool) -> Value {
        let mut o = if self.is_url() { json!({ "type": "http", "url": self.target }) }
            else if cfg!(windows) { let (bin, args) = windows(&self.target); json!({ "type": "stdio", "command": bin, "args": args }) }
            else { json!({ "type": "stdio", "command": "/bin/zsh", "args": ["-lc", format!("exec {}", self.target)] }) };
        if key { let v = format!("${{{}}}", self.var()); if self.is_url() { o["headers"] = json!({ "Authorization": format!("Bearer {v}") }); } else { o["env"] = json!({ self.env.as_str(): v }); } }
        o
    }
}
/// 윈도우에서 명령을 띄우는 법. 따옴표로 묶은 것은 한 낱말로 친다. 통째로 넘기면 따옴표가 두 번 풀이되어 프로그램을 찾지 못한다.
/// exe는 곧바로 띄우고, 나머지(npx, .cmd, .bat)는 cmd가 찾아 띄운다. cmd는 따옴표로 시작하는 줄에서 맨 앞과 맨 뒤의 따옴표를 떼어 버려서, 그때는 앞에 call을 둔다.
fn windows(target: &str) -> (String, Vec<String>) {
    let (mut words, mut word, mut quoted) = (vec![], None::<String>, false);
    for c in target.chars() {
        match c {
            '"' => { quoted = !quoted; word.get_or_insert_default(); }
            c if c.is_whitespace() && !quoted => words.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    let first = words.first().cloned().unwrap_or_default();
    if first.to_lowercase().ends_with(".exe") { return (first, words.split_off(1)); }
    let head = if first.contains(char::is_whitespace) { &["/c", "call"][..] } else { &["/c"] };
    ("cmd.exe".into(), head.iter().map(|s| s.to_string()).chain(words).collect())
}
/// 이 컴퓨터를 가리키는 주소인지
fn here(u: &Url) -> bool { ["localhost", "127.0.0.1", "[::1]"].contains(&u.host_str().unwrap_or("")) }
/// claude가 도구 이름에 쓰는 모양: 영문·숫자·_·- 밖의 글자는 _로 바뀐다.
fn prefix(s: &str) -> String { s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect() }

pub fn load(c: &Core) -> Saved { std::fs::read(c.data.join("links.json")).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default() }
pub fn save(c: &Core, s: &Saved) -> Res<()> {
    for x in &s.servers { x.problem()?; }
    // 명령에 열쇠를 적어 둔 사람이 있을 수 있어서, 맥에서는 나만 읽을 수 있게 둔다.
    crate::prefs::write_private(&c.data.join("links.json"), &serde_json::to_vec_pretty(s).unwrap()).map_err(|e| format!("저장하지 못했습니다: {e}"))
}
pub fn view(c: &Core) -> Value {
    let s = load(c);
    json!({ "servers": s.servers.iter().map(|x| json!({ "id": x.id, "name": x.name, "target": x.target, "env": x.env, "on": x.on, "takesKey": x.takes_key(), "hasKey": x.takes_key() && vault::link(&x.id).is_some() })).collect::<Vec<_>>(), "known": s.known, "on": s.on })
}
pub fn links(c: &Core) -> Links {
    let s = load(c);
    let mut l = Links { connectors: !s.on.is_empty(), off: s.known.iter().filter(|k| !s.on.contains(k)).map(|k| format!("mcp__{}", prefix(k))).collect(), ..Default::default() };
    for x in s.servers.iter().filter(|x| x.on && x.problem().is_ok()) {
        let key = x.takes_key().then(|| vault::link(&x.id)).flatten();
        l.servers.push((x.name.clone(), x.config(key.is_some())));
        if let Some(k) = key { l.env.push((x.var(), k)); }
    }
    if l.connectors { l.env.push(("MCP_CONNECTION_NONBLOCKING".into(), "0".into())); }
    l
}
/// AI에게 알려 줄 바깥 연결 이름들.
pub fn names(c: &Core) -> Vec<String> { let s = load(c); s.servers.into_iter().filter(|x| x.on).map(|x| x.name).chain(s.on.into_iter().map(|n| n.replace("claude.ai ", ""))).collect() }

/// claude가 바깥 도구를 쓰기 전에 부르는 문. 답의 모양은 claude가 정한 것이다.
/// 앱이 시작한 AI가 일하는 동안에만 받는다. 바깥 프로그램이 부르면 거절한다.
pub fn approve(c: &Core, who: Who, a: &Value) -> String {
    let (tool, input) = (a["tool_name"].as_str().unwrap_or(""), a["input"].clone());
    let deny = |why: &str| json!({ "behavior": "deny", "message": why }).to_string();
    let open = who == Who::Ai && c.talk.busy();
    let s = load(c);
    let all: Vec<String> = s.servers.iter().filter(|x| x.on).map(|x| x.name.clone()).chain(s.on).collect();
    let Some(server) = all.iter().find(|n| open && tool.starts_with(&format!("mcp__{}__", prefix(n)))) else { return deny("사용자가 켜 두지 않은 도구입니다") };
    let action = &tool[format!("mcp__{}__", prefix(server)).len()..];
    let shown = serde_json::to_string_pretty(&brief(&input)).unwrap_or_default();
    if shown.chars().count() > 20_000 { return deny("보낼 내용의 칸이 너무 많아 사용자가 살펴볼 수 없습니다. 작게 나누어 보내세요"); }
    // 이름이 아니라 그 주소를 믿은 것이다. 같은 이름으로 다른 곳에 이으면 다시 묻는다.
    let target = s.servers.iter().rfind(|x| x.on && x.name == *server).map_or("", |x| x.target.as_str());
    let keep = Keep { kind: format!("{tool} {target}"), amount: 0.0, covers: format!("'앱을 끌 때까지 허용'을 누르면 {action} 도구는 무엇을 보내든 다시 묻지 않습니다.") };
    match asks::permit(c, who, Some(keep), &format!("AI가 {}의 {action} 도구를 쓰려고 합니다", server.replace("claude.ai ", "")), &format!("바깥 서비스입니다. 아래 내용이 전송되고, 그 서비스의 요금이나 사용량이 들 수 있습니다.\n\n{shown}"), "사용자가 허락하지 않았거나 5분 안에 답이 없었습니다. 같은 것을 다시 시도하지 말고 다른 방법을 제안하세요") {
        Ok(()) => json!({ "behavior": "allow", "updatedInput": if input.is_object() { input } else { json!({}) } }).to_string(),
        Err(e) => deny(&e),
    }
}
/// 물음에 보일 내용. 칸은 하나도 빼지 않고 긴 글만 앞과 뒤를 남겨 줄인다. 뒤를 통째로 자르면 받는 사람 같은 중요한 칸이 숨는다.
fn brief(v: &Value) -> Value {
    match v {
        Value::String(s) => { let n = s.chars().count(); if n > 250 { json!(format!("{} …(모두 {n}자)… {}", s.chars().take(150).collect::<String>(), s.chars().skip(n - 50).collect::<String>())) } else { v.clone() } }
        Value::Array(a) => a.iter().map(brief).collect(),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), brief(v))).collect()),
        _ => v.clone(),
    }
}

/// 쓰고 나면 지우는 파일이나 폴더
pub struct Temp(pub PathBuf);
impl Drop for Temp { fn drop(&mut self) { let _ = if self.0.is_dir() { std::fs::remove_dir_all(&self.0) } else { std::fs::remove_file(&self.0) }; } }
impl Temp { pub fn new(tail: &str) -> Temp { Temp(std::env::temp_dir().join(format!("duocut-{}{tail}", uuid::Uuid::new_v4()))) } }
/// 앱이 갑자기 꺼지면(강제 종료, 정전) 임시 파일이 남는다. 시작할 때 하루가 지난 것만 치운다. 더 새것은 함께 켜 둔 다른 DuoCut이 쓰는 중일 수 있다.
pub fn sweep(dir: &Path) {
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().to_string();
        let ours = name.strip_prefix("duocut-").and_then(|n| n.get(..36)).is_some_and(|n| uuid::Uuid::parse_str(n).is_ok());
        let old = || f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 86_400);
        if ours && old() { drop(Temp(f.path())); }
    }
}
pub fn ext_of(mime: &str) -> &'static str {
    match mime.split(';').next().unwrap_or("").trim().to_lowercase().as_str() {
        "video/mp4" => "mp4", "video/quicktime" => "mov", "video/webm" => "webm", "video/x-matroska" => "mkv", "audio/mpeg" | "audio/mp3" => "mp3", "audio/wav" | "audio/x-wav" | "audio/wave" => "wav", "audio/mp4" | "audio/x-m4a" => "m4a", "audio/aac" => "aac", "audio/flac" => "flac",
        "image/jpeg" => "jpg", "image/png" => "png", "image/webp" => "webp", "image/gif" => "gif", "image/heic" => "heic", "image/tiff" => "tiff", "image/bmp" => "bmp", _ => "",
    }
}
fn stem(p: &str) -> String { Path::new(p).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default() }
fn tail(p: &str) -> String { Path::new(p).extension().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default() }
/// 주소에 적힌 %EC%82%AC 같은 것을 글자로 되돌린다.
fn decode(s: &str) -> String {
    let (mut out, mut b) = (vec![], s.as_bytes());
    while let Some((&x, rest)) = b.split_first() {
        let hex = rest.get(..2).filter(|h| x == b'%' && h.iter().all(u8::is_ascii_hexdigit)).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        out.push(hex.unwrap_or(x));
        b = if hex.is_some() { &rest[2..] } else { rest };
    }
    String::from_utf8_lossy(&out).into()
}
/// "~/"로 시작하면 홈 폴더로 바꾼다.
pub fn full(p: &str) -> String { match p.strip_prefix("~/") { Some(r) => dirs::home_dir().unwrap_or_default().join(r).to_string_lossy().to_string(), None => p.to_string() } }

/// 주소·파일 경로·data: 글을 보관함의 파일로 만든다. 실제로 열리는 이미지·영상·소리만 받는다.
pub fn import(c: &Core, who: Who, source: &str, name: Option<&str>) -> Res<String> {
    let (src, name) = (source.trim(), name.map(str::trim).filter(|n| !n.is_empty()));   // AI는 비워도 되는 칸에 빈 글을 넣곤 한다
    let tmp = Temp::new("");
    let mut base = name.unwrap_or("가져온 파일").to_string();
    let ext: String;
    if let Some(d) = src.strip_prefix("data:") {
        let (head, body) = d.split_once(',').filter(|x| x.0.contains("base64")).ok_or("data: 주소를 읽지 못했습니다")?;
        ext = ext_of(head).into();
        std::fs::write(&tmp.0, B64.decode(body.trim()).map_err(|_| "data: 주소를 읽지 못했습니다")?).map_err(|e| e.to_string())?;
    } else if src.starts_with("http://") || src.starts_with("https://") {
        let (last, mime) = get(c, who, Url::parse(src).map_err(|_| "주소가 올바르지 않습니다")?, &tmp.0)?;
        ext = match ext_of(&mime) { "" => tail(&last), e => e.into() };
        if name.is_none() && !stem(&last).is_empty() { base = stem(&last); }
    } else {
        let p = full(src);
        if !Path::new(&p).is_file() { return Err(format!("파일이 없습니다: {p}")); }
        if Path::new(&p).starts_with(c.assets()) { return Ok(p); }
        ext = tail(&p);
        if name.is_none() { base = stem(&p); }
        if is_video(&p) || is_image(&p) || is_sound(&p) { std::fs::copy(&p, &tmp.0).map_err(|e| e.to_string())?; }
    }
    let file = format!("a.{ext}");
    if ext.is_empty() { return Err("이미지·영상·소리 파일이 아닙니다 (종류를 알 수 없음)".into()); }
    if !(is_video(&file) || is_image(&file) || is_sound(&file)) { return Err(unusable(&format!("{base}.{ext}"))); }
    // 이름만 그럴듯한 파일을 걸러 낸다.
    let real = Temp(tmp.0.with_extension(&ext));
    std::fs::rename(&tmp.0, &real.0).map_err(|e| e.to_string())?;
    let x = c.engine.probe(&real.0.to_string_lossy()).map_err(|_| "열 수 없는 파일입니다")?;
    if (is_sound(&file) && x.audio == 0) || (!is_sound(&file) && x.width < 1.0) { return Err("열 수 없는 파일입니다".into()); }
    talk::going()?;
    static ONE: Mutex<()> = Mutex::new(());
    let one = lock(&ONE);   // 이름이 같은 것을 함께 받으면, 빈 이름을 고르고 쓰는 사이에 서로 덮어쓴다
    let to = clips::asset_path(c, &format!("{}.{ext}", base.replace('.', "-").chars().take(60).collect::<String>()))?;
    // 큰 파일을 옮기는 동안 멈췄으면 그것도 치운다.
    std::fs::copy(&real.0, &to).map_err(|e| format!("보관함에 넣지 못했습니다: {e}")).and_then(|_| talk::going()).inspect_err(|_| { let _ = std::fs::remove_file(&to); })?;
    drop(one);
    c.changed();
    Ok(to.to_string_lossy().into())
}
/// 주소에서 내려받고 (주소 끝의 이름, 종류)를 준다. 사이트마다 먼저 허락을 받고, 다른 사이트로 넘어갈 때도 다시 묻는다.
fn get(c: &Core, who: Who, mut u: Url, to: &Path) -> Res<(String, String)> {
    let last = decode(u.path_segments().and_then(|mut s| s.next_back()).unwrap_or(""));
    let by = if who == Who::User { String::new() } else { format!("{} 부탁한 ", who.subject()) };
    let mut agreed = String::new();
    for _ in 0..6 {
        let host = u.host_str().ok_or("주소가 올바르지 않습니다")?;
        let near = here(&u);
        if !near && u.scheme() != "https" { return Err("https 주소만 받을 수 있습니다".into()); }
        let site = match u.port() { Some(p) => format!("{host}:{p}"), None => host.into() };
        if site != agreed {
            // 제목이 길면 뒤가 창 밖으로 나간다. 진짜 주인은 이름의 끝에 적혀 있으니 뒤를 남긴다.
            let n = site.chars().count();
            let shown = if n > 40 { format!("…{}", site.chars().skip(n - 40).collect::<String>()) } else { site.clone() };
            let title = if near { format!("{by}파일을 이 컴퓨터의 다른 프로그램({shown})에서 가져올까요?") } else if agreed.is_empty() { format!("{by}파일을 {shown}에서 내려받을까요?") } else { format!("{by}파일이 {shown}에 있다고 합니다. 거기서 내려받을까요?") };
            let keep = Keep { kind: format!("get:{site}"), amount: 0.0, covers: format!("'앱을 끌 때까지 허용'을 누르면 {shown}에서는 어떤 주소의 파일이든 다시 묻지 않고 받습니다.") };
            asks::permit(c, who, Some(keep), &title, &cut(u.as_str(), 2000), "사용자가 내려받기를 허락하지 않았거나 5분 안에 답이 없었습니다")?;
            agreed = site;
        }
        match tauri::async_runtime::block_on(talk::unless(download(u.clone(), to)))? { Ok(mime) => return Ok((last, mime)), Err(next) => u = next }
    }
    Err("주소가 자꾸 다른 곳으로 넘어가서 그만두었습니다".into())
}
/// 받은 파일의 종류, 또는 넘어가라는 다음 주소.
async fn download(u: Url, to: &Path) -> Res<Result<String, Url>> {
    use std::io::Write;
    let h = reqwest::Client::builder().timeout(std::time::Duration::from_secs(1200)).redirect(reqwest::redirect::Policy::none());
    let h = if here(&u) { h.no_proxy() } else { h }.build().map_err(|e| e.to_string())?;   // 이 컴퓨터의 주소를 프록시에 물으면 엉뚱한 컴퓨터를 가리킨다
    let mut r = h.get(u.clone()).send().await.map_err(|e| format!("내려받지 못했습니다: {}", e.without_url()))?;
    let head = |k: &str| r.headers().get(k).map(|v| String::from_utf8_lossy(v.as_bytes()).trim().to_string()).unwrap_or_default();
    if r.status().is_redirection() { return Some(head("location")).filter(|l| !l.is_empty()).and_then(|l| u.join(&l).ok()).map(Err).ok_or("내려받지 못했습니다. 주소가 잘못 넘어갔습니다".into()); }
    if !r.status().is_success() { return Err(format!("내려받지 못했습니다 ({}). 주소가 만료되었을 수 있습니다", r.status().as_u16())); }
    let mime = head("content-type");
    let mut f = std::fs::File::create(to).map_err(|e| e.to_string())?;
    let mut n = 0u64;
    while let Some(b) = r.chunk().await.map_err(|e| format!("내려받다가 끊겼습니다: {}", e.without_url()))? {
        n += b.len() as u64;
        if n > 4 << 30 { return Err("파일이 너무 큽니다 (4GB까지)".into()); }
        f.write_all(&b).map_err(|e| e.to_string())?;
    }
    Ok(Ok(mime))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 바깥_연결을_거른다() {
        let s = |n: &str, t: &str| Server { id: "ab".into(), name: n.into(), target: t.into(), env: String::new(), on: true };
        assert!(s("figma", "https://mcp.example.com/mcp").problem().is_ok() && s("x", "npx thing").problem().is_ok() && s("x", "http://localhost:3").problem().is_ok());
        for (n, t) in [("한글", "x"), ("a__b", "x"), ("duocut", "x"), ("claude-x", "x"), ("x", ""), ("x", "http://a.com"), ("x", "http://localhost.a.com"), ("x", "echo ${KEY}")] { assert!(s(n, t).problem().is_err(), "{n} {t}"); }
        assert_eq!(s("x", "https://a.com").config(true)["headers"]["Authorization"], "Bearer ${DUOCUT_MCP_AB}");
        assert_eq!(prefix("claude.ai Figma"), "claude_ai_Figma");
        // 명령으로 잇는 것의 열쇠는 정한 환경 변수로만 넘긴다.
        let k = |e: &str| Server { env: e.into(), ..s("x", "npx thing") };
        assert_eq!((k("THING_API_KEY").config(true)["env"].clone(), k("THING_API_KEY").config(false)["env"].clone()), (json!({ "THING_API_KEY": "${DUOCUT_MCP_AB}" }), Value::Null));
        assert!(k("THING_API_KEY").problem().is_ok() && k("").takes_key() == false);
        for e in ["PATH", "NODE_OPTIONS", "1KEY", "A KEY", "KEY=1", "키"] { assert!(k(e).problem().is_err(), "{e}"); }
    }
    #[test]
    fn 윈도우에서_명령을_나눈다() {
        let w = |t: &str| { let (bin, args) = windows(t); format!("{bin}|{}", args.join("|")) };
        assert_eq!(w("npx -y thing  --dir \"C:\\My Files\\\""), r"cmd.exe|/c|npx|-y|thing|--dir|C:\My Files\");
        assert_eq!(w(r#""C:\Program Files\x\x.exe" --dir "C:\My Files" --name="가 나" """#), r"C:\Program Files\x\x.exe|--dir|C:\My Files|--name=가 나|");
        assert_eq!(w(r#""C:\Program Files\x\x.cmd" "가 나""#), r"cmd.exe|/c|call|C:\Program Files\x\x.cmd|가 나");
    }
    #[test]
    fn 보낼_내용을_칸마다_보인다() {
        let v = json!({ "body": "가".repeat(800), "list": [{ "to": format!("{}끝@evil.example", "a@b.c, ".repeat(60)) }], "n": 3, "short": "그대로" });
        let b = brief(&v);
        assert!(b["body"].as_str().unwrap().contains("(모두 800자)") && b["list"][0]["to"].as_str().unwrap().ends_with("끝@evil.example") && b["n"] == 3 && b["short"] == "그대로", "{b}");
        assert!(b.to_string().chars().count() < 700);
    }
    #[test]
    fn 주소의_이름을_글자로_되돌린다() {
        assert_eq!([decode("%EC%82%AC%EC%A7%84%201.png"), decode("50%"), decode("a%zz%+1b"), decode("한%2")], ["사진 1.png", "50%", "a%zz%+1b", "한%2"]);
    }
    #[cfg(unix)]
    #[test]
    fn 남은_임시_파일을_치운다() {
        let dir = Temp::new("");
        std::fs::create_dir(&dir.0).unwrap();
        let id = uuid::Uuid::new_v4();
        let names = [format!("duocut-{id}"), format!("duocut-{id}.wav"), format!("duocut-{id}새것"), format!("duocut-test-{id}"), "duocut-일.txt".into(), format!("남-{id}")];
        for (i, n) in names.iter().enumerate() {
            let f = dir.0.join(n);
            if i == 0 { std::fs::create_dir(&f).unwrap(); std::fs::write(f.join("a"), "a").unwrap(); } else { std::fs::write(&f, "a").unwrap(); }
            if !n.ends_with("새것") { std::fs::File::open(&f).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(90_000)).unwrap(); }
        }
        sweep(&dir.0);
        assert_eq!(names.iter().map(|n| dir.0.join(n).exists()).collect::<Vec<_>>(), [false, false, true, true, true, true]);
    }
}
