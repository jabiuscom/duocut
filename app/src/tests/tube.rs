//! 유튜브 연결과 올리기. 진짜 구글에는 가지 않고, 이 컴퓨터 안의 가짜 서버와 주고받는다.
use super::*;
use crate::youtube::{self, Upload};
use axum::{body::Bytes, extract::State, http::{HeaderMap, Method, StatusCode, Uri}, response::{IntoResponse, Response}, Router};
use base64::Engine as _;
use sha2::Digest;
use std::{collections::BTreeMap, sync::Mutex};

/// 가짜 구글이 받은 것과, 어떻게 굴지
#[derive(Default)]
struct Fake { got: Vec<u8>, asked: Vec<String>, about: Value, cover: usize, challenge: String, size: u64, /// 이 번째 조각에서 반만 받고 끊긴 척한다
    drop: Option<usize>, parts: usize, /// 다 받고도 답을 잃은 척한다
    lose: bool, no_scope: bool, no_channel: bool, expired: bool, gone: bool, quota: bool, slow: bool }
type F = Arc<Mutex<Fake>>;

async fn answer_all(State(f): State<F>, m: Method, u: Uri, h: HeaderMap, b: Bytes) -> Response {
    let (path, q) = (u.path().to_string(), u.query().unwrap_or("").to_string());
    let slow = { let mut x = f.lock().unwrap(); x.asked.push(format!("{m} {path}?{q}")); x.slow && m == Method::PUT };
    if slow { tokio::time::sleep(Duration::from_millis(400)).await; }
    let mut f = f.lock().unwrap();
    let form: BTreeMap<String, String> = reqwest::Url::parse(&format!("http://x/?{}", String::from_utf8_lossy(&b))).map(|u| u.query_pairs().into_owned().collect()).unwrap_or_default();
    let js = |c: u16, v: Value| (StatusCode::from_u16(c).unwrap(), [("content-type", "application/json")], v.to_string()).into_response();
    let auth = h.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    match path.as_str() {
        "/token" => {
            if form["client_id"] != "me.apps.googleusercontent.com" || form["client_secret"] != "S+/=&" { return js(401, json!({ "error": "invalid_client" })); }
            if form["grant_type"] == "refresh_token" { return if f.gone || form["refresh_token"] != "R" { js(400, json!({ "error": "invalid_grant" })) } else { js(200, json!({ "access_token": "A2", "expires_in": 3600 })) }; }
            let want = base64::prelude::BASE64_URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(form["code_verifier"].as_bytes()));
            if form["code"] != "C" || want != f.challenge { return js(400, json!({ "error": "invalid_grant" })); }
            let scope = if f.no_scope { "https://www.googleapis.com/auth/youtube.readonly" } else { "https://www.googleapis.com/auth/youtube.readonly https://www.googleapis.com/auth/youtube.upload" };
            js(200, json!({ "access_token": "A1", "refresh_token": "R", "expires_in": if f.expired { 1 } else { 3600 }, "scope": scope }))
        }
        "/revoke" => js(if form["token"] == "R" { 200 } else { 400 }, json!({})),
        _ if !auth.starts_with("Bearer A") => js(401, json!({ "error": { "message": "no" } })),
        "/youtube/v3/channels" => js(200, if f.no_channel { json!({}) } else { json!({ "items": [{ "id": "UC1", "snippet": { "title": "시험 채널" } }] }) }),
        "/upload/youtube/v3/videos" if m == Method::POST => {
            if f.quota { return js(403, json!({ "error": { "message": "x", "errors": [{ "reason": "quotaExceeded" }] } })); }
            f.about = serde_json::from_slice(&b).unwrap();
            f.size = h["x-upload-content-length"].to_str().unwrap().parse().unwrap();
            (StatusCode::OK, [("location", format!("http://{}/session", h["host"].to_str().unwrap()))], "").into_response()
        }
        "/session" if m == Method::DELETE => StatusCode::from_u16(499).unwrap().into_response(),
        "/session" => {
            let range = h["content-range"].to_str().unwrap().to_string();
            if !range.starts_with("bytes */") {
                let from: usize = range[6..].split('-').next().unwrap().parse().unwrap();
                assert_eq!(from, f.got.len(), "이어지지 않는 조각");
                f.parts += 1;
                if f.drop == Some(f.parts) { let half = &b[..b.len() / 2]; f.got.extend_from_slice(half); return js(503, json!({})); }
                f.got.extend_from_slice(&b);
                if f.lose && f.got.len() as u64 == f.size { return js(502, json!({})); }
            }
            if f.got.len() as u64 == f.size { return js(201, json!({ "id": "abc-_123", "status": { "privacyStatus": f.about["status"]["privacyStatus"] } })); }
            let mut r = StatusCode::PERMANENT_REDIRECT.into_response();
            if !f.got.is_empty() { r.headers_mut().insert("range", format!("bytes=0-{}", f.got.len() - 1).parse().unwrap()); }
            r
        }
        "/upload/youtube/v3/thumbnails/set" => { f.cover = b.len(); js(200, json!({})) }
        _ => js(404, json!({})),
    }
}
fn fake(c: &Arc<Core>) -> F {
    let f = F::default();
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.set_nonblocking(true).unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    let app = Router::new().fallback(answer_all).layer(axum::extract::DefaultBodyLimit::disable()).with_state(f.clone());
    tauri::async_runtime::spawn(async move { axum::serve(tokio::net::TcpListener::from_std(l).unwrap(), app).await.unwrap() });
    *c.tube.hosts.lock().unwrap() = youtube::Hosts { login: format!("{at}/login"), token: format!("{at}/token"), revoke: format!("{at}/revoke"), api: at, rest: 100 };
    f
}
/// 브라우저인 척한다: 로그인 주소를 받아, 돌아갈 곳으로 답을 보낸다.
fn login(c: &Arc<Core>, f: &F, back: &'static str) -> Res<String> {
    let f = f.clone();
    tauri::async_runtime::block_on(youtube::connect(c, move |url| {
        let q: BTreeMap<String, String> = reqwest::Url::parse(url).unwrap().query_pairs().into_owned().collect();
        assert!(q["scope"].split(' ').count() == 2 && q["code_challenge_method"] == "S256" && !url.contains("S%2B"), "{url}");
        f.lock().unwrap().challenge = q["code_challenge"].clone();
        tauri::async_runtime::spawn(async move {
            let at = &q["redirect_uri"];
            // 다른 곳에서 끼어든 것은 듣지 않는다.
            assert_eq!(reqwest::get(format!("{at}/?code=EVIL&state=x")).await.unwrap().status(), 404);
            assert_eq!(reqwest::get(format!("{at}/favicon.ico")).await.unwrap().status(), 404);
            assert_eq!(reqwest::get(format!("{at}/?{back}&state={}", q["state"])).await.unwrap().status(), 200);
        });
        Ok(())
    }))
}
fn up(path: &Path) -> Upload { Upload { path: path.to_string_lossy().into(), place: "youtube".into(), privacy: "private".into(), at: None, kids: false, altered: true, quiet: true, cover: None } }
fn end(c: &Arc<Core>) -> Value { wait("올리기", || { let v = youtube::view(c)["sending"].clone(); v["progress"].is_null().then_some(v) }) }

