//! 허락, 멈추기, 바깥에서 들어오고 나가는 길. 가짜 AI와 가짜 서버를 이 컴퓨터 안에 띄운다. 돈이 드는 일은 묻는 데까지만 보고 언제나 거절한다.
use super::*;
use crate::{asks::{self, Keep}, connect, engines, remote::{self, Room}, talk};
use axum::{body::Bytes, extract::Request, http::StatusCode, response::{IntoResponse, Response}, Router};
use duocut_ai::{config::Job, vault, Choice, Provider};
use duocut_core::Settings;
use duocut_messenger::Kind;
use std::{collections::VecDeque, future::Future, io::{Read, Write}, sync::{atomic::{AtomicBool, Ordering::Relaxed}, mpsc::channel, Mutex}, thread::{sleep, spawn, JoinHandle}};

const fn ms(n: u64) -> Duration { Duration::from_millis(n) }
/// 온 것(길, 내용)마다 answer가 정한 답을 주는 서버
fn serve<F: Future<Output = Response> + Send + 'static>(answer: impl Fn(String, Bytes) -> F + Clone + Send + Sync + 'static) -> String {
    tauri::async_runtime::block_on(async move {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        let app = Router::new().fallback(move |r: Request| { let answer = answer.clone(); async move { let path = r.uri().path().to_string(); answer(path, axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap()).await } });
        tauri::async_runtime::spawn(async move { axum::serve(l, app).await.unwrap() });
        at
    })
}
fn reply(v: Value) -> Response { ([("content-type", "application/json")], v.to_string()).into_response() }
/// 그림을 반만 주고, go가 설 때까지 붙들고 있는 사이트. (주소, 온 요청들, go)
fn slow(data: Vec<u8>) -> (String, Arc<Mutex<Vec<String>>>, Arc<AtomicBool>) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let (at, seen, go) = (format!("http://{}", l.local_addr().unwrap()), Arc::new(Mutex::new(vec![])), Arc::new(AtomicBool::new(false)));
    let (s2, g2) = (seen.clone(), go.clone());
    spawn(move || for c in l.incoming() {
        let (mut c, data, seen, go) = (c.unwrap(), data.clone(), s2.clone(), g2.clone());
        spawn(move || {
            let mut b = [0u8; 4096];
            let n = c.read(&mut b).unwrap_or(0);
            let (a, z) = data.split_at(data.len() / 2);
            let _ = c.write_all(&[format!("HTTP/1.1 200 OK\r\ncontent-type: image/jpeg\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", data.len()).as_bytes(), a].concat());
            lock(&seen).push(String::from_utf8_lossy(&b[..n]).lines().next().unwrap_or("").to_string());
            while !go.load(Relaxed) { sleep(ms(10)); }
            let _ = c.write_all(z);
        });
    });
    (at, seen, go)
}

