//! 디스코드 봇. 웹소켓(Gateway)으로 말을 받고, 보내는 것은 보통 요청(REST)으로 한다. 공개 주소가 필요 없다.
//! https://docs.discord.com/developers/events/gateway
use crate::*;
use futures_util::{SinkExt, StreamExt};
use reqwest::Method;
use std::time::Instant;
use tokio_tungstenite::{tungstenite::{handshake::{client::generate_key, derive_accept_key}, protocol::Role, Message}, WebSocketStream};

/// 봇과 둘이 나누는 말(DIRECT_MESSAGES)만 받는다. 이것만 쓰면 개발자 페이지에서 따로 켜야 하는 권한이 없다.
const INTENTS: u64 = 1 << 12;

/// 디스코드가 정한 모양: DiscordBot (주소, 버전)
pub fn agent() -> String { format!("DiscordBot ({}, {})", env!("CARGO_PKG_REPOSITORY"), env!("CARGO_PKG_VERSION")) }

async fn call(b: &Bot, method: Method, path: &str, body: Option<(String, Vec<u8>)>, secs: u64) -> Result<Value, Fail> {
    let (kind, body) = body.unwrap_or(("application/json".into(), vec![]));
    let r = b.http.request(method, format!("{}{path}", b.api)).header("Authorization", format!("Bot {}", b.token)).header("Content-Type", kind).body(body).timeout(Duration::from_secs(secs)).send().await.map_err(net)?;
    let status = r.status();
    let v: Value = serde_json::from_slice(&r.bytes().await.map_err(net)?).unwrap_or_default();
    if status.is_success() { return Ok(v); }
    let code = v["code"].as_i64().unwrap_or(0);
    Err(Fail {
        dead: status == 401, big: status == 413 || matches!(code, 40005 | 50045), more: retry(status.as_u16(), v["retry_after"].as_f64()),
        text: match (status.as_u16(), code) {
            (401, _) => "토큰이 올바르지 않거나 새것으로 바뀌었습니다. 개발자 페이지의 Bot 메뉴에서 토큰을 다시 받아 주세요".into(),
            (_, 50007 | 50278) => "봇이 메시지를 보낼 수 없습니다. 봇이 들어 있는 서버에 함께 있는지, 봇을 차단하지 않았는지 확인해 주세요".into(),
            (s, _) => format!("디스코드 오류 {s}: {}", text(&v["message"])),
        },
    })
}
async fn post(b: &Bot, method: Method, path: &str, v: Value) -> Result<Value, Fail> { call(b, method, path, Some(("application/json".into(), v.to_string().into_bytes())), 30).await }

/// 이어 가던 연결. 끊겨도 이것으로 이으면 그 사이의 말을 빠뜨리지 않는다.
struct Keep { url: String, session: String, name: String, link: String, /// 끊긴 때
    gone: Option<Instant> }
enum End { /// 다시 해도 소용없다
    Dead(String), /// 다시 잇는다(글이 비어 있으면 알리지 않는다)
    Again(String) }
impl From<Fail> for End { fn from(f: Fail) -> End { if f.dead { End::Dead(f.text) } else { End::Again(f.text) } } }

pub async fn listen(b: &Bot, on: On<'_>) -> String {
    let (mut keep, mut seq, mut pause, mut fresh) = (None::<Keep>, None, 1u64, false);
    loop {
        let began = Instant::now();
        match stay(b, &mut keep, &mut seq, &mut fresh, on).await {
            Err(End::Dead(why)) => return why,
            Err(End::Again(why)) => { if !why.is_empty() { on(Event::Trouble(why)); } }
            Ok(()) => {}
        }
        // 인터넷이 잠깐 끊긴 것이면 이어 갈 수 있게 남겨 두고, 디스코드가 이미 잊었을 만큼 오래되면 버린다.
        if keep.as_mut().is_some_and(|k| k.gone.get_or_insert_with(Instant::now).elapsed().as_secs() > 600) { keep = None; }
        if keep.is_none() { seq = None; }   // 번호는 그 연결의 것이다
        // 하루에 새로 이을 수 있는 횟수(1000번)를 넘지 않게, 자꾸 끊기면 천천히 다시 한다. 이어 가는 것은 세지 않고 빠를수록 좋다.
        if began.elapsed().as_secs() > 60 { pause = 1; }
        tokio::time::sleep(Duration::from_secs_f64(pause as f64 + luck())).await;
        pause = (pause * 2).min(if keep.is_some() { 15 } else { 120 });
    }
}
/// 0~1의 아무 수. 여러 앱이 한꺼번에 몰리지 않게 쓴다.
fn luck() -> f64 { (uuid::Uuid::new_v4().as_u128() % 1000) as f64 / 1000.0 }

