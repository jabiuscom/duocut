//! 유튜브 계정을 잇고 완성 영상을 올린다.
//! 지키는 것:
//!  - 로그인은 브라우저의 구글 화면에서 사용자가 직접 한다. 앱은 비밀번호를 보지 않는다.
//!  - 구글 프로젝트(클라이언트)는 사용자의 것을 쓴다. 앱에는 어떤 키도 넣어 나눠 주지 않는다.
//!  - 받은 열쇠는 운영체제의 보관함에만 둔다. 구글의 주소로만 보낸다.
//!  - 권한은 올리기와 채널 이름 보기 둘만 받는다. 지우거나 고치는 권한은 받지 않는다.
//!  - 올리는 것은 화면에서 사람이 누를 때만 한다. AI와 메신저에는 이 길이 없다.
use crate::state::*;
use base64::{prelude::BASE64_URL_SAFE_NO_PAD as B64, Engine as _};
use duocut_ai::vault;
use reqwest::{header::HeaderMap, Method, StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{io::{Read, Seek}, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc, Mutex}, time::{Duration, Instant, SystemTime}};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpListener};

const SCOPES: [&str; 2] = ["https://www.googleapis.com/auth/youtube.upload", "https://www.googleapis.com/auth/youtube.readonly"];
/// 한 번에 보내는 크기. 256KB의 배수여야 한다. https://developers.google.com/youtube/v3/guides/using_resumable_upload_protocol
const PART: u64 = 8 << 20;
/// 끊기거나 그쪽이 바쁘면 이만큼(천분의 일 초)씩 쉬었다가 이어서 보낸다.
const RESTS: [u64; 7] = [1000, 2000, 5000, 10_000, 20_000, 40_000, 60_000];

/// 주소들. 시험은 이 컴퓨터 안의 가짜 서버로 한다.
#[derive(Clone)]
pub struct Hosts { pub login: String, pub token: String, pub revoke: String, pub api: String, pub rest: u64 }
impl Default for Hosts {
    fn default() -> Self { Hosts { login: "https://accounts.google.com/o/oauth2/v2/auth".into(), token: "https://oauth2.googleapis.com/token".into(), revoke: "https://oauth2.googleapis.com/revoke".into(), api: "https://www.googleapis.com".into(), rest: 1 } }
}
/// 파일(youtube.json)에 남기는 것. 열쇠는 없다.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved { client: String, channel: String, id: String }
#[derive(Clone, Default, Serialize)]
pub struct Sending { pub file: String, pub progress: Option<f64>, pub note: String, pub error: Option<String>, pub link: Option<String> }
#[derive(Default)]
pub struct Tube { file: PathBuf, saved: Mutex<Saved>, token: Mutex<Option<(String, Instant)>>, sending: Mutex<Option<Sending>>, stop: AtomicBool, /// 로그인을 기다리는 중이면, 그만두라는 신호
    waiting: Mutex<Option<Arc<AtomicBool>>>, pub hosts: Mutex<Hosts> }
impl Tube {
    pub fn load(data: &Path) -> Tube {
        let file = data.join("youtube.json");
        let saved = std::fs::read(&file).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        Tube { file, saved: Mutex::new(saved), ..Default::default() }
    }
    fn keep(&self, s: Saved) -> Res<()> {
        let half = self.file.with_extension("tmp");
        std::fs::write(&half, json!(s).to_string()).and_then(|_| std::fs::rename(&half, &self.file)).map_err(|e| format!("설정을 저장하지 못했습니다: {e}"))?;
        *lock(&self.saved) = s;
        Ok(())
    }
    pub fn sending(&self) -> bool { lock(&self.sending).as_ref().is_some_and(|s| s.progress.is_some()) }
}
pub fn view(c: &Core) -> Value {
    let s = lock(&c.tube.saved).clone();
    json!({ "client": !s.client.is_empty(), "channel": s.channel, "id": s.id, "waiting": lock(&c.tube.waiting).is_some(), "sending": *lock(&c.tube.sending) })
}
fn tell(c: &Core) { (c.emit)("youtube", view(c)); }
fn note(c: &Core, f: impl FnOnce(&mut Sending)) { if let Some(s) = lock(&c.tube.sending).as_mut() { f(s); } tell(c); }

