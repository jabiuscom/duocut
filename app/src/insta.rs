//! 인스타그램에 릴스를 올린다. 지키는 것은 youtube.rs와 같다: 열쇠는 보관함에만, 메타의 주소로만, 사람이 누를 때만.
//! 이 컴퓨터의 파일을 바로 올리는 길(upload_type=resumable)은 페이스북 로그인 쪽에만 있다. 그래서 페이지와 이어진 프로페셔널 계정이 필요하다.
//! https://developers.facebook.com/docs/instagram-platform/content-publishing/resumable-uploads
//! 앱은 사용자가 자기 메타 앱을 만들어 쓴다. 나눠 주는 키는 없다.
use crate::{state::*, youtube::{form, send, stamp, Answer, Sending}};
use axum::body::Bytes;
use duocut_ai::vault;
use http_body::{Body, Frame, SizeHint};
use reqwest::{Method, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{io::{Read, Seek}, path::{Path, PathBuf}, pin::Pin, sync::{atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}, Arc, Mutex}, task::{Context, Poll}, time::{Duration, Instant, SystemTime}};

const MOST: u64 = 300_000_000;
/// 처리가 끝났는지 묻는 사이(초). 1분에 한 번쯤이 권장이라, 짧은 영상을 위해 처음 몇 번만 빨리 묻는다.
const LOOKS: [u64; 16] = [10, 20, 30, 60, 60, 60, 60, 60, 60, 60, 60, 60, 60, 60, 60, 60];
const RESTS: [u64; 6] = [1, 2, 5, 10, 20, 40];

#[derive(Clone)]
pub struct Hosts { pub api: String, /// 시험에서 기다리는 시간을 나눌 수
    pub rest: u64 }
impl Default for Hosts { fn default() -> Self { Hosts { api: "https://graph.facebook.com/v27.0".into(), rest: 1 } } }
/// 파일(instagram.json)에 남기는 것. 열쇠는 없다.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved { app: String, user: String, id: String, name: String }
#[derive(Default)]
pub struct Insta { file: PathBuf, saved: Mutex<Saved>, sending: Mutex<Option<Sending>>, stop: AtomicBool, pub hosts: Mutex<Hosts> }
impl Insta {
    pub fn load(data: &Path) -> Insta {
        let file = data.join("instagram.json");
        let saved = std::fs::read(&file).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        Insta { file, saved: Mutex::new(saved), ..Default::default() }
    }
    fn keep(&self, s: Saved) -> Res<()> {
        let half = self.file.with_extension("tmp");
        std::fs::write(&half, json!(s).to_string()).and_then(|_| std::fs::rename(&half, &self.file)).map_err(|e| format!("설정을 저장하지 못했습니다: {e}"))?;
        *lock(&self.saved) = s;
        Ok(())
    }
    pub fn sending(&self) -> bool { lock(&self.sending).as_ref().is_some_and(|s| s.progress.is_some()) }
}
pub fn view(c: &Core) -> Value { json!({ "name": lock(&c.insta.saved).name, "sending": *lock(&c.insta.sending) }) }
fn tell(c: &Core) { (c.emit)("instagram", view(c)); }
fn note(c: &Core, f: impl FnOnce(&mut Sending)) { if let Some(s) = lock(&c.insta.sending).as_mut() { f(s); } tell(c); }
fn api(c: &Core) -> String { lock(&c.insta.hosts).api.clone() }
fn wait(c: &Core, sec: u64) -> Duration { Duration::from_millis(sec * 1000 / lock(&c.insta.hosts).rest.max(1)) }