type Socket = WebSocketStream<reqwest::Upgraded>;
/// 웹소켓을 연다. 보통 요청으로 시작해 바꾸므로, 보안 연결과 프록시 설정을 다른 요청과 똑같이 쓴다.
async fn open(b: &Bot, url: &str) -> Result<Socket, Fail> {
    let bad = |t: &str, more| Fail { text: t.into(), more, ..Default::default() };
    // 이 주소로 열쇠를 보내므로, 암호화되지 않은 곳으로는 잇지 않는다.
    let to = if let Some(r) = url.strip_prefix("wss://") { format!("https://{r}") } else if let Some(r) = url.strip_prefix("ws://").filter(|_| b.api.starts_with("http://127.0.0.1")) { format!("http://{r}") } else { return Err(bad("디스코드가 준 주소가 올바르지 않습니다", More::No)) };
    let key = generate_key();
    let q = b.http.get(format!("{}/?v=10&encoding=json", to.trim_end_matches('/'))).header("Connection", "Upgrade").header("Upgrade", "websocket").header("Sec-WebSocket-Version", "13").header("Sec-WebSocket-Key", &key).send();
    let r = tokio::time::timeout(Duration::from_secs(30), q).await.map_err(|_| bad("답이 너무 늦습니다", More::Lost))?.map_err(net)?;
    if r.status() != 101 || r.headers().get("sec-websocket-accept").is_none_or(|v| v != derive_accept_key(key.as_bytes()).as_str()) { return Err(bad("디스코드와 이어지지 않았습니다", if r.status() == 429 { More::Later(0.0) } else { retry(r.status().as_u16(), None) })); }
    Ok(WebSocketStream::from_raw_socket(r.upgrade().await.map_err(net)?, Role::Client, None).await)
}