fn http() -> reqwest::Client { reqwest::Client::builder().connect_timeout(Duration::from_secs(20)).timeout(Duration::from_secs(600)).redirect(reqwest::redirect::Policy::none()).build().unwrap() }
pub fn form(url: impl reqwest::IntoUrl, l: &[(&str, &str)]) -> reqwest::RequestBuilder { http().post(url).header("Content-Type", "application/x-www-form-urlencoded").body(Url::parse_with_params("http://x", l).ok().and_then(|u| u.query().map(String::from)).unwrap_or_default()) }
fn random() -> String { format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple()) }

/// 구글 클라우드에서 받은 클라이언트를 적어 둔다. 바꾸면 앞의 연결은 끊긴 것으로 본다.
pub fn client(c: &Core, id: &str, secret: &str) -> Res<()> {
    let (id, secret) = (id.trim(), secret.trim());
    if !id.ends_with(".apps.googleusercontent.com") || id.len() > 200 || !id.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c)) { return Err("클라이언트 ID는 .apps.googleusercontent.com으로 끝납니다. 구글 화면에서 그대로 복사해 넣어 주세요".into()); }
    if secret.is_empty() || secret.len() > 200 || !secret.chars().all(|c| c.is_ascii_graphic()) { return Err("클라이언트 보안 비밀번호를 넣어 주세요".into()); }
    if c.tube.sending() { return Err("올리는 중에는 바꿀 수 없습니다".into()); }
    vault::set_tube("secret", secret)?;
    vault::set_tube("refresh", "")?;
    *lock(&c.tube.token) = None;
    c.tube.keep(Saved { client: id.into(), ..Default::default() })?;
    tell(c);
    Ok(())
}
/// 구글이 내려 주는 client_secret_….json에서 읽는다.
pub fn client_file(c: &Core, path: &str) -> Res<()> {
    let f = Path::new(path);
    if f.metadata().map_err(|_| "파일을 읽지 못했습니다")?.len() > 64 << 10 { return Err("구글에서 받은 클라이언트 파일이 아닙니다".into()); }
    let o: Value = std::fs::read(f).ok().and_then(|d| serde_json::from_slice(&d).ok()).ok_or("구글에서 받은 클라이언트 파일이 아닙니다")?;
    if o["web"].is_object() { return Err("'웹 애플리케이션'으로 만든 클라이언트입니다. '데스크톱 앱'으로 새로 만들어 주세요".into()); }
    let k = &o["installed"];
    client(c, k["client_id"].as_str().ok_or("구글에서 받은 클라이언트 파일이 아닙니다")?, k["client_secret"].as_str().unwrap_or(""))
}

/// 구글이 준 오류를 사람이 할 일로 바꾼다.
fn why(code: StatusCode, body: &[u8]) -> String {
    let o: Value = serde_json::from_slice(body).unwrap_or_default();
    let reason = o["error"]["errors"][0]["reason"].as_str().or(o["error"].as_str()).unwrap_or("");
    let said = o["error"]["message"].as_str().or(o["error_description"].as_str()).unwrap_or("").chars().take(300).collect::<String>();
    match reason {
        "invalid_grant" => "유튜브 연결이 끊겼습니다. 계정을 다시 연결해 주세요".into(),
        "invalid_client" | "unauthorized_client" => "클라이언트 ID나 보안 비밀번호가 맞지 않습니다. 구글 화면에서 다시 복사해 주세요".into(),
        "accessNotConfigured" => "구글 프로젝트에서 YouTube Data API v3를 아직 켜지 않았습니다. 켜고 몇 분 뒤에 다시 해 주세요".into(),
        "quotaExceeded" | "rateLimitExceeded" | "userRateLimitExceeded" | "dailyLimitExceeded" => "오늘 쓸 수 있는 유튜브 API의 양을 다 썼습니다. 미국 태평양 시각 자정이 지나면 다시 됩니다".into(),
        "uploadLimitExceeded" => "이 채널이 하루에 올릴 수 있는 수를 넘었습니다. 내일 다시 해 주세요".into(),
        "youtubeSignupRequired" => "이 계정에는 유튜브 채널이 없습니다. 유튜브에서 채널을 먼저 만들어 주세요".into(),
        "insufficientPermissions" => "유튜브에 올리는 권한이 없습니다. 계정을 다시 연결하고, 구글 화면에서 두 가지 권한에 모두 표시해 주세요".into(),
        _ => format!("유튜브 오류 {}{}", code.as_u16(), if said.is_empty() { String::new() } else { format!(": {said}") }),
    }
}
pub struct Answer { pub code: StatusCode, head: HeaderMap, pub body: Vec<u8> }
impl Answer {
    fn good(self) -> Res<Answer> { if self.code.is_success() { Ok(self) } else { Err(why(self.code, &self.body)) } }
    fn json(&self) -> Res<Value> { serde_json::from_slice(&self.body).map_err(|_| "구글이 알아볼 수 없는 답을 보냈습니다".into()) }
}
pub async fn send(q: reqwest::RequestBuilder) -> Res<Answer> {
    let r = q.send().await.map_err(|e| format!("연결하지 못했습니다: {}", e.without_url()))?;
    let (code, head) = (r.status(), r.headers().clone());
    Ok(Answer { code, head, body: r.bytes().await.map_err(|e| format!("답을 받다가 끊겼습니다: {}", e.without_url()))?.to_vec() })
}

