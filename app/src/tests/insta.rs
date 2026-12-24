//! 인스타그램 연결과 릴스 올리기. 진짜 메타에는 가지 않고, 이 컴퓨터 안의 가짜 서버와 주고받는다.
use super::*;
use crate::insta::{self, Upload};
use axum::{body::Body, extract::State, http::{HeaderMap, Method, StatusCode, Uri}, response::{IntoResponse, Response}, Router};
use std::{collections::BTreeMap, sync::Mutex};

#[derive(Default)]
struct Fake { got: Vec<u8>, asked: Vec<String>, about: BTreeMap<String, String>, /// 첫 번째는 이만큼만 받고 끊는다
    cut: Option<usize>, looks: usize, published: bool, /// 게시하고도 답을 잃은 척한다
    lose: bool, two: bool, none: bool, bad: bool, gone: bool }
type F = Arc<Mutex<Fake>>;

async fn answer_all(State(f): State<F>, m: Method, u: Uri, h: HeaderMap, b: Body) -> Response {
    let (path, q) = (u.path().to_string(), u.query().unwrap_or("").to_string());
    let js = |c: u16, v: Value| (StatusCode::from_u16(c).unwrap(), v.to_string()).into_response();
    let auth = h.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    f.lock().unwrap().asked.push(format!("{m} {path}?{q}"));
    let b = axum::body::to_bytes(b, 1 << 30).await.unwrap();
    let mut f = f.lock().unwrap();
    let pairs = |s: &str| reqwest::Url::parse(&format!("http://x/?{s}")).unwrap().query_pairs().into_owned().collect::<BTreeMap<String, String>>();
    if f.gone && auth.ends_with("PAGE1") { return js(400, json!({ "error": { "code": 190, "message": "expired" } })); }
    match (m.as_str(), path.as_str()) {
        ("GET", "/oauth/access_token") => { let q = pairs(&q); if q["client_secret"] != "s3cret" { return js(400, json!({ "error": { "code": 101, "message": "x" } })); } assert_eq!(q["grant_type"], "fb_exchange_token"); js(200, json!({ "access_token": "LONG", "expires_in": 5183944 })) }
        ("GET", "/me") => { assert_eq!(auth, "Bearer LONG"); js(200, json!({ "id": "77" })) }
        ("GET", "/me/accounts") => {
            let page = |n: &str, i: &str| json!({ "id": "5", "access_token": format!("PAGE{i}"), "instagram_business_account": { "id": i, "username": n } });
            let mut l = vec![json!({ "id": "4", "access_token": "NOPE" })];
            if !f.none { l.push(page("first", "1")); } if f.two { l.push(page("second", "2")); }
            js(200, json!({ "data": l }))
        }
        ("DELETE", "/77/permissions") => { assert_eq!(auth, "Bearer 123|s3cret"); js(200, json!({ "success": true })) }
        ("POST", "/1/media") => { assert_eq!(auth, "Bearer PAGE1"); f.about = pairs(&String::from_utf8_lossy(&b)); js(200, json!({ "id": "900", "uri": format!("http://{}/up/900", h["host"].to_str().unwrap()) })) }
        ("POST", "/up/900") => {
            assert_eq!(auth, "OAuth PAGE1");
            let (at, size): (usize, usize) = (h["offset"].to_str().unwrap().parse().unwrap(), h["file_size"].to_str().unwrap().parse().unwrap());
            assert!(at == f.got.len() && b.len() == size - at && h["content-length"].to_str().unwrap() == b.len().to_string());
            if let Some(n) = f.cut.take() { f.got.extend_from_slice(&b[..n]); return js(500, json!({})); }
            f.got.extend_from_slice(&b);
            js(200, json!({ "success": true }))
        }
        ("GET", "/900") if q.contains("video_status") => js(200, json!({ "status_code": "IN_PROGRESS", "video_status": { "uploading_phase": { "status": "in_progress", "bytes_transferred": f.got.len() } } })),
        ("GET", "/900") => { f.looks += 1; js(200, if f.published { json!({ "status_code": "PUBLISHED" }) } else if f.bad { json!({ "status_code": "ERROR", "status": "Error: 2207026" }) } else if f.looks < 3 { json!({ "status_code": "IN_PROGRESS" }) } else { json!({ "status_code": "FINISHED" }) }) }
        ("POST", "/1/media_publish") => { assert_eq!(pairs(&String::from_utf8_lossy(&b))["creation_id"], "900"); assert!(!f.published); f.published = true; if f.lose { js(500, json!({})) } else { js(200, json!({ "id": "901" })) } }
        ("GET", "/901") => js(200, json!({ "permalink": "https://www.instagram.com/reel/abc/" })),
        _ => js(404, json!({})),
    }
}
fn end(c: &Arc<Core>) -> Value { wait("올리기", || { let v = insta::view(c)["sending"].clone(); v["progress"].is_null().then_some(v) }) }