/// 열쇠 보관함(시험에서는 기억)이 하나라서 이어서 한다.
#[test]
fn 유튜브에_잇고_올린다() {
    let (c, dir) = core("tube");
    let f = fake(&c);
    // 클라이언트 넣기
    assert!(login(&c, &f, "code=C").unwrap_err().contains("클라이언트"));
    assert!(youtube::client(&c, "abc", "x").is_err());
    let j = dir.join("client.json");
    std::fs::write(&j, json!({ "web": { "client_id": "a" } }).to_string()).unwrap();
    assert!(youtube::client_file(&c, &j.to_string_lossy()).unwrap_err().contains("데스크톱"));
    std::fs::write(&j, json!({ "installed": { "client_id": "me.apps.googleusercontent.com", "client_secret": "S+/=&" } }).to_string()).unwrap();
    youtube::client_file(&c, &j.to_string_lossy()).unwrap();
    // 거절, 빠진 권한, 채널 없음: 이어지지 않고 구글에도 남기지 않는다.
    assert!(login(&c, &f, "error=access_denied").unwrap_err().contains("허용하지 않아"));
    f.lock().unwrap().no_scope = true;
    assert!(login(&c, &f, "code=C").unwrap_err().contains("권한이 빠졌"));
    { let mut f = f.lock().unwrap(); f.no_scope = false; f.no_channel = true; }
    assert!(login(&c, &f, "code=C").unwrap_err().contains("채널이 없습니다"));
    assert_eq!(f.lock().unwrap().asked.iter().filter(|a| a.contains("/revoke")).count(), 2);
    assert!(youtube::view(&c)["channel"] == "" && duocut_ai::vault::tube("refresh").is_err());
    // 이어지면 채널 이름만 파일에 남는다. 금방 끝나는 열쇠는 새로 받는다.
    { let mut f = f.lock().unwrap(); f.no_channel = false; f.expired = true; }
    assert_eq!(login(&c, &f, "code=C").unwrap(), "시험 채널");
    let saved = std::fs::read_to_string(c.data.join("youtube.json")).unwrap();
    assert!(saved.contains("시험 채널") && !saved.contains("S+/") && !saved.contains("\"R\""), "{saved}");
    assert!(!youtube::view(&c).to_string().contains("S+/"));

    // 올리기 전에 거르는 것
    let film = dir.join("exports/완성.mp4");
    let data: Vec<u8> = (0..20_000_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    std::fs::write(&film, &data).unwrap();
    ok(&c, "new_project", json!({ "name": "올릴 것" }));
    assert!(youtube::upload(&c, up(&film)).unwrap_err().contains("제목"));
    ok(&c, "set_post", json!({ "place": "youtube", "title": "제목 <1>", "text": "설명", "tags": "#하나" }));
    assert!(youtube::upload(&c, up(&film)).unwrap_err().contains('<'));
    ok(&c, "set_post", json!({ "place": "youtube", "title": "제목 1" }));
    assert!(youtube::upload(&c, Upload { privacy: "public".into(), at: Some("2027-01-01T00:00:00.000Z".into()), ..up(&film) }).unwrap_err().contains("예약"));
    assert!(youtube::upload(&c, up(&dir.join("exports/없음.mp4"))).is_err() && youtube::upload(&c, up(&j)).is_err());
    assert!(!list().iter().any(|t| t.name.contains("youtube") || t.name.contains("upload")), "AI에게는 올리는 길이 없다");

    // 도중에 끊기고 마지막 답을 잃어도, 받은 데까지에서 이어 한 번만 올라간다.
    let cover = dir.join("표지.png"); std::fs::write(&cover, b"\x89PNG....").unwrap();
    { let mut f = f.lock().unwrap(); (f.drop, f.lose) = (Some(2), true); f.asked.clear(); }
    youtube::upload(&c, Upload { cover: Some(cover.to_string_lossy().into()), at: Some("2027-01-01T00:00:00.000Z".into()), ..up(&film) }).unwrap();
    assert!(c.doing().unwrap().contains("유튜브") && youtube::upload(&c, up(&film)).unwrap_err().contains("이미"));
    let v = end(&c);
    assert_eq!((v["link"].as_str(), v["error"].as_str()), (Some("https://youtu.be/abc-_123"), None), "{v}");
    {
        let f = f.lock().unwrap();
        assert!(f.got == data && f.cover == 8);
        assert_eq!(f.about, json!({ "snippet": { "title": "제목 1", "description": "설명\n\n#하나" }, "status": { "privacyStatus": "private", "selfDeclaredMadeForKids": false, "containsSyntheticMedia": true, "publishAt": "2027-01-01T00:00:00.000Z" } }));
        assert_eq!(f.asked.iter().filter(|a| a.starts_with("POST /upload/youtube/v3/videos")).count(), 1);
        assert!(f.asked.iter().any(|a| a.contains("notifySubscribers=false")));
    }
    // 멈추면 올라가지 않는다.
    { let mut f = f.lock().unwrap(); *f = Fake { slow: true, ..Default::default() }; }
    youtube::upload(&c, up(&film)).unwrap();
    wait("첫 조각", || (youtube::view(&c)["sending"]["progress"].as_f64()? > 0.0).then_some(()));
    youtube::stop(&c);
    assert!(end(&c)["error"].as_str().unwrap().contains("멈췄습니다") && f.lock().unwrap().asked.last().unwrap().starts_with("DELETE"));
    // 하루 한도
    { let mut f = f.lock().unwrap(); *f = Fake { quota: true, ..Default::default() }; }
    youtube::upload(&c, up(&film)).unwrap();
    assert!(end(&c)["error"].as_str().unwrap().contains("다 썼습니다"));
    // 구글 쪽에서 끊었으면 여기서도 지운다.
    { let mut f = f.lock().unwrap(); *f = Fake { gone: true, ..Default::default() }; }
    let again = crate::youtube::Tube::load(&c.data);
    assert!(!again.sending());
    youtube::expire(&c);
    youtube::upload(&c, up(&film)).unwrap();
    assert!(end(&c)["error"].as_str().unwrap().contains("다시 연결"));
    assert!(youtube::view(&c)["channel"] == "" && duocut_ai::vault::tube("refresh").is_err());
    // 다시 잇고 끊기
    *f.lock().unwrap() = Fake::default();
    login(&c, &f, "code=C").unwrap();
    assert!(tauri::async_runtime::block_on(youtube::disconnect(&c, true)).unwrap().contains("지웠습니다"));
    assert!(youtube::view(&c)["client"] == false && duocut_ai::vault::tube("secret").is_err() && f.lock().unwrap().asked.last().unwrap().contains("/revoke"));
}