/// 지금 쓸 수 있는 열쇠. 곧 끝나면 새로 받는다.
async fn token(c: &Core) -> Res<String> {
    if let Some((t, end)) = lock(&c.tube.token).clone() { if end > Instant::now() + Duration::from_secs(90) { return Ok(t); } }
    let (id, url) = (lock(&c.tube.saved).client.clone(), lock(&c.tube.hosts).token.clone());
    let r = send(form(url, &[("client_id", id.as_str()), ("client_secret", &vault::tube("secret")?), ("grant_type", "refresh_token"), ("refresh_token", &vault::tube("refresh")?)])).await?;
    // 사용자가 구글 쪽에서 끊었다. 남은 것을 지운다.
    if r.code == StatusCode::BAD_REQUEST && r.json().is_ok_and(|o| o["error"] == "invalid_grant") { forget(c)?; }
    keep_token(c, &r.good()?.json()?)
}
fn keep_token(c: &Core, o: &Value) -> Res<String> {
    let t = o["access_token"].as_str().ok_or("구글이 열쇠를 주지 않았습니다")?.to_string();
    *lock(&c.tube.token) = Some((t.clone(), Instant::now() + Duration::from_secs(o["expires_in"].as_u64().unwrap_or(3600))));
    Ok(t)
}
fn forget(c: &Core) -> Res<()> {
    *lock(&c.tube.token) = None;
    vault::set_tube("refresh", "")?;
    let client = lock(&c.tube.saved).client.clone();
    c.tube.keep(Saved { client, ..Default::default() })?;
    tell(c);
    Ok(())
}

/// 로그인을 기다리는 동안만 살아 있는 표시
struct Waiting<'a>(&'a Core);
impl Drop for Waiting<'_> { fn drop(&mut self) { *lock(&self.0.tube.waiting) = None; tell(self.0); } }
pub fn give_up(c: &Core) { if let Some(f) = &*lock(&c.tube.waiting) { f.store(true, Relaxed); } }