/// fresh: 앞에서 한 번이라도 이어졌는지. 그 뒤에 새로 시작하면 그 사이의 말은 받지 못한 것이다.
async fn stay(b: &Bot, keep: &mut Option<Keep>, seq: &mut Option<u64>, fresh: &mut bool, on: On<'_>) -> Result<(), End> {
    let lost = || End::Again("디스코드와 연결이 끊겨 다시 잇는 중입니다".into());
    let url = match keep {
        Some(k) => k.url.clone(),
        None => {
            let v = call(b, Method::GET, "/gateway/bot", None, 30).await?;
            if v["session_start_limit"]["remaining"] == 0 {
                let ms = v["session_start_limit"]["reset_after"].as_u64().unwrap_or(3_600_000);
                on(Event::Trouble("오늘 디스코드에 너무 여러 번 이었습니다. 잠시 뒤에 저절로 다시 잇습니다".into()));
                tokio::time::sleep(Duration::from_millis(ms)).await;
                return Ok(());
            }
            text(&v["url"])
        }
    };
    // 디스코드가 거절했을 때만 새로 시작한다. 인터넷이 끊겨 못 이은 것이면 하던 연결을 이어 가야 그 사이의 말이 온다.
    let mut ws = match open(b, &url).await { Ok(w) => w, Err(f) => { if f.more == More::No { *keep = None; } return Err(f.into()); } };
    let first = tokio::time::timeout(Duration::from_secs(30), ws.next()).await.ok().flatten().and_then(|m| m.ok()).ok_or_else(lost)?;
    let hello: Value = serde_json::from_str(first.to_text().unwrap_or("")).unwrap_or_default();
    let every = Duration::from_millis(hello["d"]["heartbeat_interval"].as_u64().ok_or_else(lost)?.max(100));
    let me = match keep {
        Some(k) => json!({ "op": 6, "d": { "token": b.token, "session_id": k.session, "seq": seq } }),
        None => json!({ "op": 2, "d": { "token": b.token, "intents": INTENTS, "properties": { "os": std::env::consts::OS, "browser": "duocut", "device": "duocut" } } }),
    };
    let put = |v: Value| Message::Text(v.to_string().into());
    ws.send(put(me)).await.map_err(|_| lost())?;
    let mut beat = tokio::time::interval_at(tokio::time::Instant::now() + every.mul_f64(luck()), every);
    let mut heard = true;
    loop {
        let m = tokio::select! {
            _ = beat.tick() => {
                // 지난번 박자에 답이 없었으면 죽은 연결이다.
                if !std::mem::take(&mut heard) { return Err(lost()); }
                ws.send(put(json!({ "op": 1, "d": seq }))).await.map_err(|_| lost())?;
                continue;
            }
            m = ws.next() => m,
        };
        let t = match m {
            Some(Ok(Message::Text(t))) => t,
            Some(Ok(Message::Close(f))) => return Err(closed(f.map_or(0, |f| u16::from(f.code)), keep)),
            Some(Ok(_)) => continue,
            _ => return Err(lost()),
        };
        let Ok(v) = serde_json::from_str::<Value>(t.as_str()) else { continue };
        if let Some(n) = v["s"].as_u64() { *seq = Some(n); }
        match v["op"].as_u64() {
            Some(11) => heard = true,
            Some(1) => ws.send(put(json!({ "op": 1, "d": seq }))).await.map_err(|_| lost())?,
            Some(7) => return Ok(()),
            Some(9) => { if v["d"] != true { *keep = None; } return Ok(()); }
            Some(0) => match v["t"].as_str().unwrap_or("") {
                "READY" => {
                    let (d, app) = (&v["d"], text(&v["d"]["application"]["id"]));
                    let k = Keep { url: text(&d["resume_gateway_url"]), session: text(&d["session_id"]), name: text(&d["user"]["username"]), link: format!("https://discord.com/oauth2/authorize?client_id={app}&scope=bot&permissions=0"), gone: None };
                    on(Event::Online { name: k.name.clone(), link: k.link.clone(), fresh: std::mem::replace(fresh, true) });
                    *keep = Some(k);
                }
                "RESUMED" => if let Some(k) = keep { k.gone = None; on(Event::Online { name: k.name.clone(), link: k.link.clone(), fresh: false }); },
                "MESSAGE_CREATE" => if let Some(e) = said(&v["d"]) { on(e); },
                "INTERACTION_CREATE" => {
                    // 3초 안에 받았다고 답해야 한다. 글은 앱이 나중에 바꾼다.
                    let (b, path) = (b.clone(), format!("/interactions/{}/{}/callback", text(&v["d"]["id"]), text(&v["d"]["token"])));
                    if v["d"]["type"] == 3 { tokio::spawn(async move { let _ = post(&b, Method::POST, &path, json!({ "type": 6 })).await; }); }
                    if let Some(e) = pressed(&v["d"]) { on(e); }
                }
                _ => {}
            },
            _ => {}
        }
    }
}
/// 끊긴 까닭. 다시 이어도 되는지는 디스코드의 표를 따른다.
fn closed(code: u16, keep: &mut Option<Keep>) -> End {
    match code {
        4004 => End::Dead("토큰이 올바르지 않거나 새것으로 바뀌었습니다. 개발자 페이지의 Bot 메뉴에서 토큰을 다시 받아 주세요".into()),
        4010..=4014 => End::Dead(format!("디스코드가 연결을 받아 주지 않았습니다 ({code})")),
        _ => { if matches!(code, 4003 | 4007 | 4009) { *keep = None; } End::Again("디스코드와 연결이 끊겨 다시 잇는 중입니다".into()) }
    }
}

fn who(chat: &Value, u: &Value) -> Option<Who> { Some(Who { chat: chat.as_str()?.into(), user: u["id"].as_str()?.into(), name: u["global_name"].as_str().or(u["username"].as_str()).unwrap_or("").into() }) }
fn said(d: &Value) -> Option<Event> {
    // 서버의 방에서 온 말, 봇이 한 말, "누가 들어왔습니다" 같은 알림은 듣지 않는다.
    if !d["guild_id"].is_null() || d["author"]["bot"] == true || !matches!(d["type"].as_u64(), None | Some(0 | 19)) { return None; }
    let who = who(&d["channel_id"], &d["author"])?;
    let quoted = d["message_reference"]["type"] == 1;
    let m = if quoted { &d["message_snapshots"][0]["message"] } else { d };
    let files = m["attachments"].as_array().into_iter().flatten().filter_map(|a| Some(File { name: text(&a["filename"]), mime: text(&a["content_type"]), size: a["size"].as_u64().unwrap_or(0), at: a["url"].as_str()?.into() })).collect();
    Some(Event::Say { who, text: text(&m["content"]), files, quoted, late: false, album: None })
}
fn pressed(d: &Value) -> Option<Event> {
    if d["type"] != 3 || !d["guild_id"].is_null() { return None; }
    Some(Event::Press { who: who(&d["channel_id"], &d["user"])?, message: text(&d["message"]["id"]), data: d["data"]["custom_id"].as_str()?.into() })
}