#[test]
fn 인스타그램에_잇고_올린다() {
    let (c, dir) = core("insta");
    let f = F::default();
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); l.set_nonblocking(true).unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    let app = Router::new().fallback(answer_all).with_state(f.clone());
    tauri::async_runtime::spawn(async move { axum::serve(tokio::net::TcpListener::from_std(l).unwrap(), app).await.unwrap() });
    *c.insta.hosts.lock().unwrap() = insta::Hosts { api: at, rest: 200 };
    let set = |x: Fake| *f.lock().unwrap() = x;
    let link = |secret: &str, pick: Option<&str>| tauri::async_runtime::block_on(insta::connect(&c, " 123 ", secret, "EAAshort-token-from-explorer", pick.map(String::from)));
    let film = dir.join("exports/완성.mp4");
    let up = || Upload { path: film.to_string_lossy().into(), feed: true, ai: true, cover: 1.5 };

    // 잇기
    assert!(tauri::async_runtime::block_on(insta::connect(&c, "abc", "s", "t", None)).unwrap_err().contains("숫자"));
    assert!(link("wrong", None).unwrap_err().contains("시크릿"));
    set(Fake { none: true, ..Default::default() });
    assert!(link("s3cret", None).unwrap_err().contains("프로페셔널"));
    assert!(insta::upload(&c, up()).unwrap_err().contains("먼저 연결"));
    set(Fake { two: true, ..Default::default() });
    assert_eq!(link("s3cret", None).unwrap()["choose"], json!(["first", "second"]));
    assert!(insta::view(&c)["name"] == "" && duocut_ai::vault::insta("page").is_err());
    assert_eq!(link("s3cret", Some("first")).unwrap()["name"], "first");
    let saved = std::fs::read_to_string(c.data.join("instagram.json")).unwrap();
    assert!(saved.contains("first") && !saved.contains("PAGE") && !saved.contains("s3cret") && !insta::view(&c).to_string().contains("PAGE"));

    // 올리기 전에 거르는 것
    let data: Vec<u8> = (0..9_000_001u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    std::fs::write(&film, &data).unwrap();
    ok(&c, "new_project", json!({ "name": "릴스" }));
    ok(&c, "set_post", json!({ "place": "reels", "text": "가".repeat(2201) }));
    assert!(insta::upload(&c, up()).unwrap_err().contains("2,200"));
    ok(&c, "set_post", json!({ "place": "reels", "text": "설명 & 끝", "tags": "#하나" }));
    assert!(insta::upload(&c, Upload { path: dir.join("a.webm").to_string_lossy().into(), ..up() }).is_err());
    let big = dir.join("exports/큰.mp4"); std::fs::File::create(&big).unwrap().set_len(300_000_001).unwrap();
    assert!(insta::upload(&c, Upload { path: big.to_string_lossy().into(), ..up() }).unwrap_err().contains("300MB"));
    assert!(!list().iter().any(|t| t.name.contains("insta")), "AI에게는 올리는 길이 없다");

    // 끊기면 받은 데서 잇고, 처리가 끝나면 한 번만 게시한다.
    set(Fake { cut: Some(3_000_000), ..Default::default() });
    insta::upload(&c, up()).unwrap();
    assert!(c.doing().unwrap().contains("인스타그램") && insta::upload(&c, up()).unwrap_err().contains("이미"));
    let v = end(&c);
    assert_eq!((v["link"].as_str(), v["error"].as_str()), (Some("https://www.instagram.com/reel/abc/"), None), "{v}");
    {
        let f = f.lock().unwrap();
        assert!(f.got == data && f.looks == 3);
        for (k, v) in [("media_type", "REELS"), ("upload_type", "resumable"), ("caption", "설명 & 끝\n\n#하나"), ("share_to_feed", "true"), ("thumb_offset", "1500"), ("is_ai_generated", "true")] { assert_eq!(f.about[k], v); }
        assert!(f.asked.iter().all(|a| !a.contains("PAGE")), "토큰이 주소에 있다");
    }
    // 게시한 답을 잃어도 두 번 게시하지 않는다.
    set(Fake { lose: true, ..Default::default() });
    insta::upload(&c, up()).unwrap();
    assert!(end(&c)["error"].is_null() && f.lock().unwrap().asked.iter().filter(|a| a.contains("media_publish")).count() == 1);
    // 받아 주지 않는 영상과 멈추기: 게시하지 않는다.
    set(Fake { bad: true, ..Default::default() });
    insta::upload(&c, up()).unwrap();
    assert!(end(&c)["error"].as_str().unwrap().contains("2207026") && !f.lock().unwrap().published);
    set(Fake::default());
    insta::upload(&c, up()).unwrap(); insta::stop(&c);
    assert!(end(&c)["error"].as_str().unwrap().contains("멈췄습니다") && !f.lock().unwrap().published);
    // 끊긴 토큰은 지운다.
    set(Fake { gone: true, ..Default::default() });
    insta::upload(&c, up()).unwrap();
    assert!(end(&c)["error"].as_str().unwrap().contains("다시 연결") && insta::view(&c)["name"] == "" && duocut_ai::vault::insta("page").is_err());
    // 끊기
    set(Fake::default());
    link("s3cret", None).unwrap();
    assert!(tauri::async_runtime::block_on(insta::disconnect(&c)).unwrap().contains("지웠습니다") && f.lock().unwrap().asked.last().unwrap().starts_with("DELETE") && duocut_ai::vault::insta("secret").is_err());
}

#[test]
fn 영상_정보가_뒤에_있는지_안다() {
    let f = std::env::temp_dir().join(format!("duocut-late-{}.mp4", std::process::id()));
    let atom = |k: &[u8], n: u32| { let mut b = n.to_be_bytes().to_vec(); b.extend(k); b.resize(n as usize, 0); b };
    for (order, want) in [(["ftyp", "moov", "mdat"], false), (["ftyp", "mdat", "moov"], true)] {
        std::fs::write(&f, order.iter().flat_map(|k| atom(k.as_bytes(), 24)).collect::<Vec<u8>>()).unwrap();
        assert_eq!(insta::late(&f), want);
    }
    std::fs::write(&f, "글").unwrap();
    assert!(!insta::late(&f));
    std::fs::remove_file(&f).unwrap();
}