/// 브라우저로 구글의 로그인 화면을 열고, 답이 이 컴퓨터로 돌아오면 채널을 적어 둔다. open은 주소를 여는 일.
pub async fn connect(c: &Core, open: impl FnOnce(&str) -> Res<()>) -> Res<String> {
    let id = lock(&c.tube.saved).client.clone();
    if id.is_empty() { return Err("구글 클라이언트를 먼저 넣어 주세요".into()); }
    if c.tube.sending() { return Err("올리는 중에는 바꿀 수 없습니다".into()); }
    let secret = vault::tube("secret")?;
    let stop = Arc::new(AtomicBool::new(false));
    { let mut w = lock(&c.tube.waiting); if w.is_some() { return Err("이미 로그인을 기다리고 있습니다. 브라우저를 봐 주세요".into()); } *w = Some(stop.clone()); }
    let _w = Waiting(c);
    tell(c);
    let door = TcpListener::bind("127.0.0.1:0").await.map_err(|e| format!("답을 받을 자리를 열지 못했습니다: {e}"))?;
    let back = format!("http://127.0.0.1:{}", door.local_addr().map_err(|e| e.to_string())?.port());
    let (verifier, state, hosts) = (random(), random(), lock(&c.tube.hosts).clone());
    let url = Url::parse_with_params(&hosts.login, &[("client_id", id.as_str()), ("redirect_uri", &back), ("response_type", "code"), ("scope", &SCOPES.join(" ")), ("state", &state), ("code_challenge", &B64.encode(Sha256::digest(verifier.as_bytes()))), ("code_challenge_method", "S256"), ("access_type", "offline"), ("prompt", "consent select_account")]).map_err(|e| e.to_string())?;
    open(url.as_str())?;
    let code = tokio::select! {
        r = listen(&door, &state) => r?,
        _ = async { while !stop.load(Relaxed) { tokio::time::sleep(Duration::from_millis(100)).await; } } => return Err("연결을 그만두었습니다".into()),
        _ = tokio::time::sleep(Duration::from_secs(600)) => return Err("10분 동안 로그인이 끝나지 않아 그만두었습니다".into()),
    };
    drop(door);
    let o = send(form(&hosts.token, &[("client_id", id.as_str()), ("client_secret", &secret), ("code", &code), ("code_verifier", &verifier), ("grant_type", "authorization_code"), ("redirect_uri", &back)])).await?.good()?.json()?;
    let refresh = o["refresh_token"].as_str().ok_or("구글이 이어서 쓸 열쇠를 주지 않았습니다. 다시 연결해 주세요")?.to_string();
    let access = o["access_token"].as_str().unwrap_or("").to_string();
    let got = async {
        let scope = o["scope"].as_str().unwrap_or("");
        if !SCOPES.iter().all(|s| scope.split(' ').any(|x| x == *s)) { return Err("권한이 빠졌습니다. 다시 연결하면서 구글 화면의 두 가지 권한에 모두 표시해 주세요".to_string()); }
        let l = send(http().get(format!("{}/youtube/v3/channels?part=snippet&mine=true", hosts.api)).bearer_auth(&access)).await?.good()?.json()?;
        let k = &l["items"][0];
        Ok(Saved { client: id.clone(), channel: k["snippet"]["title"].as_str().ok_or("이 계정에는 유튜브 채널이 없습니다. 유튜브에서 채널을 먼저 만들어 주세요")?.into(), id: k["id"].as_str().unwrap_or("").into() })
    }.await;
    // 쓰지 못할 연결은 구글에도 남기지 않는다.
    let done = match got { Ok(s) => s, Err(e) => { let _ = revoke(c, &refresh).await; return Err(e); } };
    vault::set_tube("refresh", &refresh)?;
    keep_token(c, &o)?;
    let name = done.channel.clone();
    c.tube.keep(done)?;
    Ok(name)
}
/// 구글이 브라우저를 돌려보낸 주소에서 코드를 꺼낸다. 다른 프로그램이나 웹페이지가 보낸 것(state가 다르다)은 거절한다.
async fn listen(door: &TcpListener, state: &str) -> Res<String> {
    loop {
        let Ok((mut s, _)) = door.accept().await else { continue };
        let mut head = vec![];
        let _ = tokio::time::timeout(Duration::from_secs(5), async { let mut b = [0u8; 2048]; while head.len() < 16_384 && !head.windows(4).any(|w| w == b"\r\n\r\n") { match s.read(&mut b).await { Ok(n) if n > 0 => head.extend_from_slice(&b[..n]), _ => break } } }).await;
        let line = String::from_utf8_lossy(&head).lines().next().unwrap_or("").to_string();
        let mut w = line.split(' ');
        let url = match (w.next(), w.next()) { (Some("GET"), Some(p)) if p.starts_with("/?") => Url::parse(&format!("http://127.0.0.1{p}")).ok(), _ => None };
        let get = |k: &str| url.as_ref().and_then(|u| u.query_pairs().find(|x| x.0 == k).map(|x| x.1.to_string()));
        let mine = get("state").as_deref() == Some(state);
        let (code, text) = match (mine, get("code"), get("error")) {
            (true, Some(_), _) => ("200 OK", "구글 로그인을 마쳤습니다. 이 창을 닫고 DuoCut으로 돌아가세요."),
            (true, ..) => ("200 OK", "연결하지 않았습니다. 이 창을 닫고 DuoCut으로 돌아가세요."),
            _ => ("404 Not Found", "DuoCut"),
        };
        let page = format!("<!doctype html><meta charset=utf-8><title>DuoCut</title><body style=\"font:18px system-ui;margin:20vh auto;text-align:center;background:#121214;color:#eee\"><p>{text}</p>");
        let _ = s.write_all(format!("HTTP/1.1 {code}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{page}", page.len()).as_bytes()).await;
        let _ = s.shutdown().await;
        if !mine { continue; }
        if let Some(k) = get("code") { return Ok(k); }
        return Err(match get("error").as_deref() { Some("access_denied") | None => "구글 화면에서 허용하지 않아 연결하지 않았습니다".into(), Some(e) => format!("구글이 연결을 거절했습니다: {}", e.chars().take(80).collect::<String>()) });
    }
}
async fn revoke(c: &Core, token: &str) -> Res<()> {
    let url = lock(&c.tube.hosts).revoke.clone();
    let r = send(form(url, &[("token", token)])).await?;
    // 400은 이미 끊긴 것이다.
    if r.code.is_success() || r.code == StatusCode::BAD_REQUEST { Ok(()) } else { Err(why(r.code, &r.body)) }
}
/// 구글에서 권한을 거두고, 이 컴퓨터의 열쇠와 채널 이름을 지운다. all이면 클라이언트도 지운다.
pub async fn disconnect(c: &Core, all: bool) -> Res<String> {
    if c.tube.sending() { return Err("올리는 중에는 끊을 수 없습니다. 먼저 멈춰 주세요".into()); }
    let r = match vault::tube("refresh") { Ok(t) => revoke(c, &t).await, Err(_) => Ok(()) };
    forget(c)?;
    if all { vault::set_tube("secret", "")?; c.tube.keep(Saved::default())?; tell(c); }
    Ok(match r { Ok(_) => "연결을 끊고 이 컴퓨터에 둔 열쇠를 지웠습니다".into(), Err(_) => "이 컴퓨터의 열쇠는 지웠습니다. 구글에는 알리지 못했으니, 구글 계정의 '서드 파티 앱 및 서비스'에서 DuoCut을 지워 주세요".into() })
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Upload { pub path: String, /// youtube나 shorts. 적어 둔 글을 가져온다
    pub place: String, /// private, unlisted, public
    pub privacy: String, /// 이때 공개한다(ISO 8601). private일 때만
    #[serde(default)] pub at: Option<String>, /// 아동용인지. 법에 따라 올리는 사람이 정해야 한다
    pub kids: bool, /// 실제처럼 보이는 것을 AI로 만들거나 고쳤는지
    pub altered: bool, #[serde(default)] pub quiet: bool, /// 표지로 쓸 그림
    #[serde(default)] pub cover: Option<String> }

/// 올릴 정보. 규칙에 맞지 않으면 보내기 전에 알린다. https://developers.google.com/youtube/v3/docs/videos
fn about(u: &Upload, title: &str, text: &str) -> Res<Value> {
    if title.is_empty() { return Err("제목을 적어 주세요".into()); }
    if title.chars().count() > 100 { return Err("제목은 100자까지입니다".into()); }
    if text.chars().count() > 5000 { return Err("설명은 5,000자까지입니다(해시태그 포함)".into()); }
    if title.contains(['<', '>']) || text.contains(['<', '>']) { return Err("제목과 설명에는 < 와 >를 쓸 수 없습니다".into()); }
    if !["private", "unlisted", "public"].contains(&&*u.privacy) { return Err("공개 범위를 골라 주세요".into()); }
    let mut s = json!({ "privacyStatus": u.privacy, "selfDeclaredMadeForKids": u.kids, "containsSyntheticMedia": u.altered });
    if let Some(t) = u.at.as_deref().filter(|t| !t.is_empty()) {
        if u.privacy != "private" { return Err("예약은 비공개로 올릴 때만 할 수 있습니다".into()); }
        if t.len() > 40 || !t.ends_with('Z') || !t.contains('T') { return Err("예약 시각이 올바르지 않습니다".into()); }
        s["publishAt"] = json!(t);
    }
    Ok(json!({ "snippet": { "title": title, "description": text }, "status": s }))
}
pub fn stamp(f: &Path) -> Res<(u64, Option<SystemTime>)> { f.metadata().map(|m| (m.len(), m.modified().ok())).map_err(|_| "올릴 파일을 찾을 수 없습니다. 내보내기를 다시 해 주세요".into()) }

/// 올리기를 시작한다. 진행은 youtube 알림으로 간다.
pub fn upload(c: &Arc<Core>, u: Upload) -> Res<()> {
    if lock(&c.tube.saved).channel.is_empty() { return Err("유튜브 계정을 먼저 연결해 주세요".into()); }
    if !is_video(&u.path) { return Err("영상 파일을 골라 주세요".into()); }
    if u.place != "youtube" && u.place != "shorts" { return Err("유튜브와 쇼츠만 바로 올릴 수 있습니다".into()); }
    let (title, text) = crate::social::words(c, &u.place)?;
    let (what, was) = (about(&u, &title, &text)?, stamp(Path::new(&u.path))?);
    if was.0 == 0 { return Err("빈 파일입니다".into()); }
    if u.cover.as_ref().is_some_and(|f| !is_image(f) || Path::new(f).metadata().map_or(true, |m| m.len() > 50 << 20)) { return Err("표지는 50MB까지의 jpg나 png 그림이어야 합니다".into()); }
    {
        let mut s = lock(&c.tube.sending);
        if s.as_ref().is_some_and(|s| s.progress.is_some()) { return Err("이미 올리는 중입니다".into()); }
        c.tube.stop.store(false, Relaxed);
        *s = Some(Sending { file: file_name(&u.path), progress: Some(0.0), note: "올릴 준비를 하는 중…".into(), ..Default::default() });
    }
    tell(c);
    let c = c.clone();
    tauri::async_runtime::spawn(async move {
        let r = go(&c, &u, what, was).await;
        note(&c, |s| { s.progress = None; match r { Ok((link, more)) => { s.note = format!("올렸습니다{more}"); s.link = Some(link); } Err(e) => { s.note = String::new(); s.error = Some(e); } } });
        c.changed();
    });
    Ok(())
}
#[cfg(test)]
pub fn expire(c: &Core) { *lock(&c.tube.token) = None; }
pub fn stop(c: &Core) { c.tube.stop.store(true, Relaxed); }
/// 끝난 일의 알림을 치운다.
pub fn clear(c: &Core) { { let mut s = lock(&c.tube.sending); if s.as_ref().is_some_and(|s| s.progress.is_none()) { *s = None; } } tell(c); }

const STOPPED: &str = "올리기를 멈췄습니다. 유튜브에는 올라가지 않았습니다";
async fn rest(c: &Core, ms: u64) -> Res<()> {
    let end = Instant::now() + Duration::from_millis(ms / lock(&c.tube.hosts).rest.max(1));
    while Instant::now() < end { if c.tube.stop.load(Relaxed) { return Err(STOPPED.into()); } tokio::time::sleep(Duration::from_millis(50)).await; }
    Ok(())
}
/// 열쇠를 다른 곳으로 보내지 않게, 올릴 주소가 구글의 것인지 본다.
fn ours(url: &str, api: &str) -> bool { match (Url::parse(url), Url::parse(api)) { (Ok(u), Ok(a)) => u.scheme() == a.scheme() && (u.host_str() == a.host_str() && u.port() == a.port() || u.scheme() == "https" && u.host_str().is_some_and(|h| h.ends_with(".googleapis.com"))), _ => false } }

async fn go(c: &Core, u: &Upload, what: Value, was: (u64, Option<SystemTime>)) -> Res<(String, String)> {
    let (web, api, size, path) = (http(), lock(&c.tube.hosts).api.clone(), was.0, PathBuf::from(&u.path));
    let mime = "video/*";
    let r = send(web.post(format!("{api}/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status&notifySubscribers={}", !u.quiet)).bearer_auth(token(c).await?)
        .header("X-Upload-Content-Length", size).header("X-Upload-Content-Type", mime).json(&what)).await?.good()?;
    let to = r.head.get("location").and_then(|v| v.to_str().ok()).filter(|l| ours(l, &api)).ok_or("유튜브가 올릴 자리를 주지 않았습니다. 다시 해 주세요")?.to_string();
    let (mut at, mut tries, mut ask) = (0u64, 0usize, false);
    let made = loop {
        if c.tube.stop.load(Relaxed) {
            // 멈추라는 말과 엇갈려 이미 다 올라갔을 수도 있다. 물어보고, 아니면 받은 것을 버리게 한다.
            let t = token(c).await?;
            if let Ok(r) = send(web.put(&to).bearer_auth(&t).header("Content-Range", format!("bytes */{size}")).header("Content-Length", 0)).await { if r.code.is_success() { break r.json()?; } }
            let _ = web.request(Method::DELETE, &to).bearer_auth(t).send().await;
            return Err(STOPPED.into());
        }
        if stamp(&path)? != was { return Err("올리는 사이에 영상 파일이 바뀌어서 멈췄습니다. 다시 올려 주세요".into()); }
        let q = web.put(&to).bearer_auth(token(c).await?);
        let q = if ask { q.header("Content-Range", format!("bytes */{size}")).header("Content-Length", 0) } else {
            let (f, n) = (path.clone(), PART.min(size - at));
            let part = tokio::task::spawn_blocking(move || { let mut f = std::fs::File::open(f)?; f.seek(std::io::SeekFrom::Start(at))?; let mut b = vec![0; n as usize]; f.read_exact(&mut b)?; std::io::Result::Ok(b) }).await.map_err(|e| e.to_string())?.map_err(|e| format!("영상 파일을 읽지 못했습니다: {e}"))?;
            q.header("Content-Type", mime).header("Content-Range", format!("bytes {at}-{}/{size}", at + n - 1)).body(part)
        };
        // 보내다가 멈추라고 하면 답을 기다리지 않는다.
        let r = tokio::select! { r = send(q) => r, _ = async { while !c.tube.stop.load(Relaxed) { tokio::time::sleep(Duration::from_millis(100)).await; } } => continue };
        match r {
            Ok(r) if r.code.is_success() => break r.json()?,
            Ok(r) if r.code.as_u16() == 308 => {
                // 어디까지 받았는지는 그쪽이 말한 것을 믿는다.
                let next = r.head.get("range").and_then(|v| v.to_str().ok()).and_then(|v| v.rsplit('-').next()?.parse::<u64>().ok()).map_or(0, |e| e + 1);
                if next > at { tries = 0; } else if !ask { tries += 1; }
                if next >= size || tries > RESTS.len() { return Err("유튜브가 파일을 받지 않습니다. 잠시 뒤에 다시 해 주세요".into()); }
                (at, ask) = (next, false);
                let p = at as f64 / size as f64;
                note(c, |s| { s.progress = Some(p); s.note = format!("올리는 중… {:.0}%", p * 100.0); });
            }
            Ok(r) if r.code == StatusCode::NOT_FOUND || r.code == StatusCode::GONE => return Err("올리는 자리가 닫혔습니다. 처음부터 다시 올려 주세요".into()),
            Ok(r) if r.code == StatusCode::UNAUTHORIZED && tries < 2 => { *lock(&c.tube.token) = None; tries += 1; ask = true; }
            Ok(r) if !r.code.is_server_error() && r.code.as_u16() != 429 => return Err(why(r.code, &r.body)),
            r => {
                let Some(ms) = RESTS.get(tries) else { return Err(match r { Err(e) => e, Ok(r) => why(r.code, &r.body) }) };
                note(c, |s| s.note = "연결이 끊겨 이어서 올릴 준비를 하는 중…".into());
                rest(c, *ms).await?;
                (tries, ask) = (tries + 1, true);   // 어디까지 갔는지 물어보고 잇는다. 다 올라갔는데 답만 잃었을 수도 있다
            }
        }
    };
    let id = made["id"].as_str().filter(|i| !i.is_empty() && i.len() < 40 && i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).ok_or("올렸지만 영상의 주소를 받지 못했습니다. 유튜브 스튜디오에서 확인해 주세요")?;
    let mut more = String::new();
    if made["status"]["privacyStatus"].as_str().is_some_and(|p| p != u.privacy) { more += ". 유튜브가 공개 범위를 바꿔 두었으니 스튜디오에서 확인해 주세요"; }
    if let Some(f) = &u.cover {
        note(c, |s| s.note = "표지를 올리는 중…".into());
        let r = async { let d = std::fs::read(f).map_err(|e| e.to_string())?; send(web.post(format!("{api}/upload/youtube/v3/thumbnails/set?videoId={id}&uploadType=media")).bearer_auth(token(c).await?).header("Content-Type", if d.starts_with(b"\x89PNG") { "image/png" } else { "image/jpeg" }).body(d)).await?.good() }.await;
        if let Err(e) = r { more += &format!(". 표지는 넣지 못했습니다({e}). 채널 인증이 필요할 수 있습니다"); }
    }
    Ok((format!("https://youtu.be/{id}"), more))
}