/// 메타가 준 오류를 사람이 할 일로 바꾼다. https://developers.facebook.com/docs/graph-api/guides/error-handling
fn good(r: Answer) -> Res<Value> {
    let o: Value = serde_json::from_slice(&r.body).unwrap_or_default();
    if r.code.is_success() && o["error"].is_null() { return if o.is_null() { Err("메타가 알아볼 수 없는 답을 보냈습니다".into()) } else { Ok(o) }; }
    let e = &o["error"];
    let said = e["error_user_msg"].as_str().or(e["message"].as_str()).unwrap_or("").chars().take(300).collect::<String>();
    Err(match e["code"].as_i64().unwrap_or(0) {
        190 | 102 => "인스타그램 연결이 끊겼습니다. 설정에서 다시 연결해 주세요".into(),
        101 => "앱 ID나 앱 시크릿 코드가 맞지 않습니다. 메타 화면에서 다시 복사해 주세요".into(),
        4 | 17 | 32 | 341 | 613 => "인스타그램이 정한 횟수를 넘었습니다. 몇 시간 뒤에 다시 해 주세요".into(),
        3 | 10 | 200..=299 => format!("올리는 권한이 없습니다. 토큰을 만들 때 권한을 모두 골랐는지 보고 다시 연결해 주세요{}", if said.is_empty() { said } else { format!(" ({said})") }),
        _ => format!("인스타그램 오류 {}{}", r.code.as_u16(), if said.is_empty() { said } else { format!(": {said}") }),
    })
}
fn http() -> reqwest::Client { reqwest::Client::builder().connect_timeout(Duration::from_secs(20)).redirect(reqwest::redirect::Policy::none()).build().unwrap() }
async fn get(c: &Core, path: &str, token: &str) -> Res<Value> { good(send(http().get(format!("{}/{path}", api(c))).timeout(Duration::from_secs(60)).bearer_auth(token)).await?) }

/// 그래프 API 탐색기에서 만든 토큰(한두 시간짜리)을 끝나지 않는 페이지 토큰으로 바꿔 둔다.
/// 이어진 계정이 여럿이고 pick이 없으면 이름만 돌려준다. https://developers.facebook.com/docs/facebook-login/guides/access-tokens/get-long-lived
pub async fn connect(c: &Core, app: &str, secret: &str, token: &str, pick: Option<String>) -> Res<Value> {
    let (app, secret, token) = (app.trim(), secret.trim(), token.trim());
    if app.is_empty() || app.len() > 30 || !app.chars().all(|c| c.is_ascii_digit()) { return Err("앱 ID는 숫자로만 되어 있습니다".into()); }
    if secret.is_empty() || secret.len() > 100 || !secret.chars().all(|c| c.is_ascii_alphanumeric()) { return Err("앱 시크릿 코드를 그대로 복사해 넣어 주세요".into()); }
    if token.len() < 20 || token.len() > 2000 || !token.chars().all(|c| c.is_ascii_graphic()) { return Err("그래프 API 탐색기에서 만든 토큰을 그대로 복사해 넣어 주세요".into()); }
    if c.insta.sending() { return Err("올리는 중에는 바꿀 수 없습니다".into()); }
    let url = Url::parse_with_params(&format!("{}/oauth/access_token", api(c)), &[("grant_type", "fb_exchange_token"), ("client_id", app), ("client_secret", secret), ("fb_exchange_token", token)]).map_err(|e| e.to_string())?;
    let long = good(send(http().get(url).timeout(Duration::from_secs(60))).await?).map_err(|e| if e.contains("끊겼") { "토큰이 만료되었거나 맞지 않습니다. 탐색기에서 새로 만들어 바로 넣어 주세요".into() } else { e })?;
    let long = long["access_token"].as_str().ok_or("메타가 토큰을 주지 않았습니다")?;
    let user = get(c, "me?fields=id", long).await?["id"].as_str().filter(|i| number(i)).ok_or("메타 계정을 읽지 못했습니다")?.to_string();
    let pages = get(c, "me/accounts?fields=id,access_token,instagram_business_account%7Bid,username%7D&limit=100", long).await?;
    let mut l: Vec<(String, String, String)> = pages["data"].as_array().into_iter().flatten().filter_map(|p| { let i = &p["instagram_business_account"]; Some((i["username"].as_str()?.into(), i["id"].as_str().filter(|i| number(i))?.into(), p["access_token"].as_str()?.into())) }).collect();
    if l.is_empty() { return Err("페이스북 페이지에 이어진 인스타그램 프로페셔널 계정을 찾지 못했습니다. 계정을 비즈니스나 크리에이터로 바꾸고 페이지에 연결했는지, 토큰을 만들 때 그 페이지를 골랐는지 봐 주세요".into()); }
    if let Some(n) = &pick { l.retain(|x| x.0 == *n); }
    if l.len() > 1 { return Ok(json!({ "choose": l.iter().map(|x| &x.0).collect::<Vec<_>>() })); }
    let (name, id, page) = l.pop().ok_or("그 계정을 찾지 못했습니다")?;
    vault::set_insta("secret", secret)?;
    vault::set_insta("page", &page)?;
    c.insta.keep(Saved { app: app.into(), user, id, name: name.clone() })?;
    tell(c);
    Ok(json!({ "name": name }))
}
fn number(i: &str) -> bool { !i.is_empty() && i.len() < 40 && i.chars().all(|c| c.is_ascii_digit()) }
fn forget(c: &Core) -> Res<()> { vault::set_insta("page", "")?; vault::set_insta("secret", "")?; c.insta.keep(Saved::default())?; tell(c); Ok(()) }
/// 메타에 준 권한을 거두고, 이 컴퓨터의 열쇠와 계정 이름을 지운다. https://developers.facebook.com/docs/facebook-login/guides/permissions/request-revoke
pub async fn disconnect(c: &Core) -> Res<String> {
    if c.insta.sending() { return Err("올리는 중에는 끊을 수 없습니다. 먼저 멈춰 주세요".into()); }
    let s = lock(&c.insta.saved).clone();
    let r = async { good(send(http().request(Method::DELETE, format!("{}/{}/permissions", api(c), s.user)).timeout(Duration::from_secs(30)).bearer_auth(format!("{}|{}", s.app, vault::insta("secret")?))).await?) }.await;
    forget(c)?;
    Ok(if r.is_ok() { "연결을 끊고 이 컴퓨터에 둔 열쇠를 지웠습니다".into() } else { "이 컴퓨터의 열쇠는 지웠습니다. 메타에는 알리지 못했으니, 페이스북 설정의 '비즈니스 통합'에서 만든 앱을 지워 주세요".into() })
}

