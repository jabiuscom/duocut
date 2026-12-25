//! 텔레그램 봇. 서버에 "새 말 있나요?"를 계속 물어보는 방식(long polling)이라 공개 주소가 필요 없다.
//! https://core.telegram.org/bots/api
use crate::*;

/// 이보다 오래된 말은 앱이 꺼져 있는 동안 온 것으로 본다(초).
const LATE: i64 = 180;

/// (결과, 서버의 시각)
async fn call(method: &str, body: reqwest::RequestBuilder, secs: u64) -> Result<(Value, Option<i64>), Fail> {
    let r = body.timeout(Duration::from_secs(secs)).send().await.map_err(net)?;
    let now = r.headers().get("date").and_then(|v| v.to_str().ok()).and_then(|v| httpdate::parse_http_date(v).ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
    let status = r.status().as_u16();
    let v: Value = serde_json::from_slice(&r.bytes().await.map_err(net)?).unwrap_or_default();
    if v["ok"] == true { return Ok((v["result"].clone(), now)); }
    let (code, why) = (v["error_code"].as_i64().unwrap_or(status as i64), text(&v["description"]));
    Err(Fail {
        dead: matches!(code, 401 | 404) && method != "getFile", big: code == 413 || why.contains("too large") || why.contains("too big"), more: retry(status, v["parameters"]["retry_after"].as_f64()),
        text: match code {
            401 | 404 => "토큰이 올바르지 않거나 새것으로 바뀌었습니다. BotFather에서 토큰을 다시 받아 주세요".into(),
            403 => "봇이 메시지를 보낼 수 없습니다. 텔레그램에서 봇을 차단했는지 확인해 주세요".into(),
            409 => "다른 프로그램이 이 봇을 쓰고 있습니다. BotFather에서 DuoCut만 쓸 봇을 새로 만들어 주세요".into(),
            _ => format!("텔레그램 오류 {code}: {why}"),
        },
    })
}
fn url(b: &Bot, method: &str) -> String { format!("{}/bot{}/{method}", b.api, b.token) }
async fn ask(b: &Bot, method: &str, body: Value, secs: u64) -> Result<(Value, Option<i64>), Fail> { call(method, b.http.post(url(b, method)).json(&body), secs).await }

pub async fn listen(b: &Bot, on: On<'_>) -> String {
    let (mut next, mut pause, mut up) = (None::<i64>, 1u64, false);
    loop {
        let polling = up;
        let r = if !up { hello(b).await.map(|e| { up = true; on(e); }) } else { more(b, &mut next, on).await };
        match r {
            // 인사만 되고 받기는 안 되는 때(다른 프로그램이 같은 봇을 쓸 때)가 있다. 그때 쉬는 시간이 줄지 않게 한다.
            Ok(()) => if polling { pause = 1 },
            Err(f) if f.dead => return f.text,
            Err(f) => {
                up = false;
                on(Event::Trouble(f.text));
                tokio::time::sleep(Duration::from_secs_f64(if let More::Later(s) = f.more { s } else { 0.0 }.clamp(pause as f64, 300.0))).await;
                pause = (pause * 2).min(30);
            }
        }
    }
}
async fn hello(b: &Bot) -> Result<Event, Fail> {
    let me = ask(b, "getMe", json!({}), 30).await?.0;
    let name = text(&me["username"]);
    // 글 쓰는 칸 옆의 메뉴에 나오는 명령들. 안 되어도 그만이다.
    let english = crate::ENGLISH.load(std::sync::atomic::Ordering::Relaxed);
    let c = |a: &str, d: &str, e: &str| json!({ "command": a, "description": if english { e } else { d } });
    let _ = ask(b, "setMyCommands", json!({ "commands": [c("state", "지금 상태", "Current state"), c("shot", "지금 장면 보기", "Show the current frame"), c("list", "최근 프로젝트 보기", "Show recent projects"), c("undo", "마지막 편집 되돌리기", "Undo the last edit"), c("redo", "되돌린 것 다시 하기", "Redo"), c("export", "완성 영상 만들어 받기", "Make and receive the finished video"), c("stop", "하던 일 멈추기", "Stop what's running"), c("new", "새 대화", "New chat"), c("help", "쓰는 방법", "How to use")] }), 30).await;
    Ok(Event::Online { link: format!("https://t.me/{name}"), name: format!("@{name}"), fresh: false })   // 끊긴 동안 온 말은 서버가 맡아 둔다
}
async fn more(b: &Bot, next: &mut Option<i64>, on: On<'_>) -> Result<(), Fail> {
    let mut q = json!({ "timeout": 50, "allowed_updates": ["message", "callback_query"] });
    if let Some(n) = next { q["offset"] = json!(n); }
    let (list, now) = ask(b, "getUpdates", q, 70).await?;
    let list = list.as_array().cloned().unwrap_or_default();
    // 받았다고 알린 뒤에는 번호를 비운다. 오래 쉬면 번호가 아무 수에서나 다시 시작하기 때문이다.
    *next = list.last().and_then(|u| u["update_id"].as_i64()).map(|n| n + 1);
    for u in &list {
        if let Some(id) = u["callback_query"]["id"].as_str() {
            // 답하지 않으면 휴대폰의 단추가 계속 돈다.
            let (b, id) = (b.clone(), id.to_string());
            tokio::spawn(async move { let _ = ask(&b, "answerCallbackQuery", json!({ "callback_query_id": id }), 20).await; });
        }
        if let Some(e) = read(u, now) { on(e); }
    }
    Ok(())
}

fn who(chat: &Value, from: &Value) -> Option<Who> {
    if chat["type"] != "private" || from["is_bot"] == true { return None; }
    Some(Who { chat: chat["id"].as_i64()?.to_string(), user: from["id"].as_i64()?.to_string(), name: [&from["first_name"], &from["last_name"]].iter().filter_map(|n| n.as_str()).collect::<Vec<_>>().join(" ") })
}
fn read(u: &Value, now: Option<i64>) -> Option<Event> {
    if let Some(q) = u.get("callback_query") {
        let m = &q["message"];
        return Some(Event::Press { who: who(&m["chat"], &q["from"])?, message: text(&m["message_id"]), data: q["data"].as_str()?.into() });
    }
    let m = u.get("message")?;
    let who = who(&m["chat"], &m["from"])?;
    let one = |v: &Value, name: &str, mime: &str| Some(File { at: v["file_id"].as_str()?.into(), name: v["file_name"].as_str().unwrap_or(name).into(), mime: v["mime_type"].as_str().unwrap_or(mime).into(), size: v["file_size"].as_u64().unwrap_or(0) });
    // 사진은 여러 크기로 온다. 가장 큰 것을 쓴다.
    let photo = m["photo"].as_array().and_then(|a| a.iter().max_by_key(|p| p["width"].as_u64().unwrap_or(0))).and_then(|p| one(p, "사진.jpg", "image/jpeg"));
    let files: Vec<File> = [photo, one(&m["video"], "영상.mp4", "video/mp4"), one(&m["video_note"], "영상.mp4", "video/mp4"), one(&m["audio"], "소리.mp3", "audio/mpeg"), one(&m["voice"], "음성.ogg", "audio/ogg"),
        // 움직이는 그림은 document에도 똑같이 적혀 온다.
        one(&m["animation"], "영상.mp4", "video/mp4").or_else(|| one(&m["document"], "파일", ""))].into_iter().flatten().collect();
    let said = m["text"].as_str().or(m["caption"].as_str()).unwrap_or("").to_string();
    let late = now.zip(m["date"].as_i64()).is_some_and(|(n, d)| n - d > LATE);
    Some(Event::Say { who, text: said, files, quoted: !m["forward_origin"].is_null(), late, album: m["media_group_id"].as_str().map(Into::into) })
}

pub async fn say(b: &Bot, chat: &str, t: &str, buttons: &[(&str, &str)]) -> Result<String, Fail> {
    let mut q = json!({ "chat_id": chat, "text": if t.is_empty() { "…" } else { t }, "link_preview_options": { "is_disabled": true } });
    if !buttons.is_empty() { q["reply_markup"] = json!({ "inline_keyboard": [buttons.iter().map(|x| json!({ "text": x.0, "callback_data": x.1 })).collect::<Vec<_>>()] }); }
    Ok(text(&ask(b, "sendMessage", q, 30).await?.0["message_id"]))
}
pub async fn edit(b: &Bot, chat: &str, message: &str, t: &str) -> Result<(), Fail> {
    ask(b, "editMessageText", json!({ "chat_id": chat, "message_id": message.parse::<i64>().unwrap_or(0), "text": t, "reply_markup": { "inline_keyboard": [] } }), 30).await.map(|_| ())
}
pub async fn typing(b: &Bot, chat: &str) { let _ = ask(b, "sendChatAction", json!({ "chat_id": chat, "action": "typing" }), 10).await; }
pub async fn send(b: &Bot, chat: &str, name: &str, data: &[u8], caption: &str, show: Show) -> Result<(), Fail> {
    let mut f = vec![("chat_id", chat.to_string()), ("caption", caption.to_string())];
    let (method, field) = match show {
        Show::Picture => ("sendPhoto", "photo"),
        Show::Video { width, height, seconds } => { f.extend([("width", width.to_string()), ("height", height.to_string()), ("duration", seconds.to_string()), ("supports_streaming", "true".into())]); ("sendVideo", "video") }
    };
    let (kind, body) = form(&f, field, name, data);
    call(method, b.http.post(url(b, method)).header("Content-Type", kind).body(body), 1200).await.map(|_| ())
}
/// 받을 파일의 주소. 한 시간쯤 쓸 수 있다.
pub async fn address(b: &Bot, f: &File) -> Result<String, Fail> {
    let v = ask(b, "getFile", json!({ "file_id": f.at }), 60).await.map_err(|e| if e.big { Fail { text: too_big(b.kind), ..e } } else { e })?.0;
    Ok(format!("{}/file/bot{}/{}", b.api, b.token, v["file_path"].as_str().ok_or_else(|| Fail { text: "파일을 받지 못했습니다".into(), ..Default::default() })?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Bytes, extract::Request, response::IntoResponse, Router};
    use std::sync::{Arc, Mutex};

    type Calls = Arc<Mutex<Vec<(String, String)>>>;
    /// 가짜 텔레그램. 부른 것(주소, 내용)을 적어 두고, answer가 주는 것을 돌려준다.
    async fn server(answer: impl Fn(&str, &Value, usize) -> (u16, Value) + Clone + Send + Sync + 'static) -> (String, Calls) {
        let calls: Calls = Default::default();
        let c = calls.clone();
        let app = Router::new().fallback(move |r: Request| {
            let (c, answer) = (c.clone(), answer.clone());
            async move {
                let path = r.uri().path().to_string();
                let body: Bytes = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
                let s = String::from_utf8_lossy(&body).to_string();
                let method = path.rsplit('/').next().unwrap().to_string();
                let n = { let mut l = c.lock().unwrap(); let n = l.iter().filter(|x: &&(String, String)| x.0.ends_with(&method)).count(); l.push((path.clone(), s.clone())); n };
                if path.starts_with("/file/") { return (axum::http::StatusCode::OK, "내용".as_bytes().to_vec()).into_response(); }
                let (code, v) = answer(&method, &serde_json::from_str(&s).unwrap_or_default(), n);
                if v.is_null() { tokio::time::sleep(Duration::from_secs(3600)).await; }
                (axum::http::StatusCode::from_u16(code).unwrap(), [("content-type", "application/json")], v.to_string()).into_response()
            }
        });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        (at, calls)
    }
    fn ok(v: Value) -> (u16, Value) { (200, json!({ "ok": true, "result": v })) }
    fn now() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 }

    #[tokio::test]
    async fn 말과_단추를_받는다() {
        let me = json!({ "id": 7, "is_bot": false, "first_name": "가", "last_name": "나" });
        let room = json!({ "id": 7, "type": "private" });
        let m2 = me.clone();
        let (at, calls) = server(move |m, _, n| match (m, n) {
            ("getMe", _) => ok(json!({ "id": 1, "is_bot": true, "first_name": "편집", "username": "my_cut_bot" })),
            ("getUpdates", 0) => ok(json!([
                { "update_id": 10, "message": { "message_id": 1, "date": now() - 9999, "chat": room, "from": m2, "text": "옛말" } },
                { "update_id": 11, "message": { "message_id": 2, "date": now(), "chat": { "id": -5, "type": "group" }, "from": m2, "text": "여럿이 있는 방" } },
                { "update_id": 12, "message": { "message_id": 3, "date": now(), "chat": room, "from": m2, "caption": "이걸로", "media_group_id": "g1", "photo": [{ "file_id": "s", "width": 90 }, { "file_id": "b", "width": 1280, "file_size": 99 }] } }])),
            ("getUpdates", 1) => ok(json!([
                { "update_id": 13, "callback_query": { "id": "q1", "from": m2, "data": "yes:1", "message": { "message_id": 44, "chat": room } } },
                { "update_id": 14, "message": { "message_id": 5, "date": now(), "chat": room, "from": m2, "forward_origin": { "type": "user" }, "animation": { "file_id": "a" }, "document": { "file_id": "a" } } }])),
            ("getUpdates", 2) => ok(json!([])),
            ("getUpdates", _) => (200, Value::Null),
            _ => ok(json!(true)),
        }).await;
        let b = Bot::at(Kind::Telegram, "12:ab", &at).unwrap();
        let got = Mutex::new(vec![]);
        let on = |e: Event| got.lock().unwrap().push(e);
        let _ = tokio::time::timeout(Duration::from_millis(900), b.listen(&on)).await;
        let got = got.lock().unwrap().clone();
        let me = Who { chat: "7".into(), user: "7".into(), name: "가 나".into() };
        assert_eq!(got[0], Event::Online { name: "@my_cut_bot".into(), link: "https://t.me/my_cut_bot".into(), fresh: false });
        assert_eq!(got[1], Event::Say { who: me.clone(), text: "옛말".into(), files: vec![], quoted: false, late: true, album: None });
        assert_eq!(got[2], Event::Say { who: me.clone(), text: "이걸로".into(), files: vec![File { name: "사진.jpg".into(), mime: "image/jpeg".into(), size: 99, at: "b".into() }], quoted: false, late: false, album: Some("g1".into()) });
        assert_eq!(got[3], Event::Press { who: me.clone(), message: "44".into(), data: "yes:1".into() });
        assert!(matches!(&got[4], Event::Say { files, quoted: true, .. } if files.len() == 1), "{:?}", got[4]);
        assert_eq!(got.len(), 5, "여럿이 있는 방의 말은 듣지 않는다");
        let calls = calls.lock().unwrap();
        let offsets: Vec<Value> = calls.iter().filter(|c| c.0 == "/bot12:ab/getUpdates").map(|c| serde_json::from_str::<Value>(&c.1).unwrap()["offset"].clone()).collect();
        assert_eq!(offsets, [Value::Null, json!(13), json!(15), Value::Null]);
        assert!(calls.iter().any(|c| c.0.ends_with("answerCallbackQuery") && c.1.contains("q1")));
    }

    #[tokio::test]
    async fn 끊기면_다시_잇고_열쇠가_틀리면_끝난다() {
        let (at, _) = server(|m, _, n| match (m, n) {
            ("getMe", 0) => (502, json!("나쁜 답")),
            ("getMe", 1) => ok(json!({ "username": "x_bot" })),
            ("getUpdates", 0) => (409, json!({ "ok": false, "error_code": 409, "description": "Conflict: terminated by other getUpdates request" })),
            ("getMe", _) => (401, json!({ "ok": false, "error_code": 401, "description": "Unauthorized" })),
            _ => ok(json!(true)),
        }).await;
        let b = Bot::at(Kind::Telegram, "12:ab", &at).unwrap();
        let got = Mutex::new(vec![]);
        let on = |e: Event| got.lock().unwrap().push(e);
        let began = std::time::Instant::now();
        let why = tokio::time::timeout(Duration::from_secs(8), b.listen(&on)).await.unwrap();
        assert!(why.contains("토큰이 올바르지 않"), "{why}");
        assert!(began.elapsed().as_millis() > 2900, "인사만 되는 동안에는 쉬는 시간이 1초, 2초로 늘어난다: {:?}", began.elapsed());
        let got = got.lock().unwrap();
        assert!(matches!(&got[..], [Event::Trouble(_), Event::Online { .. }, Event::Trouble(t)] if t.contains("다른 프로그램")), "{got:?}");
    }

    #[tokio::test]
    async fn 글과_파일을_보낸다() {
        let (at, calls) = server(|m, q, n| match (m, n) {
            ("sendMessage", 0) => (429, json!({ "ok": false, "error_code": 429, "description": "Too Many Requests", "parameters": { "retry_after": 0 } })),
            ("sendMessage", _) => ok(json!({ "message_id": 100 + q["text"].as_str().unwrap().len() })),
            ("sendVideo", 0) => (413, json!({ "ok": false, "error_code": 413, "description": "Request Entity Too Large" })),
            ("getFile", _) => ok(json!({ "file_path": "photos/a.jpg" })),
            _ => ok(json!(true)),
        }).await;
        let b = Bot::at(Kind::Telegram, "12:ab", &at).unwrap();
        assert_eq!(b.say("7", "안", &[("예", "y"), ("아니요", "n")]).await.unwrap(), "103");
        b.say("7", &"가".repeat(4100), &[("예", "y")]).await.unwrap();
        b.edit("7", "44", "허락했습니다").await.unwrap();
        let dir = std::env::temp_dir().join(format!("duocut-msg-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let v = dir.join("완성.mp4");
        std::fs::write(&v, b"video").unwrap();
        let show = Show::Video { width: 640, height: 360, seconds: 12 };
        assert!(b.send("7", &v, "다 됐습니다", show).await.unwrap_err().big);
        b.send("7", &v, "다 됐습니다", show).await.unwrap();
        b.typing("7").await;
        let f = |size| File { name: "a.jpg".into(), mime: "image/jpeg".into(), size, at: "b".into() };
        b.fetch(&f(6), &dir.join("got")).await.unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("got")).unwrap(), "내용");
        assert!(b.fetch(&f(30_000_000), &dir.join("no")).await.unwrap_err().contains("20MB"));
        let _ = std::fs::remove_dir_all(dir);
        let calls = calls.lock().unwrap();
        let sent: Vec<Value> = calls.iter().filter(|c| c.0.ends_with("sendMessage")).map(|c| serde_json::from_str(&c.1).unwrap()).collect();
        assert_eq!(sent[1]["reply_markup"]["inline_keyboard"][0][1], json!({ "text": "아니요", "callback_data": "n" }));
        assert!(sent[2]["reply_markup"].is_null() && !sent[3]["reply_markup"].is_null(), "단추는 마지막 글에만");
        let video = &calls.iter().rfind(|c| c.0 == "/bot12:ab/sendVideo").unwrap().1;
        for x in ["name=\"chat_id\"\r\n\r\n7\r\n", "name=\"duration\"\r\n\r\n12\r\n", "filename=\"완성.mp4\"", "\r\n\r\nvideo\r\n"] { assert!(video.contains(x), "{x}"); }
        assert!(calls.iter().any(|c| c.0 == "/file/bot12:ab/photos/a.jpg"));
    }

    /// 요청마다 정해진 대로 답하는 서버. None이면 다 받고도 답 없이 끊고, …로 끝나는 답은 보내다가 끊는다. 받은 요청의 수를 준다.
    async fn moody(l: tokio::net::TcpListener, answers: &'static [Option<(u16, &'static str)>]) -> usize {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        for (i, a) in answers.iter().enumerate() {
            let Ok(Ok((mut s, _))) = tokio::time::timeout(Duration::from_secs(3), l.accept()).await else { return i };
            let (mut got, mut b) = (vec![], [0; 4096]);
            loop {
                let n = s.read(&mut b).await.unwrap();
                if n == 0 { return i; }
                got.extend_from_slice(&b[..n]);
                let t = String::from_utf8_lossy(&got).to_lowercase();
                let Some((head, _)) = t.split_once("\r\n\r\n") else { continue };
                let len: usize = head.split("content-length: ").nth(1).map_or(0, |x| x.split("\r\n").next().unwrap().parse().unwrap());
                if got.len() >= head.len() + 4 + len { break; }
            }
            if let Some((code, v)) = a { s.write_all(format!("HTTP/1.1 {code} X\r\ncontent-length: {}\r\n\r\n{v}", v.len() + v.ends_with('…') as usize).as_bytes()).await.unwrap(); }
        }
        // 더 오는 것이 없어야 한다.
        if tokio::time::timeout(Duration::from_millis(300), l.accept()).await.is_ok() { answers.len() + 1 } else { answers.len() }
    }

    #[tokio::test]
    async fn 잠깐_끊긴_것은_다시_보낸다() {
        const OK: Option<(u16, &str)> = Some((200, r#"{"ok":true,"result":{"message_id":5,"file_path":"a.jpg"}}"#));
        let dir = std::env::temp_dir().join(format!("duocut-msg-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let v = dir.join("완성.mp4");
        std::fs::write(&v, b"video").unwrap();
        // (하는 일, 서버가 하는 일, 되는지). 글은 닿았는지 몰라도 다시 보내고, 파일은 닿지 않은 것이 분명할 때만 몇 번 더 올린다.
        for (what, answers, good) in [("글", &[None, Some((502, "")), Some((504, "")), OK] as &[_], true), ("글", &[Some((403, ""))], false),
            ("파일", &[Some((500, "")), OK], true), ("파일", &[None], false), ("파일", &[Some((504, ""))], false), ("파일", &[Some((503, "")); 4], false), ("파일", &[Some((413, ""))], false),
            ("받기", &[OK, Some((502, "")), OK, Some((200, "그림"))], true), ("받기", &[OK, Some((404, ""))], false),
            ("받기", &[OK, None, OK, Some((200, "그…")), OK, Some((200, "그림"))], true)] {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let at = l.local_addr().unwrap();
            let b = Bot::at(Kind::Telegram, "12:ab", &format!("http://{at}")).unwrap();
            // 처음에는 아무도 듣지 않는다(인터넷이 끊긴 때). 이것은 파일도 얼마든지 다시 해 본다.
            drop(l);
            let host = tokio::spawn(async move { tokio::time::sleep(Duration::from_millis(60)).await; moody(tokio::net::TcpListener::bind(at).await.unwrap(), answers).await });
            let r = match what {
                "글" => b.say("7", "안녕", &[]).await.map(|id| assert_eq!(id, "5")).map_err(String::from),
                "파일" => b.send("7", &v, "", Show::Picture).await.map_err(String::from),
                _ => b.fetch(&File { name: "a.jpg".into(), mime: String::new(), size: 0, at: "a".into() }, &dir.join("got")).await,
            };
            assert_eq!((r.is_ok(), host.await.unwrap()), (good, answers.len()), "{what} {answers:?} {r:?}");
        }
        assert_eq!(std::fs::read_to_string(dir.join("got")).unwrap(), "그림");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn 오류_글에_열쇠가_없다() {
        // 아무도 듣지 않는 자리
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        drop(l);
        let b = Bot::at(Kind::Telegram, "12:secret-token", &at).unwrap();
        let e = b.say("7", "x", &[]).await.unwrap_err();
        assert!(!e.text.contains("secret") && !format!("{e:?}").contains("secret"), "{e:?}");
    }
}