pub async fn say(b: &Bot, chat: &str, t: &str, buttons: &[(&str, &str)]) -> Result<String, Fail> {
    // 글 속의 @everyone 같은 것이 사람을 부르지 않게 한다. flags 4: 주소 미리보기를 펼치지 않는다.
    let mut q = json!({ "content": if t.is_empty() { "…" } else { t }, "allowed_mentions": { "parse": [] }, "flags": 4 });
    if !buttons.is_empty() { q["components"] = json!([{ "type": 1, "components": buttons.iter().enumerate().map(|(i, x)| json!({ "type": 2, "style": if i == 0 { 1 } else { 2 }, "label": x.0, "custom_id": x.1 })).collect::<Vec<_>>() }]); }
    Ok(text(&post(b, Method::POST, &format!("/channels/{chat}/messages"), q).await?["id"]))
}
pub async fn edit(b: &Bot, chat: &str, message: &str, t: &str) -> Result<(), Fail> {
    post(b, Method::PATCH, &format!("/channels/{chat}/messages/{message}"), json!({ "content": t, "components": [], "allowed_mentions": { "parse": [] } })).await.map(|_| ())
}
pub async fn typing(b: &Bot, chat: &str) { let _ = call(b, Method::POST, &format!("/channels/{chat}/typing"), Some(("application/json".into(), b"{}".to_vec())), 10).await; }
pub async fn send(b: &Bot, chat: &str, name: &str, data: &[u8], caption: &str) -> Result<(), Fail> {
    let q = json!({ "content": caption, "allowed_mentions": { "parse": [] }, "attachments": [{ "id": 0, "filename": name }] });
    call(b, Method::POST, &format!("/channels/{chat}/messages"), Some(form(&[("payload_json", q.to_string())], "files[0]", name, data)), 1200).await.map(|_| ())
}
/// 올린 파일은 디스코드의 파일 서버에 있다. 다른 곳의 주소는 받지 않는다.
pub fn address(b: &Bot, f: &File) -> Res<String> {
    let u = reqwest::Url::parse(&f.at).map_err(|_| "파일 주소가 올바르지 않습니다")?;
    let ours = u.scheme() == "https" && ["cdn.discordapp.com", "media.discordapp.net"].contains(&u.host_str().unwrap_or(""));
    if ours || (b.api.starts_with("http://127.0.0.1") && f.at.starts_with(&b.api)) { Ok(f.at.clone()) } else { Err("파일 주소가 올바르지 않습니다".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{extract::Request, http::StatusCode, response::IntoResponse, Router};
    use std::sync::{Arc, Mutex};
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::accept_async;

    type Calls = Arc<Mutex<Vec<(String, String, String)>>>;
    /// 가짜 디스코드의 보통 요청 쪽. 부른 것(방법+주소, 열쇠, 내용)을 적어 둔다.
    async fn server(answer: impl Fn(&str, usize) -> (u16, Value) + Clone + Send + Sync + 'static) -> (String, Calls) {
        let calls: Calls = Default::default();
        let c = calls.clone();
        let app = Router::new().fallback(move |r: Request| {
            let (c, answer) = (c.clone(), answer.clone());
            async move {
                let what = format!("{} {}", r.method(), r.uri().path());
                let key = { let head = |k: &str| r.headers().get(k).map(|v| v.to_str().unwrap().to_string()).unwrap_or_default(); format!("{} | {}", head("authorization"), head("user-agent")) };
                let body = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
                let n = { let mut l = c.lock().unwrap(); let n = l.iter().filter(|x: &&(String, String, String)| x.0 == what).count(); l.push((what.clone(), key, String::from_utf8_lossy(&body).into())); n };
                let (code, v) = answer(&what, n);
                (StatusCode::from_u16(code).unwrap(), v.to_string()).into_response()
            }
        });
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        (at, calls)
    }
    type Line = WebSocketStream<TcpStream>;
    async fn tell(w: &mut Line, v: Value) { w.send(Message::Text(v.to_string().into())).await.unwrap() }
    async fn hear(w: &mut Line) -> Value { loop { if let Message::Text(t) = w.next().await.unwrap().unwrap() { return serde_json::from_str(t.as_str()).unwrap(); } } }
    fn ready(me: &str) -> Value { json!({ "op": 0, "s": 1, "t": "READY", "d": { "session_id": "ses", "resume_gateway_url": me, "user": { "id": "1", "username": "cut-bot" }, "application": { "id": "99" } } }) }

    #[tokio::test]
    async fn 말과_단추를_받고_끊기면_이어_간다() {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let ws = format!("ws://{}", l.local_addr().unwrap());
        let w2 = ws.clone();
        let (at, calls) = server(move |_, _| (200, json!({ "url": w2, "session_start_limit": { "remaining": 5 } }))).await;
        let seen = Arc::new(Mutex::new(vec![]));
        let (s2, me) = (seen.clone(), ws.clone());
        let host = tokio::spawn(async move {
            let next = || async { accept_async(l.accept().await.unwrap().0).await.unwrap() };
            // 첫 연결: 박자를 듣고, 말을 몇 가지 보낸 뒤 "다시 이어라"
            let mut w = next().await;
            tell(&mut w, json!({ "op": 10, "d": { "heartbeat_interval": 150 } })).await;
            let id = hear(&mut w).await;
            s2.lock().unwrap().push(id);
            tell(&mut w, ready(&me)).await;
            let user = json!({ "id": "7", "username": "ga", "global_name": "가" });
            let say = |s: u64, d: Value| json!({ "op": 0, "s": s, "t": "MESSAGE_CREATE", "d": d });
            tell(&mut w, say(2, json!({ "id": "a", "type": 0, "channel_id": "c", "guild_id": "g", "author": user, "content": "서버에서" }))).await;
            tell(&mut w, say(3, json!({ "id": "b", "type": 0, "channel_id": "c", "author": { "id": "1", "bot": true }, "content": "내가 한 말" }))).await;
            tell(&mut w, say(4, json!({ "id": "c", "type": 0, "channel_id": "c", "author": user, "content": "잘라 줘", "attachments": [{ "id": "1", "filename": "a.mp4", "size": 9, "url": "https://cdn.discordapp.com/a.mp4", "content_type": "video/mp4" }] }))).await;
            for _ in 0..3 { let b = hear(&mut w).await; assert_eq!(b["op"], 1); tell(&mut w, json!({ "op": 11 })).await; }
            tell(&mut w, json!({ "op": 7, "d": null })).await;
            // 둘째 연결: 이어 가기
            let mut w = next().await;
            tell(&mut w, json!({ "op": 10, "d": { "heartbeat_interval": 60000 } })).await;
            let r = hear(&mut w).await;
            s2.lock().unwrap().push(r);
            tell(&mut w, json!({ "op": 0, "s": 5, "t": "RESUMED", "d": {} })).await;
            tell(&mut w, json!({ "op": 0, "s": 6, "t": "INTERACTION_CREATE", "d": { "id": "i", "token": "tok", "type": 3, "channel_id": "c", "user": user, "message": { "id": "m1" }, "data": { "custom_id": "yes:1", "component_type": 2 } } })).await;
            // 이어 갈 수 없다: 새로 시작해야 한다
            tokio::time::sleep(Duration::from_millis(200)).await;
            tell(&mut w, json!({ "op": 9, "d": false })).await;
            let mut w = next().await;
            tell(&mut w, json!({ "op": 10, "d": { "heartbeat_interval": 60000 } })).await;
            let r = hear(&mut w).await;
            s2.lock().unwrap().push(r);
            tell(&mut w, ready(&me)).await;
            // 열쇠가 바뀌었다
            w.close(Some(tokio_tungstenite::tungstenite::protocol::CloseFrame { code: 4004.into(), reason: "".into() })).await.unwrap();
        });
        let b = Bot::at(Kind::Discord, "aa.bb.cc", &at).unwrap();
        let got = Mutex::new(vec![]);
        let on = |e: Event| got.lock().unwrap().push(e);
        let why = tokio::time::timeout(Duration::from_secs(15), b.listen(&on)).await.unwrap();
        host.await.unwrap();
        assert!(why.contains("토큰이 올바르지 않"), "{why}");
        let who = Who { chat: "c".into(), user: "7".into(), name: "가".into() };
        let online = |fresh| Event::Online { name: "cut-bot".into(), link: "https://discord.com/oauth2/authorize?client_id=99&scope=bot&permissions=0".into(), fresh };
        let got = got.lock().unwrap().clone();
        assert_eq!(got, [online(false),
            Event::Say { who: who.clone(), text: "잘라 줘".into(), files: vec![File { name: "a.mp4".into(), mime: "video/mp4".into(), size: 9, at: "https://cdn.discordapp.com/a.mp4".into() }], quoted: false, late: false, album: None },
            online(false), Event::Press { who, message: "m1".into(), data: "yes:1".into() }, online(true)], "새로 시작했으면 그 사이의 말을 놓쳤을 수 있다고 알린다");
        let seen = seen.lock().unwrap();
        assert_eq!((&seen[0]["op"], &seen[0]["d"]["intents"], &seen[0]["d"]["token"]), (&json!(2), &json!(4096), &json!("aa.bb.cc")));
        assert_eq!(seen[1], json!({ "op": 6, "d": { "token": "aa.bb.cc", "session_id": "ses", "seq": 4 } }));
        assert_eq!(seen[2]["op"], 2);
        let calls = calls.lock().unwrap();
        assert!(calls[0].0 == "GET /gateway/bot" && calls[0].1.starts_with("Bot aa.bb.cc | DiscordBot (https://"), "{:?}", calls[0]);
        assert!(calls.iter().any(|c| c.0 == "POST /interactions/i/tok/callback" && c.2 == r#"{"type":6}"#));
    }

    #[tokio::test]
    async fn 인터넷이_끊겨도_하던_연결을_이어_간다() {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (at, ws) = (l.local_addr().unwrap(), format!("ws://{}", l.local_addr().unwrap()));
        let w2 = ws.clone();
        let (api, calls) = server(move |_, _| (200, json!({ "url": w2 }))).await;
        let host = tokio::spawn(async move {
            let next = async |l: &TcpListener| { let mut w = accept_async(l.accept().await.unwrap().0).await.unwrap(); tell(&mut w, json!({ "op": 10, "d": { "heartbeat_interval": 60000 } })).await; let me = hear(&mut w).await; (w, me["op"].clone(), me["d"]["seq"].clone()) };
            let (mut w, first, _) = next(&l).await;
            tell(&mut w, ready(&ws)).await;
            tokio::time::sleep(Duration::from_millis(100)).await;
            // 서버가 자리를 비우며 끊었다(1001). 이어 가면 된다.
            w.close(Some(tokio_tungstenite::tungstenite::protocol::CloseFrame { code: 1001.into(), reason: "".into() })).await.unwrap();
            let (mut w, second, seq) = next(&l).await;
            tell(&mut w, json!({ "op": 0, "s": 2, "t": "RESUMED", "d": {} })).await;
            tokio::time::sleep(Duration::from_millis(100)).await;
            // 인터넷이 끊겼다. 다시 잇는 것도 한 번은 실패한다.
            drop((w, l));
            // 윈도우는 닫힌 자리에 잇는 것을 2초쯤 되풀이해 본 뒤에야 실패로 친다. 그 사이에 다시 열면 실패가 한 번도 나지 않는다.
            tokio::time::sleep(Duration::from_millis(if cfg!(windows) { 6000 } else { 3500 })).await;
            let (_w, third, last) = next(&TcpListener::bind(at).await.unwrap()).await;
            [first, second, seq, third, last]
        });
        let b = Bot::at(Kind::Discord, "aa.bb.cc", &api).unwrap();
        let got = Mutex::new(vec![]);
        let on = |e: Event| got.lock().unwrap().push(e);
        let seen = tokio::select! { _ = b.listen(&on) => panic!("끝나면 안 된다"), r = tokio::time::timeout(Duration::from_secs(30), host) => r.unwrap().unwrap() };
        assert_eq!(seen, [json!(2), json!(6), json!(1), json!(6), json!(2)], "새로 시작(2)하지 않고 이어 간다(6)");
        assert_eq!(calls.lock().unwrap().len(), 1, "새로 시작할 때만 주소를 묻는다");
        assert!(got.lock().unwrap().iter().any(|e| matches!(e, Event::Trouble(t) if t.contains("인터넷"))), "{got:?}");
    }

    #[tokio::test]
    async fn 답이_없는_연결은_버린다() {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let ws = format!("ws://{}", l.local_addr().unwrap());
        let w2 = ws.clone();
        let (at, _) = server(move |_, _| (200, json!({ "url": w2 }))).await;
        let host = tokio::spawn(async move {
            let mut w = accept_async(l.accept().await.unwrap().0).await.unwrap();
            tell(&mut w, json!({ "op": 10, "d": { "heartbeat_interval": 100 } })).await;
            hear(&mut w).await;
            tell(&mut w, ready(&ws)).await;
            // 박자에 답하지 않는다. 새 연결이 와야 한다.
            let mut w2 = accept_async(l.accept().await.unwrap().0).await.unwrap();
            tell(&mut w2, json!({ "op": 10, "d": { "heartbeat_interval": 60000 } })).await;
            hear(&mut w2).await["op"].clone()
        });
        let b = Bot::at(Kind::Discord, "aa.bb.cc", &at).unwrap();
        let on = |_: Event| {};
        let op = tokio::select! { _ = b.listen(&on) => panic!("끝나면 안 된다"), r = tokio::time::timeout(Duration::from_secs(8), host) => r.unwrap().unwrap() };
        assert_eq!(op, 6, "이어 가기로 다시 잇는다");
    }

    #[tokio::test]
    async fn 글과_파일을_보낸다() {
        let (at, calls) = server(|what, n| match (what, n) {
            ("POST /channels/c/messages", 0) => (429, json!({ "message": "slow", "retry_after": 0.01, "global": false })),
            ("POST /channels/c/messages", 2) => (413, json!({ "message": "Request entity too large", "code": 40005 })),
            ("POST /channels/x/messages", _) => (403, json!({ "message": "Cannot send messages to this user", "code": 50007 })),
            _ => (200, json!({ "id": "m9" })),
        }).await;
        let b = Bot::at(Kind::Discord, "aa.bb.cc", &at).unwrap();
        assert_eq!(b.say("c", "@everyone 됩니까", &[("예", "y"), ("아니요", "n")]).await.unwrap(), "m9");
        b.edit("c", "m9", "허락했습니다").await.unwrap();
        b.typing("c").await;
        let dir = std::env::temp_dir().join(format!("duocut-msg-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("장면.jpg");
        std::fs::write(&f, b"jpeg").unwrap();
        assert!(b.send("c", &f, "장면", Show::Picture).await.unwrap_err().big);
        b.send("c", &f, "장면", Show::Picture).await.unwrap();
        assert!(b.say("x", "안녕", &[]).await.unwrap_err().text.contains("함께 있는지"));
        let file = |at: &str| File { name: "a".into(), mime: "".into(), size: 1, at: at.into() };
        b.fetch(&file(&format!("{at}/files/a")), &dir.join("got")).await.unwrap();
        for bad in ["https://evil.example/a", "http://cdn.discordapp.com/a", "file:///etc/hosts", "https://cdn.discordapp.com.evil.example/a"] { assert!(b.fetch(&file(bad), &dir.join("no")).await.is_err(), "{bad}"); }
        let _ = std::fs::remove_dir_all(dir);
        let calls = calls.lock().unwrap();
        let first: Value = serde_json::from_str(&calls[1].2).unwrap();
        assert_eq!((&first["allowed_mentions"]["parse"], &first["components"][0]["components"][1]["custom_id"]), (&json!([]), &json!("n")));
        assert!(calls.iter().any(|c| c.0 == "PATCH /channels/c/messages/m9" && c.2.contains(r#""components":[]"#)));
        assert!(calls.iter().any(|c| c.0 == "POST /channels/c/typing"));
        assert!(calls.iter().any(|c| c.2.contains("name=\"files[0]\"; filename=\"장면.jpg\"\r\nContent-Type: image/jpeg\r\n\r\njpeg\r\n") && c.2.contains("name=\"payload_json\"")));
        assert!(calls.iter().filter(|c| c.0.starts_with("GET /files")).all(|c| c.1.starts_with(" |")), "파일 서버에는 열쇠를 보내지 않는다");
    }
}