#[derive(Clone, Debug, Deserialize)]
pub struct Upload { pub path: String, /// 프로필 피드에도 보일지
    pub feed: bool, /// AI로 만든 것이라고 표시할지
    pub ai: bool, /// 표지로 쓸 장면(초)
    #[serde(default)] pub cover: f64 }

/// 올리기를 시작한다. 진행은 instagram 알림으로 간다.
pub fn upload(c: &Arc<Core>, u: Upload) -> Res<()> {
    if lock(&c.insta.saved).name.is_empty() { return Err("인스타그램 계정을 먼저 연결해 주세요".into()); }
    let ext = Path::new(&u.path).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if ext != "mp4" && ext != "mov" { return Err("인스타그램에는 mp4와 mov만 올릴 수 있습니다".into()); }
    let was = stamp(Path::new(&u.path))?;
    if was.0 == 0 { return Err("빈 파일입니다".into()); }
    if was.0 > MOST { return Err("인스타그램에는 300MB까지 올릴 수 있습니다. 내보내기 설정에서 화질을 낮춰 주세요".into()); }
    let text = crate::social::words(c, "reels")?.1;
    let many = |k: char| text.split_whitespace().filter(|w| w.starts_with(k) && w.len() > 1).count();
    if text.chars().count() > 2200 { return Err("설명은 2,200자까지입니다(해시태그 포함)".into()); }
    if many('#') > 30 || many('@') > 20 { return Err("해시태그는 30개, @로 부르는 계정은 20개까지입니다".into()); }
    {
        let mut s = lock(&c.insta.sending);
        if s.as_ref().is_some_and(|s| s.progress.is_some()) { return Err("이미 올리는 중입니다".into()); }
        c.insta.stop.store(false, Relaxed);
        *s = Some(Sending { file: file_name(&u.path), progress: Some(0.0), note: "올릴 준비를 하는 중…".into(), ..Default::default() });
    }
    tell(c);
    let c = c.clone();
    tauri::async_runtime::spawn(async move {
        let r = go(&c, &u, &text, was).await;
        note(&c, |s| { s.progress = None; match r { Ok(link) => { s.note = "올렸습니다".into(); s.link = link; } Err(e) => { s.note = String::new(); s.error = Some(e); } } });
        c.changed();
    });
    Ok(())
}
pub fn stop(c: &Core) { c.insta.stop.store(true, Relaxed); }
pub fn clear(c: &Core) { { let mut s = lock(&c.insta.sending); if s.as_ref().is_some_and(|s| s.progress.is_none()) { *s = None; } } tell(c); }

const STOPPED: &str = "올리기를 멈췄습니다. 인스타그램에는 올라가지 않았습니다";
fn halted(c: &Core) -> Res<()> { if c.insta.stop.load(Relaxed) { Err(STOPPED.into()) } else { Ok(()) } }
async fn rest(c: &Core, sec: u64) -> Res<()> { let end = Instant::now() + wait(c, sec); while Instant::now() < end { halted(c)?; tokio::time::sleep(Duration::from_millis(50)).await; } halted(c) }

/// 파일을 조금씩 읽어 보내면서 어디까지 보냈는지 센다. 통째로 메모리에 올리지 않는다.
struct Film { file: std::fs::File, left: u64, sent: Arc<AtomicU64> }
impl Body for Film {
    type Data = Bytes; type Error = std::io::Error;
    fn poll_frame(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, std::io::Error>>> {
        let me = self.get_mut();
        if me.left == 0 { return Poll::Ready(None); }
        let mut b = vec![0; me.left.min(256 << 10) as usize];
        Poll::Ready(Some(me.file.read_exact(&mut b).map(|_| { me.left -= b.len() as u64; me.sent.fetch_add(b.len() as u64, Relaxed); Frame::data(b.into()) })))
    }
    fn is_end_stream(&self) -> bool { self.left == 0 }
    fn size_hint(&self) -> SizeHint { SizeHint::with_exact(self.left) }
}
/// 영상 정보(moov)가 그림보다 뒤에 있는지. 인스타그램은 앞에 있기를 바란다.
pub fn late(f: &Path) -> bool {
    let Ok(mut f) = std::fs::File::open(f) else { return false };
    let mut at = 0u64;
    for _ in 0..64 {
        let mut h = [0u8; 16];
        if f.seek(std::io::SeekFrom::Start(at)).is_err() || f.read_exact(&mut h).is_err() { return false; }
        match &h[4..8] { b"moov" => return false, b"mdat" => return true, _ => {} }
        let n = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        at += match n { 1 => u64::from_be_bytes(h[8..16].try_into().unwrap()), n if n >= 8 => n, _ => return false };
    }
    false
}
/// 토큰을 다른 곳으로 보내지 않게, 올릴 주소가 메타의 것인지 본다.
fn ours(url: &str, api: &str) -> bool { match (Url::parse(url), Url::parse(api)) { (Ok(u), Ok(a)) => u.scheme() == "https" && u.host_str() == Some("rupload.facebook.com") && a.host_str() == Some("graph.facebook.com") || a.host_str() == Some("127.0.0.1") && u.host_str() == a.host_str() && u.port() == a.port(), _ => false } }

async fn go(c: &Core, u: &Upload, text: &str, was: (u64, Option<SystemTime>)) -> Res<Option<String>> {
    let (id, token, size, path) = (lock(&c.insta.saved).id.clone(), vault::insta("page")?, was.0, PathBuf::from(&u.path));
    let cover = ((u.cover.max(0.0) * 1000.0) as u64).to_string();
    let r = good(send(form(format!("{}/{id}/media", api(c)), &[("media_type", "REELS"), ("upload_type", "resumable"), ("caption", text), ("share_to_feed", if u.feed { "true" } else { "false" }), ("thumb_offset", &cover), ("is_ai_generated", if u.ai { "true" } else { "false" })]).bearer_auth(&token)).await?)
        .inspect_err(|e| if e.contains("끊겼") { let _ = forget(c); })?;
    let made = r["id"].as_str().filter(|i| number(i)).ok_or("인스타그램이 올릴 자리를 주지 않았습니다. 다시 해 주세요")?.to_string();
    let to = r["uri"].as_str().filter(|l| ours(l, &api(c))).ok_or("인스타그램이 올릴 자리를 주지 않았습니다. 다시 해 주세요")?.to_string();
    let (mut at, mut tries) = (0u64, 0usize);
    loop {
        halted(c)?;
        if stamp(&path)? != was { return Err("올리는 사이에 영상 파일이 바뀌어서 멈췄습니다. 다시 올려 주세요".into()); }
        let mut file = std::fs::File::open(&path).map_err(|e| format!("영상 파일을 읽지 못했습니다: {e}"))?;
        file.seek(std::io::SeekFrom::Start(at)).map_err(|e| e.to_string())?;
        let sent = Arc::new(AtomicU64::new(at));
        let q = http().post(&to).header("Authorization", format!("OAuth {token}")).header("offset", at).header("file_size", size).header("Content-Type", "application/octet-stream").body(reqwest::Body::wrap(Film { file, left: size - at, sent: sent.clone() }));
        // 진행을 알리고, 멈추라고 하거나 2분 동안 꼼짝하지 않으면 그만둔다.
        let watch = async {
            let (mut last, mut since) = (at, Instant::now());
            loop {
                tokio::time::sleep(Duration::from_millis(200)).await;
                if c.insta.stop.load(Relaxed) { return; }
                let n = sent.load(Relaxed);
                if n != last { (last, since) = (n, Instant::now()); let p = n as f64 / size as f64; note(c, |s| { s.progress = Some(p * 0.9); s.note = format!("올리는 중… {:.0}%", p * 100.0); }); }
                if since.elapsed() > wait(c, 120) { return; }
            }
        };
        let r = tokio::select! { r = send(q) => r, _ = watch => { halted(c)?; Err("인스타그램이 답하지 않습니다".into()) } };
        let why = match r {
            Ok(r) if r.code.is_success() => { let o: Value = serde_json::from_slice(&r.body).unwrap_or_default(); if o["success"] == true { break; } "인스타그램이 파일을 받지 않았습니다".to_string() }
            Ok(r) if r.code.as_u16() == 401 || r.code.as_u16() == 403 => return Err(good(r).unwrap_err()),
            Ok(r) => good(r).err().unwrap_or_default(),
            Err(e) => e,
        };
        let Some(sec) = RESTS.get(tries) else { return Err(why) };
        note(c, |s| s.note = "연결이 끊겨 이어서 올릴 준비를 하는 중…".into());
        rest(c, *sec).await?;
        tries += 1;
        // 어디까지 받았는지 묻는다. 묻지 못하면 있던 자리에서 다시 보낸다.
        if let Ok(o) = get(c, &format!("{made}?fields=status_code,video_status"), &token).await {
            let p = &o["video_status"]["uploading_phase"];
            let n = p["bytes_transferred"].as_u64().or(p["bytes_transferred"].as_str().and_then(|s| s.parse().ok())).unwrap_or(0).min(size);
            if o["status_code"] == "FINISHED" || p["status"] == "complete" || n == size { break; }
            if n > at { tries = 0; }
            at = n;
        }
    }
    note(c, |s| { s.progress = Some(0.92); s.note = "인스타그램이 영상을 처리하는 중… 몇 분 걸릴 수 있습니다".into(); });
    let mut ready = false;
    for sec in LOOKS {
        rest(c, sec).await?;
        let Ok(o) = get(c, &format!("{made}?fields=status_code,status"), &token).await else { continue };
        match o["status_code"].as_str().unwrap_or("") {
            "FINISHED" => { ready = true; break; }
            "ERROR" | "EXPIRED" => return Err(format!("인스타그램이 이 영상을 받지 않았습니다. 길이(3초~15분)와 모양을 확인해 주세요.{} {}", if late(&path) { " 이 파일은 영상 정보가 뒤에 있습니다. DuoCut 0.5.0 이상에서 다시 내보내 올려 보세요." } else { "" }, o["status"].as_str().unwrap_or("").chars().take(200).collect::<String>())),
            _ => {}
        }
    }
    if !ready { return Err("인스타그램의 처리가 끝나지 않아 게시하지 않았습니다. 나중에 다시 올려 주세요".into()); }
    halted(c)?;
    note(c, |s| { s.progress = Some(0.98); s.note = "게시하는 중…".into(); });
    // 여기부터는 멈추지 않는다. 답을 잃으면 두 번 올리지 않도록 다시 보내지 않고, 올라갔는지만 묻는다.
    let done = match send(form(format!("{}/{id}/media_publish", api(c)), &[("creation_id", &made)]).bearer_auth(&token)).await {
        Ok(r) if !r.code.is_server_error() => good(r)?["id"].as_str().map(String::from),
        _ => {
            tokio::time::sleep(wait(c, 10)).await;
            match get(c, &format!("{made}?fields=status_code"), &token).await {
                Ok(o) if o["status_code"] == "PUBLISHED" => None,
                Ok(_) => return Err("게시하지 못했습니다. 인스타그램에 올라가지 않았는지 보고 다시 해 주세요".into()),
                Err(_) => return Err("게시했는지 확인하지 못했습니다. 두 번 올라가지 않게 인스타그램에서 먼저 확인해 주세요".into()),
            }
        }
    };
    let Some(m) = done.filter(|i| number(i)) else { return Ok(None) };
    Ok(get(c, &format!("{m}?fields=permalink"), &token).await.ok().and_then(|o| o["permalink"].as_str().filter(|l| l.starts_with("https://www.instagram.com/")).map(String::from)))
}