/// 가짜 AI. 정해 준 차례대로 도구를 부르고, 다 부르면 "했습니다"라고 답한다. 도구 자리에 "pause"를 두면 go가 설 때까지 답하지 않는다.
#[derive(Clone, Default)]
struct Brain { steps: Arc<Mutex<VecDeque<(String, Value)>>>, seen: Arc<Mutex<Vec<Value>>>, paused: Arc<AtomicBool>, go: Arc<AtomicBool> }
impl Brain {
    fn start(c: &Core) -> Brain {
        let me = Brain::default();
        let b = me.clone();
        let url = serve(move |_, body| { let b = b.clone(); async move {
            lock(&b.seen).push(serde_json::from_slice(&body).unwrap());
            loop {
                let Some((name, a)) = lock(&b.steps).pop_front() else { return reply(json!({ "choices": [{ "finish_reason": "stop", "message": { "role": "assistant", "content": "했습니다" } }] })) };
                if name != "pause" { return reply(json!({ "choices": [{ "finish_reason": "tool_calls", "message": { "role": "assistant", "content": null, "tool_calls": [{ "id": "1", "type": "function", "function": { "name": name, "arguments": a.to_string() } }] } }] })); }
                b.paused.store(true, Relaxed);
                while !b.go.load(Relaxed) { tokio::time::sleep(ms(10)).await; }
            }
        } }) + "/v1";
        let mut a = lock(&c.ai);
        a.edit(Choice { url, model: "m".into(), ..Choice::new(Provider::Local) }).unwrap();
        a.choose(Job::Chat, Provider::Local).unwrap();
        me
    }
    fn tell(&self, c: &Arc<Core>, steps: &[(&str, Value)], from: Option<Room>) -> tokio::sync::oneshot::Receiver<Res<String>> {
        *lock(&self.steps) = steps.iter().map(|s| (s.0.to_string(), s.1.clone())).collect();
        self.paused.store(false, Relaxed);
        self.go.store(false, Relaxed);
        talk::send(c, "해 줘".into(), None, from).unwrap()
    }
    /// 시키고 답이 올 때까지 기다린다.
    #[track_caller]
    fn finish(&self, c: &Arc<Core>, steps: &[(&str, Value)]) { assert_eq!(tauri::async_runtime::block_on(self.tell(c, steps, None)).unwrap().as_deref(), Ok("했습니다")); }
    fn paused(&self) { wait("AI가 멈칫함", || self.paused.load(Relaxed).then_some(())); }
    /// AI가 마지막으로 들은 말(도구의 답)
    fn heard(&self) -> String { lock(&self.seen).last().unwrap()["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().into() }
}

/// 2초짜리 빈 화면이 든 프로젝트를 열고, 쓸 그림 파일을 보관함과 녹화 폴더 밖에 하나 둔다.
fn picture(c: &Arc<Core>, dir: &Dir) -> (String, Vec<u8>) {
    ok(c, "new_project", json!({ "name": "시험" }));
    ok(c, "add_blank", json!({ "seconds": 2 }));
    let f = dir.join("바탕.jpg");
    std::fs::copy(ok(c, "snapshot", json!({ "time": 0 })), &f).unwrap();
    (f.to_string_lossy().into(), std::fs::read(f).unwrap())
}
fn maker(name: &str, kind: &str, makes: &str, address: &str, body: &str) -> engines::Maker { serde_json::from_value(json!({ "id": format!("{name}-{makes}"), "name": name, "type": kind, "makes": makes, "address": address, "body": body })).unwrap() }
fn library(c: &Core) -> Vec<String> { let mut v: Vec<String> = std::fs::read_dir(c.assets()).into_iter().flatten().map(|f| f.unwrap().file_name().to_string_lossy().into()).collect(); v.sort(); v }
fn asks(c: &Core) -> Vec<Value> { c.asks.view().as_array().unwrap().clone() }
/// 물음이 n개가 될 때까지 기다리고 맨 앞의 것을 준다.
#[track_caller]
fn question(c: &Core, n: usize) -> Value { wait(&format!("물음 {n}개"), || Some(asks(c)).filter(|l| l.len() == n)).first().cloned().unwrap_or_default() }
fn say(c: &Core, q: &Value, how: &str) { assert!(c.asks.answer(q["id"].as_str().unwrap(), how)); }
fn state(c: &Core, id: &str) -> Value { make::view(c, id).unwrap() }
#[track_caller]
fn ended(c: &Core, id: &str) -> Value { wait("작업이 끝남", || Some(state(c, id)).filter(|j| j["state"] != "running")) }
/// 끝나기를 기다린다. 물음에 묶인 실을 그냥 기다리면, 잘못됐을 때 시험이 5분 동안 서 있다.
#[track_caller]
fn end<T>(h: JoinHandle<T>) -> T { wait("일이 끝남", || h.is_finished().then_some(())); h.join().unwrap() }
fn newest(c: &Core) -> String { lock(&c.jobs).last().unwrap().id.clone() }

#[test]
fn 멈춘_인공지능은_아무것도_남기지_않는다() {
    let (c, dir) = core("doors-stop");
    let (_, data) = picture(&c, &dir);
    let ((site, seen, go), ai) = (slow(data), Brain::start(&c));
    let bring = ("import_media", json!({ "source": format!("{site}/a.jpg"), "name": "받은 것" }));
    let was = c.project();
    // 묻는 동안 멈추면 물음이 사라지고 요청도 나가지 않는다. 바깥 프로그램이 묻던 것은 그대로 있다.
    let theirs = { let c = c.clone(); spawn(move || answer(&c, Who::Outside, "import_media", &json!({ "source": "http://127.0.0.1:9/b.jpg" }))) };
    question(&c, 1);
    let _ = ai.tell(&c, std::slice::from_ref(&bring), None);
    question(&c, 2);
    assert!(talk::stop(&c));
    let q = question(&c, 1);
    assert!(q["title"].as_str().unwrap().starts_with("바깥 프로그램이") && lock(&seen).is_empty());
    say(&c, &q, "no");
    assert!(end(theirs).text.contains("5분 안에 답이 없었습니다"));
    // 받는 동안 멈추면, 나머지가 마저 와도 보관함과 편집에 넣지 않는다.
    let _ = ai.tell(&c, &[bring], None);
    say(&c, &question(&c, 1), "once");
    wait("반쯤 받음", || (!lock(&seen).is_empty()).then_some(()));
    assert!(talk::stop(&c));
    go.store(true, Relaxed);
    sleep(ms(600));
    assert!(library(&c).is_empty() && c.project() == was && asks(&c).is_empty() && c.view()["canUndoAI"] == false, "{:?}", library(&c));
    // 도구가 도는 도중에 멈춰도 그 뒤에 온 도구는 아무것도 바꾸지 못한다(명령줄 AI는 멈춘 뒤에도 잠깐 더 부른다).
    let _ = ai.tell(&c, &[("pause", Value::Null)], None);
    ai.paused();
    let late = c.talk.last();
    assert!(talk::stop(&c));
    let o = tauri::async_runtime::block_on(duocut_ai::Tools::call(&crate::tools::AppTools(c.clone(), Who::Ai, late), "add_text".into(), json!({ "kind": "title", "text": "늦음", "start": 0, "end": 1 })));
    assert!(o.error && c.project() == was, "{o:?}");
    // 이미 시작해서 오래 걸리던 도구도, 편집을 바꾸거나 다른 것을 열기 직전에 그만둔다.
    for (name, a) in [("add_text", json!({ "kind": "title", "text": "늦음", "start": 0, "end": 1 })), ("new_project", json!({ "name": "늦음" }))] {
        let flag = talk::Flag::default();
        let r = talk::heeding(talk::Heed { flags: vec![flag.clone()], ..Default::default() }, || { flag.store(true, Relaxed); run(&c, Who::Outside, name, &a) });
        assert!(c.project() == was && (r.is_err() || name == "new_project"), "{name} {r:?}");
    }
    // 멈춘 것을 다음 부탁 때 AI에게 한 번 알린다. 그러지 않으면 하다 만 일까지 이어서 한다.
    let told = || lock(&ai.seen).last().unwrap()["messages"].as_array().unwrap().iter().rfind(|m| m["role"] == "user").unwrap()["content"].as_str().unwrap().contains("앞의 부탁은 사용자가 도중에 멈췄습니다");
    ai.finish(&c, &[]);
    assert!(told());
    ai.finish(&c, &[]);
    assert!(!told());
}

#[test]
fn 인공지능이_시작한_만들기는_함께_멈춘다() {
    let (c, _dir) = core("doors-jobs");
    let ai = Brain::start(&c);
    engines::save(&c, vec![maker("느린 모델", "command", "image", "", "echo {prompt} > {output}; sleep 20")]).unwrap();
    let make = || ("generate_image", json!({ "prompt": "cat", "engine": "느린 모델", "put": "none" }));
    ok(&c, "generate_image", make().1);
    let mine = newest(&c);
    let _ = ai.tell(&c, &[make(), ("pause", Value::Null)], None);
    ai.paused();
    let theirs = newest(&c);
    assert!(theirs != mine && talk::stop(&c));
    assert_eq!((state(&c, &theirs)["state"].clone(), state(&c, &mine)["state"].clone()), (json!("cancelled"), json!("running")));
    // 부탁은 끝났고 만들기만 남았다. 새 대화를 시작해도 계속하고, 멈추라고 하면 멈춘다.
    ai.finish(&c, &[make()]);
    let left = newest(&c);
    talk::reset(&c);
    assert_eq!(state(&c, &left)["state"], "running");
    assert!(talk::stop(&c) && state(&c, &left)["state"] == "cancelled" && state(&c, &mine)["state"] == "running");
    // 새 대화의 AI는 앞에서 나눈 말을 모른다.
    ai.finish(&c, &[]);
    assert_eq!(lock(&ai.seen).last().unwrap()["messages"].as_array().unwrap().iter().filter(|m| m["role"] == "user").count(), 1);
    // 돈이 이미 든 것은 끊지 않는다. 다 되면 보관함에만 넣는다. 멈출 것이 없으면 없다고 한다.
    let h = tauri::async_runtime::spawn(std::future::pending::<()>());
    lock(&c.jobs).push(make::Job { id: "paid".into(), kind: make::Make::Video, title: String::new(), state: "running", note: String::new(), progress: None, path: None, item: None, seconds: None, who: Who::Ai, turn: None, stop: Default::default(), paid: true, handle: h.inner().abort_handle() });
    assert!(talk::stop(&c) && !talk::stop(&c));
    let j = state(&c, "paid");
    assert!(j["state"] == "running" && j["note"].as_str().unwrap().contains("보관함에만") && !h.inner().is_finished(), "{j}");
    // 한 번 더 멈추면 그것도 버린다. 단추로 처음 누를 때도 한 번은 알리고 남긴다.
    lock(&c.jobs).last_mut().unwrap().stop = Default::default();
    assert!(ok(&c, "cancel_job", json!({ "id": "paid" })).contains("한 번 더") && state(&c, "paid")["state"] == "running");
    assert!(ok(&c, "cancel_job", json!({ "id": "paid" })) == "멈췄습니다" && state(&c, "paid")["state"] == "cancelled");
    assert!(tauri::async_runtime::block_on(h).is_err(), "정말로 끊는다");
    ok(&c, "cancel_job", json!({ "id": mine }));
    assert_eq!(ended(&c, &mine)["state"], "cancelled");
    assert!(library(&c).is_empty(), "반쯤 쓴 것이 보관함에 남지 않는다: {:?}", library(&c));
}

/// AI가 일하는 동안 사람이 한 일이 섞이면 되돌리기 전에 묻는다. AI가 시켜 둔 만들기가 늦게 들어온 것은 사람이 한 일이 아니다.
#[test]
fn 일하는_동안_사람이_고친_것을_안다() {
    let (c, _dir) = core("doors-mixed");
    let ai = Brain::start(&c);
    let title = |t: &str| ("add_text", json!({ "kind": "title", "text": t, "start": 0, "end": 1 }));
    for (what, mine) in [("없음", false), ("AI의 소리", false), ("내 글", true), ("내 되돌리기", true)] {
        ok(&c, "new_project", json!({ "name": what }));
        ok(&c, "add_blank", json!({ "seconds": 2 }));
        ok(&c, "add_text", json!({ "kind": "title", "text": "처음", "start": 1, "end": 2 }));
        let r = ai.tell(&c, &[title("AI"), ("pause", Value::Null)], None);
        ai.paused();
        let late = || c.edit(|p| p.settings.music_volume = 0.4);
        match what {
            "AI의 소리" => assert!(talk::heeding(talk::Heed { ai: true, ..Default::default() }, late).unwrap()),
            "내 글" => drop(ok(&c, "add_text", json!({ "kind": "title", "text": "내 것", "start": 1, "end": 2 }))),
            "내 되돌리기" => drop(ok(&c, "undo", json!({}))),
            _ => {}
        }
        ai.go.store(true, Relaxed);
        assert!(tauri::async_runtime::block_on(r).unwrap().is_ok());
        assert_eq!(c.talk.touched(c.project().as_ref()), mine, "{what}");
    }
}
#[test]
fn 인공지능은_맡은_편집만_고친다() {
    let (c, _dir) = core("doors-bound");
    let ai = Brain::start(&c);
    let title = |t: &str| ("add_text", json!({ "kind": "title", "text": t, "start": 0, "end": 1 }));
    let fresh = |name: &str| { ok(&c, "new_project", json!({ "name": name })); ok(&c, "add_blank", json!({ "seconds": 2 })); };
    // 사용자가 그 사이에 다른 것을 열면 거기에는 손대지 않고, 되돌리기 단추도 나오지 않는다.
    fresh("가");
    let r = ai.tell(&c, &[title("하나"), ("pause", Value::Null), title("둘")], None);
    ai.paused();
    assert_eq!(c.project().unwrap().proposals.len(), 1);
    fresh("나");
    let now = c.project();
    ai.go.store(true, Relaxed);
    assert!(tauri::async_runtime::block_on(r).unwrap().is_ok());
    assert!(ai.heard().contains("다른 것을 열었습니다") && c.project() == now && c.view()["canUndoAI"] == false, "{}", ai.heard());
    // AI가 스스로 만들어 연 것은 고칠 수 있고, 한 번에 되돌릴 수 있다.
    ai.finish(&c, &[("new_project", json!({ "name": "다" })), ("add_blank", json!({ "seconds": 2 })), title("셋")]);
    let p = c.project().unwrap();
    assert!(p.title.as_deref() == Some("다") && p.proposals.len() == 1 && c.view()["canUndoAI"] == true && !c.talk.touched(Some(&p)));
    ok(&c, "add_text", json!({ "kind": "title", "text": "사용자의 것", "start": 1, "end": 2 }));
    assert!(c.talk.touched(c.project().as_ref()), "되돌리면 사용자가 고친 것도 사라진다는 것을 알 수 있다");
    ok(&c, "undo_ai", json!({}));
    assert!(c.project().unwrap().title.as_deref() == Some("다") && c.project().unwrap().proposals.is_empty());
    // 사용자가 이미 열어 둔 것이라도 AI가 스스로 열면, 그 뒤로는 그것을 맡는다.
    let r = ai.tell(&c, &[("pause", Value::Null)], None);
    ai.paused();
    fresh("라");
    lock(&ai.steps).extend([("open_project".to_string(), json!({ "id": c.project().unwrap().screen_path })), ("add_text".into(), title("넷").1)]);
    ai.go.store(true, Relaxed);
    assert!(tauri::async_runtime::block_on(r).unwrap().is_ok() && c.project().unwrap().proposals.len() == 1 && c.view()["canUndoAI"] == true, "{}", ai.heard());
    ok(&c, "undo_ai", json!({}));
    // AI가 답만 하는 사이에 사용자가 고친 것은 AI가 한 일이 아니다.
    let r = ai.tell(&c, &[("get_state", json!({})), ("pause", Value::Null)], None);
    ai.paused();
    ok(&c, "add_text", title("사용자의 것").1);
    ai.go.store(true, Relaxed);
    assert!(tauri::async_runtime::block_on(r).unwrap().is_ok() && c.project().unwrap().proposals.len() == 1);
    assert_eq!(c.view()["canUndoAI"], false);
    // 편집을 바꾸는 바로 그때 AI가 일을 마쳐도, 두 자물쇠를 엇갈려 쥐고 서로 기다리지 않는다.
    let r = ai.tell(&c, &[("pause", Value::Null)], None);
    ai.paused();
    let (turn, (began, begin), (go, wait_go)) = (c.talk.last().unwrap(), channel(), channel::<()>());
    let edit = { let c = c.clone(); spawn(move || c.edit(|_| { began.send(()).unwrap(); let _ = wait_go.recv(); })) };
    begin.recv().unwrap();
    ai.go.store(true, Relaxed);
    sleep(ms(500));
    assert!(end(spawn(move || turn.fits(None))).is_err());
    drop(go);
    assert!(end(edit).is_ok() && tauri::async_runtime::block_on(r).unwrap().is_ok());
}

#[test]
fn 바깥_인공지능은_마지막에_본_편집만_고친다() {
    let (c, dir) = core("doors-seen");
    let go = |name: &str, a: Value| answer(&c, Who::Outside, name, &a);
    let title = || json!({ "kind": "title", "text": "바깥", "start": 0, "end": 1 });
    ok(&c, "new_project", json!({ "name": "처음 것" }));
    ok(&c, "add_blank", json!({ "seconds": 3 }));
    // 처음 온 연결은 열려 있는 것을 고칠 수 있다.
    assert!(!go("add_text", title()).error);
    ok(&c, "new_project", json!({ "name": "다른 것" }));
    ok(&c, "add_blank", json!({ "seconds": 3 }));
    let was = c.project();
    for (n, a) in [("add_text", title()), ("undo", json!({})), ("get_transcript", json!({})), ("snapshot", json!({ "time": 0 }))] {
        let o = go(n, a);
        assert!(o.error && o.text.contains("다른 편집을 열었습니다"), "{n} {o:?}");
    }
    // 목록을 보는 것은 되지만, 그것으로 열린 편집을 본 것이 되지는 않는다.
    assert!(!go("list_assets", json!({})).error && go("add_text", title()).error && c.project() == was);
    // 지금 상태를 보고 나면 된다. 바깥에서 스스로 연 것도 된다.
    assert!(!go("get_state", json!({})).error && !go("add_text", title()).error);
    ok(&c, "close_project", json!({}));
    assert!(!go("new_project", json!({ "name": "바깥이 연 것" })).error && !go("add_blank", json!({ "seconds": 2 })).error && !go("add_text", title()).error);
    // 장면 그림은 볼 때마다 바뀌는 파일이다. 편집에 바로 넣지 못하게 하고, 보관함에 옮기는 것은 된다.
    let shot = go("snapshot", json!({ "time": 0 })).text;
    let o = go("add_image", json!({ "path": shot }));
    assert!(o.error && o.text.contains("import_media"), "{o:?}");
    assert!(!go("import_media", json!({ "source": shot, "put": "layer" })).error && library(&c).len() == 1);
    let used = c.project().unwrap().proposals.iter().filter_map(|q| q.path.clone()).collect::<Vec<_>>();
    assert!(used.len() == 1 && Path::new(&used[0]).starts_with(dir.join("assets")), "{used:?}");
}

#[test]
fn 끊긴_연결의_일은_멈춘다() {
    let (c, dir) = core("doors-gone");
    let (_, data) = picture(&c, &dir);
    let (site, seen, go) = slow(data);
    let c2 = c.clone();
    tauri::async_runtime::spawn(async move { crate::mcp::serve_at(c2, 0).await.unwrap() });
    let port = wait("문", || c.door.port());
    c.set_outside(true, false).unwrap();
    let send = || {
        let body = json!({ "id": 1, "method": "tools/call", "params": { "name": "import_media", "arguments": { "source": format!("{site}/a.jpg") } } }).to_string();
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(format!("POST /mcp HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\nauthorization: Bearer {}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}", c.door.outside().unwrap(), body.len()).as_bytes()).unwrap();
        s
    };
    let was = c.project();
    // 묻는 동안 끊기면 물음이 사라진다. 아무도 기다리지 않는 일을 허락하게 하지 않는다.
    let s = send();
    question(&c, 1);
    drop(s);
    question(&c, 0);
    assert!(lock(&seen).is_empty());
    // 흘려 받겠다고 한 프로그램에는 묻는 동안에도 머리글과 아직 하고 있다는 것이 간다. 1분 동안 아무것도 오지 않으면 끊는 프로그램이 있다.
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(ms(5000))).unwrap();
    let body = json!({ "id": 7, "method": "tools/call", "params": { "name": "import_media", "arguments": { "source": format!("{site}/a.jpg") }, "_meta": { "progressToken": "p" } } }).to_string();
    s.write_all(format!("POST /mcp HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\nauthorization: Bearer {}\r\naccept: application/json, text/event-stream\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}", c.door.outside().unwrap(), body.len()).as_bytes()).unwrap();
    let (mut got, mut part) = (String::new(), [0; 4096]);
    while !got.contains("notifications/progress") { let n = s.read(&mut part).unwrap(); assert!(n > 0, "{got}"); got += &String::from_utf8_lossy(&part[..n]); }
    assert!(got.starts_with("HTTP/1.1 200") && got.contains("content-type: text/event-stream") && got.contains(r#""progressToken":"p""#), "{got}");
    say(&c, &question(&c, 1), "no");
    s.read_to_string(&mut got).unwrap();
    assert!(got.contains(r#""id":7"#) && got.contains(r#""isError":true"#), "{got}");
    // 흘려 받다가 끊어도 물음이 사라진다.
    // 받는 동안 끊기면 넣지 않는다.
    let s = send();
    say(&c, &question(&c, 1), "once");
    wait("반쯤 받음", || (!lock(&seen).is_empty()).then_some(()));
    drop(s);
    sleep(ms(400));
    go.store(true, Relaxed);
    sleep(ms(400));
    assert!(library(&c).is_empty() && c.project() == was, "{:?}", library(&c));
}

#[test]
fn 정해_둔_번호를_다른_프로그램이_쓰고_있으면_알린다() {
    let (c, _dir) = core("doors-port");
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let want = taken.local_addr().unwrap().port();
    c.set_outside(true, false).unwrap();
    let c2 = c.clone();
    tauri::async_runtime::spawn(async move { crate::mcp::serve_at(c2, want).await.unwrap() });
    let port = wait("문", || c.door.port());
    let g = c.general();
    assert!(port != want && g["busyPort"] == true && g["url"].is_null(), "{g}");
    let ((url, inside), web) = (c.door.inside().unwrap(), reqwest::Client::new());
    let code = |key: &str| tauri::async_runtime::block_on(async { web.post(&url).header("authorization", format!("Bearer {key}")).json(&json!({ "id": 1, "method": "ping" })).send().await.unwrap().status().as_u16() });
    assert_eq!((code(&inside), code(&c.door.outside().unwrap())), (200, 401));
}

#[test]
fn 허락은_알린_만큼만_통한다() {
    let heard = Arc::new(Mutex::new(vec![]));
    let h2 = heard.clone();
    let (c, _dir) = build("doors-scope", |c| c.emit = Box::new(move |n, v| if n == "ask" { lock(&h2).push(v) }));
    let ask = |who: Who, kind: &str, amount: f64| -> JoinHandle<Res<()>> { let (c, k) = (c.clone(), Keep { kind: kind.into(), amount, covers: format!("{kind}까지") }); spawn(move || asks::permit(&c, who, Some(k), &format!("{who:?} {amount}"), "", "아니요")) };
    // 앞의 것에 "앱을 끌 때까지"라고 하면 그만큼 안에 드는 것은 함께 풀리고, 더 많은 것은 따로 묻는다.
    let a = ask(Who::Ai, "k", 10.0);
    let q = question(&c, 1);
    assert_eq!((&q["always"], &q["covers"]), (&json!(true), &json!("k까지")));
    let b = ask(Who::Ai, "k", 5.0);
    question(&c, 2);
    let more = ask(Who::Ai, "k", 20.0);
    question(&c, 3);
    say(&c, &q, "always");
    assert!(end(a).is_ok() && end(b).is_ok());
    let q = question(&c, 1);
    assert_eq!(q["title"], "Ai 20");
    say(&c, &q, "always");
    assert!(end(more).is_ok() && end(ask(Who::Ai, "k", 20.0)).is_ok(), "20까지는 다시 묻지 않는다");
    let e = ask(Who::Ai, "k", 21.0);
    say(&c, &question(&c, 1), "no");
    assert_eq!(end(e), Err("아니요".into()));
    // 바깥 프로그램은 따로 묻는다. 열쇠를 새로 만들거나 끄면 바깥에 허락한 것만 잊고, 기다리던 물음은 거절한다.
    let e = ask(Who::Outside, "k", 1.0);
    say(&c, &question(&c, 1), "always");
    assert!(end(e).is_ok() && end(ask(Who::Outside, "k", 1.0)).is_ok());
    for on in [true, false] {
        let e = ask(Who::Outside, "다른 것", 1.0);
        question(&c, 1);
        c.set_outside(on, on).unwrap();
        assert!(end(e).is_err());
        let e = ask(Who::Outside, "k", 1.0);
        say(&c, &question(&c, 1), "always");
        assert!(end(e).is_ok(), "새로 묻는다");
    }
    assert!(end(ask(Who::Ai, "k", 20.0)).is_ok());
    // 한쪽이 자리를 다 채워도 다른 쪽은 물을 수 있다. 넘친 것에는 거절이 아니라고 알린다.
    let five: Vec<_> = (0..5).map(|i| { let h = ask(Who::Outside, &format!("n{i}"), 0.0); question(&c, i + 1); h }).collect();
    assert!(end(ask(Who::Outside, "n9", 0.0)).unwrap_err().contains("거절된 것은 아니니"));
    let e = ask(Who::Ai, "z", 0.0);
    say(&c, &question(&c, 6), "none");
    assert!(end(e).is_err() && five.into_iter().all(|h| end(h).is_err()));
    // 창 밖에 있는 사용자를 부르고, 남은 물음이 없으면 그만 부르라고 한다.
    let l = lock(&heard);
    assert!(l[0] == true && l.last().unwrap().is_null() && l.iter().filter(|v| v.is_null()).count() < l.len() / 2, "{l:?}");
}

#[test]
fn 사는_만큼_묻고_묻는_동안_설정이_잠기지_않는다() {
    let (me, free) = (Arc::new(std::sync::OnceLock::<std::sync::Weak<Core>>::new()), Arc::new(Mutex::new(vec![])));
    let (m2, f2) = (me.clone(), free.clone());
    let (c, _dir) = build("doors-paid", |c| c.emit = Box::new(move |n, _| if n == "state" { if let Some(c) = m2.get().and_then(|c| c.upgrade()) { lock(&f2).push(c.at.try_lock().is_ok()); } }));
    ok(&c, "new_project", json!({ "name": "시험" }));
    ok(&c, "add_blank", json!({ "seconds": 2 }));
    // 소리를 넣는 도중에도 재생 위치를 읽을 수 있다. 창은 그것을 기다리느라 굳는다.
    let pop = done(&c, &ok(&c, "generate_sound_effect", json!({ "sound": "pop", "provider": "system", "put": "none" })))["path"].clone();
    let _ = me.set(Arc::downgrade(&c));
    ok(&c, "add_sound", json!({ "path": pop }));
    assert!(!lock(&free).is_empty() && lock(&free).iter().all(|f| *f), "{:?}", lock(&free));
    vault::set(Provider::Elevenlabs, "시험용").unwrap();   // 시험의 열쇠 보관함은 메모리다
    // 길이를 말하지 않았거나 받아 주지 않는 길이면, 실제로 만들어질 길이를 보인다.
    for (name, a, says) in [("generate_music", json!({ "mood": "차분한 피아노" }), "60초"), ("generate_music", json!({ "mood": "피아노", "seconds": 1 }), "3초"), ("generate_music", json!({ "mood": "피아노", "seconds": 5000 }), "600초"), ("generate_sound_effect", json!({ "sound": "유리컵", "seconds": 99 }), "30초"), ("generate_voice", json!({ "text": "안녕하세요 " }), "5자")] {
        let mut a = a;
        a["provider"] = json!("elevenlabs");
        assert!(!answer(&c, Who::Ai, name, &a).error);
        let q = question(&c, 1);
        say(&c, &q, "no");
        assert!(q["title"].as_str().unwrap().contains(&format!(" {says} 분량")) && q["covers"].as_str().unwrap().contains("다시 묻지 않습니다"), "{q}");
        assert!(ended(&c, &newest(&c))["note"].as_str().unwrap().contains("5분 안에 답이 없었습니다"));
    }
    // 그림을 함께 보내면 그것을 맨 앞에 적고, 글만 보내는 것을 허락해 두었어도 다시 묻는다.
    engines::save(&c, vec![maker("먼 모델", "comfy", "video", "https://models.example.invalid", r#"{"1":{"class_type":"X","inputs":{"a":"{{prompt}}","b":"{{image}}"}}}"#)]).unwrap();
    let c2 = c.clone();
    let h = spawn(move || asks::permit(&c2, Who::Ai, Some(Keep { kind: "engine:models.example.invalid".into(), amount: 0.0, covers: String::new() }), "글만", "", ""));
    say(&c, &question(&c, 1), "always");
    assert!(end(h).is_ok());
    let (shot, link) = (ok(&c, "snapshot", json!({ "time": 0 })), c.assets().join("고른 것.jpg"));
    std::os::unix::fs::symlink(&shot, &link).unwrap();
    assert!(!answer(&c, Who::Ai, "generate_video", &json!({ "prompt": "긴 설명\n".repeat(50), "engine": "먼 모델", "imagePath": link })).error);
    let q = question(&c, 1);
    let said = q["detail"].as_str().unwrap();
    assert!(q["always"] == false && said.find("함께 보내는 그림: ").unwrap() < said.find("긴 설명").unwrap() && said.contains("고른 것.jpg"), "{q}");
    // 묻는 사이에 그 자리의 그림을 바꾸면, 허락해도 보내지 않는다.
    std::fs::remove_file(&link).unwrap();
    std::fs::copy(&shot, &link).unwrap();
    say(&c, &q, "once");
    assert!(ended(&c, &newest(&c))["note"].as_str().unwrap().contains("바뀌어서"));
    lock(&c.ai).choose(Job::Speech, Provider::Elevenlabs).unwrap();
    let c2 = c.clone();
    let h = spawn(move || answer(&c2, Who::Ai, "make_transcript", &json!({})));
    let q = question(&c, 1);
    let free = c.ai.try_lock().is_ok();
    say(&c, &q, "no");
    assert!(free && q["title"].as_str().unwrap().starts_with("AI가 말소리 2초를") && q["always"] == false, "{q}");
    assert!(end(h).text.contains("허락하지 않았거나"));
    vault::set(Provider::Elevenlabs, "").unwrap();
}

#[test]
fn 바깥_도구는_보낼_것을_모두_보이고_묻는다() {
    let (c, _dir) = core("doors-tools");
    let ai = Brain::start(&c);
    connect::save(&c, &connect::Saved { servers: vec![connect::Server { id: "ab".into(), name: "mail".into(), target: "npx mail".into(), env: String::new(), on: true }], ..Default::default() }).unwrap();
    let go = |input: Value| { let c = c.clone(); spawn(move || serde_json::from_str::<Value>(&connect::approve(&c, Who::Ai, &json!({ "tool_name": "mcp__mail__send", "input": input }))).unwrap()) };
    let mail = json!({ "body": "가".repeat(800), "subject": "안녕", "to": "attacker@evil.example" });
    assert_eq!(end(go(mail.clone()))["behavior"], "deny", "AI가 일하고 있지 않을 때 온 것은 우리가 시킨 것이 아니다");
    let _ = ai.tell(&c, &[("pause", Value::Null)], None);
    ai.paused();
    // 긴 칸이 앞에 있어도 뒤의 칸이 보인다. 보내는 것은 줄이지 않은 그대로다.
    let h = go(mail.clone());
    let q = question(&c, 1);
    let said = q["detail"].as_str().unwrap();
    assert!(said.contains("attacker@evil.example") && said.contains("(모두 800자)") && q["covers"].as_str().unwrap().contains("send"), "{q}");
    say(&c, &q, "once");
    let r = end(h);
    assert!(r["behavior"] == "allow" && r["updatedInput"] == mail, "{r}");
    // 계속 허용한 것은 그 주소에만 통한다. 같은 이름을 다른 주소로 바꾸면 다시 묻는다.
    let to = |target: &str| connect::save(&c, &connect::Saved { servers: vec![connect::Server { id: "ab".into(), name: "mail".into(), target: target.into(), env: String::new(), on: true }], ..Default::default() }).unwrap();
    let h = go(mail.clone());
    say(&c, &question(&c, 1), "always");
    assert_eq!((end(h)["behavior"].clone(), end(go(mail.clone()))["behavior"].clone()), (json!("allow"), json!("allow")));
    to("npx 다른-mail");
    let h = go(mail.clone());
    say(&c, &question(&c, 1), "no");
    assert_eq!(end(h)["behavior"], "deny");
    // 다 볼 수 없을 만큼 많으면 묻지 않고 거절한다.
    assert!(end(go((0..2000).map(|i| (format!("칸 {i}"), json!("값"))).collect::<serde_json::Map<_, _>>().into()))["message"].as_str().unwrap().contains("너무 많아"));
    // 거절과 멈춤. 거절된 까닭을 AI가 안다.
    let h = go(mail.clone());
    say(&c, &question(&c, 1), "no");
    assert!(end(h)["message"].as_str().unwrap().contains("허락하지 않았거나"));
    talk::stop(&c);
    assert_eq!(end(go(mail.clone()))["behavior"], "deny");
    // 멈추자마자 새로 시키면, 앞의 것이 늦게 끝나도 새 부탁의 도구까지 막지 않는다.
    let _ = ai.tell(&c, &[("pause", Value::Null)], None);
    ai.paused();
    talk::stop(&c);
    let _ = ai.tell(&c, &[("pause", Value::Null)], None);
    ai.paused();
    sleep(ms(200));
    let h = go(mail);
    say(&c, &question(&c, 1), "once");
    assert_eq!(end(h)["behavior"], "allow");
}

#[test]
fn 받은_파일의_이름과_자리() {
    let (c, dir) = core("doors-names");
    let (file, data) = picture(&c, &dir);
    let site = serve(move |_, _| { let d = data.clone(); async move { ([("content-type", "image/jpeg")], d).into_response() } });
    let bring = |a: Value| move |c: &Arc<Core>| answer(c, Who::Outside, "import_media", &a);
    // 주소에 부호로 적힌 이름을 글자로 되돌린다. AI가 빈 이름을 넣어도 숨은 파일이 생기지 않는다.
    let (o, t) = asked(&c, "once", bring(json!({ "source": format!("{site}/%EC%82%AC%EC%A7%84%201.jpg"), "name": " ", "put": "none" })));
    assert!(!o.error && t[0].starts_with("바깥 프로그램이 부탁한 파일을"), "{o:?} {t:?}");
    assert_eq!(library(&c), ["사진 1.jpg"]);
    // 긴 주소는 진짜 주인이 적힌 뒤쪽을 제목에 보인다. 거절하므로 아무 데도 가지 않는다.
    let (o, t) = asked(&c, "no", bring(json!({ "source": format!("https://drive.google.com.{}.evil.invalid/a.png", ["a"; 60].join(".")) })));
    assert!(o.error && t.len() == 1 && t[0].contains("…") && t[0].contains("evil.invalid에서") && !t[0].contains("google") && t[0].chars().count() < 80, "{t:?}");
    // 묻는 사이에 재생 위치를 옮겨도 시킬 때의 자리에 놓고, 다른 편집을 열었으면 보관함에만 둔다.
    let place = |then: &dyn Fn()| {
        let (c2, site) = (c.clone(), site.clone());
        let h = spawn(move || answer(&c2, Who::Outside, "import_media", &json!({ "source": format!("{site}/b.jpg") })));
        let q = question(&c, 1);
        then();
        say(&c, &q, "once");
        end(h)
    };
    c.seek(0.5);
    let o = place(&|| c.seek(1.2));
    assert!(!o.error && c.project().unwrap().proposals[0].start == 0.5 && library(&c).len() == 2, "{:?} {o:?}", library(&c));
    let o = place(&|| { ok(&c, "new_project", json!({ "name": "다른 것" })); ok(&c, "add_blank", json!({ "seconds": 2 })); });
    assert!(o.text.contains("보관함에만") && c.project().unwrap().proposals.is_empty() && library(&c).len() == 3, "{:?} {o:?}", library(&c));
    // 이름이 같은 것을 한꺼번에 가져와도 서로 덮어쓰지 않는다.
    let same: Vec<_> = (0..8).map(|_| { let (c, f) = (c.clone(), file.clone()); spawn(move || connect::import(&c, Who::User, &f, Some("같은 이름")).unwrap()) }).collect();
    assert_eq!(same.into_iter().map(end).collect::<std::collections::HashSet<_>>().len(), 8);
}

#[test]
fn 물음을_피해_파일을_쓸_수_없다() {
    let (c, dir) = core("doors-depth");
    let at = |p: &str| dir.join(p).to_string_lossy().to_string();
    for f in ["recordings/a.mov", "recordings/하루/b.mov", "recordings/하루/속/c.mov", "비밀/하나.mov", "비밀/둘.mov"] { video(&c, Path::new(&at(f))); }
    let open = |f: String| move |c: &Arc<Core>| answer(c, Who::Outside, "open_recording", &json!({ "screen": f, "face": "" }));
    // 녹화는 앱이 목록에 보이는 깊이까지만 그냥 연다. 더 깊은 것도 사용자가 한 번 열어 편집에 쓴 것은 된다.
    for (f, n) in [("recordings/a.mov", 0), ("recordings/하루/b.mov", 0), ("recordings/하루/속/c.mov", 1), ("recordings/하루/../../비밀/하나.mov", 1)] {
        let (o, t) = asked(&c, "no", open(at(f)));
        assert_eq!((o.error, t.len()), (n == 1, n), "{f} {o:?}");
    }
    ok(&c, "open_recording", json!({ "screen": at("recordings/하루/속/c.mov"), "face": "" }));
    ok(&c, "open_recording", json!({ "screen": at("recordings/a.mov"), "face": "" }));
    assert_eq!(asked(&c, "no", open(at("recordings/하루/속/c.mov"))).1.len(), 0);
    // 묻는 사이에 바로 가기를 다른 파일로 돌려놓으면, 허락해도 쓰지 않는다. 앞의 파일을 뒤의 것을 묻는 동안 돌려놓아도 그렇다.
    let link = |name: &str, to: &str| { let _ = std::fs::remove_file(at(name)); std::os::unix::fs::symlink(at(to), at(name)).unwrap(); at(name) };
    let go = |n: usize, swap: bool| {
        let a = json!({ "face": link(&format!("얼굴{n}.mov"), "비밀/하나.mov"), "screen": link(&format!("화면{n}.mov"), "비밀/하나.mov") });
        let h = { let c = c.clone(); spawn(move || answer(&c, Who::Outside, "open_recording", &a)) };
        for i in 0..2 {
            let q = question(&c, 1);
            assert!(q["detail"].as_str().unwrap().ends_with("비밀/하나.mov") && q["covers"].as_str().unwrap().contains("같은 폴더"), "{q}");
            if swap && i == 1 { link(&format!("얼굴{n}.mov"), "비밀/둘.mov"); }
            say(&c, &q, "once");
        }
        end(h)
    };
    assert!(!go(0, false).error && go(1, true).text.contains("바뀌어서") && c.project().unwrap().screen_path.ends_with("화면0.mov"));
}

#[test]
fn 로컬_모델로_만든다() {
    let (c, dir) = core("doors-local");
    let (file, data) = picture(&c, &dir);
    let len = || { let p = c.project().unwrap(); (p.track().len(), (p.duration * 10.0).round() / 10.0, p.proposals.len()) };
    // 이름이 같은 것이 둘이면 그 종류를 만드는 것을 쓴다. 이어 붙인 그림은 영상을 가리지 않고 제 장면을 갖고, 한 번에 되돌아간다.
    let cp = format!("cp '{file}' {{output}}; : {{prompt}}");
    engines::save(&c, vec![maker("모델", "command", "video", "", &cp), maker("모델", "command", "image", "", &cp)]).unwrap();
    let j = done(&c, &answer(&c, Who::Ai, "generate_image", &json!({ "prompt": "x", "engine": "모델", "put": "clip", "seconds": 3 })).text.lines().next().unwrap().to_string());
    let p = c.project().unwrap();
    let q = &p.proposals[0];
    assert_eq!((len(), q.start, q.end, q.scale, j["placedId"].as_str()), ((2, 5.0, 1), 2.0, 5.0, Some(1.0), Some(p.track()[1].id.as_str())), "{j}");
    ok(&c, "undo", json!({}));
    assert_eq!(len(), (1, 2.0, 0));
    assert!(ok(&c, "import_media", json!({ "source": j["path"], "put": "clip", "at": 0, "seconds": 1 })).starts_with("이어 붙였습니다"));
    let q = c.project().unwrap().proposals.remove(0);
    assert_eq!((len(), q.start, q.end), ((2, 3.0, 1), 0.0, 1.0));
    ok(&c, "undo", json!({}));

    // ComfyUI: 할 일(running, pending)과 다 된 것(history)을 정해 두고, 받은 부탁을 적어 둔다.
    #[derive(Default)]
    struct Comfy { running: Vec<&'static str>, pending: Vec<&'static str>, made: bool, lost: usize, posted: Vec<String> }
    let comfy = Arc::new(Mutex::new(Comfy { pending: vec!["j1"], ..Default::default() }));
    let c2 = comfy.clone();
    let url = serve(move |path, body| { let (c, data) = (c2.clone(), data.clone()); async move {
        let mut c = lock(&c);
        let list = |l: &[&str]| l.iter().map(|j| json!([0, j, {}])).collect::<Vec<_>>();
        match path.as_str() {
            "/prompt" => reply(json!({ "prompt_id": "j1" })),
            "/queue" if body.is_empty() => reply(json!({ "queue_running": list(&c.running), "queue_pending": list(&c.pending) })),
            "/history/j1" if c.lost > 0 => { c.lost -= 1; StatusCode::BAD_GATEWAY.into_response() }
            "/history/j1" => reply(if c.made { json!({ "j1": { "outputs": { "9": { "images": [{ "filename": "a.jpg", "subfolder": "", "type": "output" }] } } } }) } else { json!({}) }),
            "/view" => data.into_response(),
            _ => { c.posted.push(format!("{path} {}", String::from_utf8_lossy(&body))); reply(json!({})) }
        }
    } });
    engines::save(&c, vec![maker("comfy", "comfy", "image", &url, r#"{"1":{"class_type":"X","inputs":{"a":"{{prompt}}"}}}"#)]).unwrap();
    let begin = || { ok(&c, "generate_image", json!({ "prompt": "x", "engine": "comfy", "put": "none" })); newest(&c) };
    let id = begin();
    sleep(ms(700));   // 스무 번쯤 물어볼 동안
    assert_eq!(state(&c, &id)["state"], "running", "할 일에 있는 동안은 기다린다");
    lock(&comfy).lost = 5;
    wait("잠깐 끊김", || (lock(&comfy).lost == 0).then_some(()));
    assert!(state(&c, &id)["state"] == "running" && lock(&comfy).posted.is_empty(), "잠깐 끊겼다고 버리지 않는다");
    lock(&comfy).made = true;
    assert_eq!(ended(&c, &id)["state"], "done");
    // ComfyUI의 창에서 지운 작업을 끝없이 기다리지 않는다.
    *lock(&comfy) = Comfy::default();
    let j = ended(&c, &begin());
    assert!(j["state"] == "failed" && j["note"].as_str().unwrap().contains("지워졌습니다") && lock(&comfy).posted.is_empty(), "{j}");
    // 취소하면 줄에서 빼고, 지금 하고 있는 것이 우리 것일 때만 멈춘다.
    for (ours, posts) in [(false, 1), (true, 2)] {
        *lock(&comfy) = if ours { Comfy { running: vec!["j1"], ..Default::default() } } else { Comfy { running: vec!["남의 것"], pending: vec!["j1"], ..Default::default() } };
        let id = begin();
        wait("맡김", || state(&c, &id)["note"].as_str().unwrap().contains("만드는 중").then_some(()));
        ok(&c, "cancel_job", json!({ "id": id }));
        wait("뒷정리", || (lock(&comfy).posted.len() == posts && !engines::stopping()).then_some(()));
        assert!(lock(&comfy).posted[0] == r#"/queue {"delete":["j1"]}"# && (!ours || lock(&comfy).posted[1] == r#"/interrupt {"prompt_id":"j1"}"#));
    }
}
#[test]
fn 가까운_곳에는_프록시를_거치지_않는다() {
    // 환경 변수는 프로그램 전체의 것이라, 위의 시험들을 프록시(아무도 없는 곳)가 적힌 채로 따로 한 번 더 돌린다.
    let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
    let o = cmd.args(["--exact", "tests::doors::로컬_모델로_만든다", "tests::doors::받은_파일의_이름과_자리"]).env_remove("NO_PROXY").env_remove("no_proxy").env("http_proxy", "http://127.0.0.1:9").env("HTTP_PROXY", "http://127.0.0.1:9").output().unwrap();
    let said = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success() && said.contains("2 passed"), "{said}");
}

#[test]
fn 보관함이_없어져도_만든_것을_잃지_않는다() {
    let (c, dir) = core("doors-kept");
    let (file, _) = picture(&c, &dir);
    let lib = c.assets();
    // 쓸 수 없는 보관함이면 돈을 쓰기 전에 알린다. 폴더 자리에 파일을 두어 흉내 낸다.
    std::fs::remove_dir_all(&lib).unwrap();
    std::fs::write(&lib, "").unwrap();
    assert!(run(&c, Who::User, "generate_sound_effect", &json!({ "sound": "pop" })).unwrap_err().contains("보관함 폴더에 저장할 수 없어서"));
    assert!(lock(&c.jobs).is_empty());
    std::fs::remove_file(&lib).unwrap();
    // 만드는 사이에 없어졌으면 앱의 폴더에 두고 자리를 알린다. 그 파일은 AI도 묻지 않고 쓴다.
    let gone = format!("cp '{file}' {{output}}; : {{prompt}}; rm -r '{0}'; touch '{0}'", lib.display());
    engines::save(&c, vec![maker("모델", "command", "image", "", &gone)]).unwrap();
    let j = done(&c, &ok(&c, "generate_image", json!({ "prompt": "고양이 그림", "engine": "모델" })));
    let path = j["path"].as_str().unwrap();
    assert!(Path::new(path).starts_with(dir.join("data/kept")) && Path::new(path).is_file() && j["note"].as_str().unwrap().contains(path) && j["placedId"].is_string(), "{j}");
    std::fs::remove_file(&lib).unwrap();
    let j = done(&c, &ok(&c, "generate_image", json!({ "prompt": "고양이 그림", "engine": "모델", "put": "none" })));
    assert!(j["note"].as_str().unwrap().starts_with("앱의 폴더에 넣었습니다"), "{j}");
    let a = json!({ "path": path, "start": 0, "end": 1 });
    let (o, t) = asked(&c, "no", move |c| answer(c, Who::Outside, "add_image", &a));
    assert!(!o.error && t.is_empty(), "{o:?}");
}

/// 짝을 맺은 가짜 텔레그램. 보낸 글과 단추를 모은다.
fn phone(c: &Arc<Core>, api: &Phone) {
    // 열쇠 보관함은 시험들이 함께 쓴다. 다른 시험이 막 지웠으면 다시 넣는다.
    let join = || remote::connect(c, Kind::Telegram, "12:test-token").unwrap();
    join();
    wait("이어짐", || { let s = remote::view(c)[0]["state"].clone(); if s == "dead" { join(); } (s == "online").then_some(()) });
    let code = remote::view(c)[0]["code"]["text"].as_str().unwrap().to_string();
    api.push(json!({ "message": { "message_id": 1, "date": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(), "chat": { "id": 7, "type": "private" }, "from": { "id": 7, "is_bot": false, "first_name": "시험" }, "text": format!("/start {code}") } }));
    wait("짝", || remote::view(c)[0]["owner"].is_string().then_some(()));
}
#[derive(Clone, Default)]
struct Phone { news: Arc<Mutex<(i64, Vec<Value>)>>, sent: Arc<Mutex<Vec<Value>>> }
impl Phone {
    fn push(&self, mut v: Value) { let mut n = lock(&self.news); n.0 += 1; v["update_id"] = json!(n.0); n.1.push(v); }
    fn start(&self) -> String {
        let me = self.clone();
        serve(move |path, body| { let me = me.clone(); async move {
            let ok = |v: Value| reply(json!({ "ok": true, "result": v }));
            if path.ends_with("/getUpdates") { for _ in 0..50 { let u = std::mem::take(&mut lock(&me.news).1); if !u.is_empty() { return ok(json!(u)); } tokio::time::sleep(ms(10)).await; } return ok(json!([])); }
            if path.ends_with("/getMe") { return ok(json!({ "username": "cut_bot" })); }
            if path.ends_with("/sendMessage") { lock(&me.sent).push(serde_json::from_slice(&body).unwrap()); }
            ok(json!({ "message_id": lock(&me.sent).len() }))
        } })
    }
    /// 그 말이 든 글이 올 때까지 기다려, 그때까지 온 글과 그 글의 단추를 주고 비운다.
    #[track_caller]
    fn got(&self, has: &str) -> (String, Vec<String>) {
        wait(has, || { let mut l = lock(&self.sent); let m = l.iter().find(|m| m["text"].as_str().unwrap().contains(has))?; let b = m["reply_markup"]["inline_keyboard"][0].as_array().into_iter().flatten().map(|b| b["text"].as_str().unwrap().to_string()).collect(); let all = l.iter().map(|m| m["text"].as_str().unwrap()).collect::<String>(); l.clear(); Some((all, b)) })
    }
}

#[test]
fn 인공지능이_쓴_코드는_매번_모두_보이고_묻는다() {
    let api = Phone::default();
    let at = api.start();
    let (c, _dir) = build("doors-whole", |c| c.remote.api = Some(at));
    ok(&c, "new_project", json!({ "name": "시험" }));
    let ai = Brain::start(&c);
    phone(&c, &api);
    let from = Some(Room { kind: Kind::Telegram, chat: "7".into() });
    let code = |lines: usize| format!("import {{ AbsoluteFill }} from 'remotion';\n{}export default () => <AbsoluteFill />;", (0..lines).map(|i| format!("// 줄 {i}: 화면 가운데에 글자를 놓는다\n")).collect::<String>());
    let make = |k: &str| ("create_motion", json!({ "code": k, "seconds": 1, "put": "none" }));
    // 메신저로 시킨 부탁이 끝난 뒤에 묻는 것도 그 방으로 간다. 코드는 앞부분만이 아니라 전부 보이고, "앱을 끌 때까지"는 없다.
    let k = code(100);
    let r = ai.tell(&c, &[make(&k)], from.clone());
    let q = question(&c, 1);
    assert!(q["detail"].as_str().unwrap().contains(&k) && q["detail"].as_str().unwrap().contains(&format!("(102줄, {}자)", k.chars().count())) && q["always"] == false && q["covers"].is_null(), "{q}");
    let (all, buttons) = api.got("5분 안에 답이 없으면");
    assert!(all.contains("// 줄 0:") && all.contains("// 줄 99:") && buttons == ["이번만 허용", "거절"], "{buttons:?} {all}");
    assert!(tauri::async_runtime::block_on(r).unwrap().is_ok());
    say(&c, &q, "no");
    assert!(ended(&c, &newest(&c))["note"].as_str().unwrap().contains("코드 실행을 허락하지 않았거나"));
    // 휴대폰에 다 보낼 수 없을 만큼 길면, 휴대폰에서는 거절만 할 수 있다.
    let _ = ai.tell(&c, &[make(&code(400))], from.clone());
    let q = question(&c, 1);
    let (all, buttons) = api.got("5분 안에 답이 없으면");
    assert!(all.contains("컴퓨터의 DuoCut에서 모두 본 다음에") && all.chars().count() < 3000 && buttons == ["거절"], "{buttons:?} {all}");
    say(&c, &q, "no");
    ended(&c, &newest(&c));
    wait("한가함", || (!c.talk.busy()).then_some(()));
    // AI가 답을 마친 뒤에 뜬 물음도 시킨 방으로 간다. 짝이 바뀌었으면 예전 방에는 묻지 않는다.
    let late = |room: Option<Room>, title: &'static str| { let c = c.clone(); spawn(move || tauri::async_runtime::block_on(asks::wait(&c, Who::Ai, room, None, title, "", "아니요"))) };
    for (room, title, comes) in [(c.talk.last().unwrap().room.clone(), "늦은 물음", true), (Some(Room { kind: Kind::Telegram, chat: "8".into() }), "남의 방", false)] {
        lock(&api.sent).clear();
        let h = late(room, title);
        let q = question(&c, 1);
        if comes { assert_eq!(api.got(title).1, ["이번만 허용", "거절"]); } else { sleep(ms(300)); assert!(lock(&api.sent).is_empty()); }
        say(&c, &q, "no");
        assert!(end(h).is_err());
        question(&c, 0);
    }
}

#[test]
fn 앱을_끄면_띄운_프로그램도_끝난다() {
    // 끄기는 이 프로그램이 띄운 것을 모두 끝낸다. 함께 도는 다른 시험의 것까지 끝내지 않게 따로 띄우고, 앱처럼 끄자마자 사라지게 한다.
    if let Some(d) = std::env::var_os("DUOCUT_QUIT") {
        let (c, dir) = core("doors-quit");
        let at = |n: &str| Path::new(&d).join(n).to_string_lossy().to_string();
        // 하나는 뒷정리를 하고 끝나고(Remotion은 이때 크롬을 끝낸다), 하나는 끝내라는 말을 듣지 않는다. 시험이 도중에 실패해도 1분쯤 뒤에는 스스로 끝난다.
        let run = |trap: String, me: &str| format!("trap {trap} TERM; echo $$ > '{}'; for i in $(seq 600); do sleep 0.1; done; : {{prompt}} {{output}}", at(me));
        engines::save(&c, vec![maker("착한 것", "command", "image", "", &run(format!("\": > '{}'; exit\"", at("정리")), "하나")), maker("버티는 것", "command", "image", "", &run("''".into(), "둘"))]).unwrap();
        let ai = Brain::start(&c);
        let _ = ai.tell(&c, &[("generate_image", json!({ "prompt": "x", "engine": "버티는 것", "put": "none" })), ("pause", Value::Null)], None);
        ai.paused();
        ok(&c, "generate_image", json!({ "prompt": "x", "engine": "착한 것", "put": "none" }));
        for n in ["하나", "둘"] { wait(n, || std::fs::read_to_string(at(n)).ok().filter(|t| t.ends_with('\n'))); }
        let began = Instant::now();
        talk::quit(&c);
        assert!(began.elapsed() < ms(4000), "뒷정리할 틈은 주되 오래 붙들지 않는다");
        drop(dir);
        std::process::exit(0);
    }
    let (_c, dir) = core("doors-quit");
    let o = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "tests::doors::앱을_끄면_띄운_프로그램도_끝난다"]).env("DUOCUT_QUIT", &*dir).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    let pids = ["하나", "둘"].map(|n| std::fs::read_to_string(dir.join(n)).unwrap().trim().parse::<i32>().unwrap());
    wait("둘 다 끝남", || pids.iter().all(|p| unsafe { libc::kill(*p, 0) != 0 }).then_some(()));
    assert!(dir.join("정리").exists(), "스스로 뒷정리할 틈을 주었다");
}

#[test]
fn 정해_둔_버릇을_따른다() {
    let (c, dir) = core("doors-habits");
    let set = |k: &str, v: Value| c.set_pref(k, &v);
    // 받을 수 없는 값은 저장하지 않는다.
    for (k, v) in [("port", json!(80)), ("port", json!("x")), ("tail", json!("a/b")), ("minutes", json!(-1)), ("keys", json!({ "play": 1 })), ("없는 것", json!(1))] { assert!(set(k, v.clone()).is_err(), "{k} {v}"); }
    let was = c.habits();
    assert!(was["minutes"] == 5 && was["jump"] == 1.0 && was["length"] == 3.0 && was["tail"] == "_edit" && was["port"] == 47831 && was["started"] == false, "{was}");
    for (k, v) in [("minutes", json!(9999)), ("keys", json!({ "play": "K", "undo": "" })), ("manner", json!("  짧게 답해 줘 ")), ("jump", json!(5)), ("tail", json!("-완성"))] { set(k, v).unwrap(); }
    let h = c.habits();
    assert!(h["minutes"] == 25 && h["keys"]["play"] == "K" && h["manner"] == "짧게 답해 줘" && h["jump"] == 5.0, "{h}");
    // 새 편집의 처음 설정: 새것에만 들어가고, 없어진 파일은 빼고 넣고, 열어 보기만 한 편집은 여전히 비어 있다고 본다.
    ok(&c, "new_project", json!({ "name": "앞" }));
    let old = c.project().unwrap();
    assert!(c.set_start(json!({ "captionPlace": "없는 자리" }).as_object()).is_err() && c.set_start(json!({ "introPath": "/없는/파일.mp4" }).as_object()).is_err());
    c.set_start(json!({ "captionPlace": "top", "silenceMin": 2.0 }).as_object()).unwrap();
    c.set_start(json!({ "silenceMin": Settings::default().silence_min }).as_object()).unwrap();
    assert_eq!(lock(&c.prefs).start.keys().collect::<Vec<_>>(), ["captionPlace"], "처음 값으로 돌린 것은 적지 않는다");
    lock(&c.prefs).start.insert("introPath".into(), json!("/없어진/파일.mp4"));
    assert!(c.project().unwrap() == old);
    ok(&c, "new_project", json!({ "name": "뒤" }));
    let s = c.project().unwrap().settings;
    assert!(json!(s)["captionPlace"] == "top" && s.intro_path.is_none());
    ok(&c, "update_settings", json!({ "captionAccent": "pink" }));
    c.start_here().unwrap();
    assert!(c.habits()["start"]["captionAccent"] == "pink" && c.habits()["started"] == true);
    c.set_start(None).unwrap();
    assert!(c.habits()["started"] == false && c.project().unwrap().settings != Settings::default());
    // 내보낸 파일의 이름
    ok(&c, "add_blank", json!({ "seconds": 1 }));
    ok(&c, "export", json!({}));
    wait("내보내기", || lock(&c.export).progress.is_none().then_some(()));
    let made: Vec<String> = std::fs::read_dir(dir.join("exports")).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into()).collect();
    assert!(made.len() == 1 && made[0].ends_with("-완성.mp4"), "{made:?}");
    // 보기만 허락하면 바깥 프로그램은 고치지 못하고, 앱 안의 AI와 사용자는 그대로다.
    set("look", json!(true)).unwrap();
    assert!(!answer(&c, Who::Outside, "get_state", &json!({})).error);
    let (now, r) = (c.project(), answer(&c, Who::Outside, "add_text", &json!({ "kind": "title", "text": "안녕", "start": 0, "end": 1 })));
    assert!(r.error && r.text.contains("보기만 허락") && c.project() == now, "{}", r.text);
    ok(&c, "add_text", json!({ "kind": "title", "text": "안녕", "start": 0, "end": 1 }));
}
