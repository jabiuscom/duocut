//! OpenAI와 같은 말(chat/completions)을 쓰는 서비스: OpenAI, Gemini, Ollama·LM Studio 등.
use crate::{config::Provider, vault, Ask, Choice, Res, TOO_LONG, TURNS};
use serde_json::{json, Value};

/// 열쇠는 정해진 회사 주소로만 보낸다. 직접 적은 주소(Local)에는 보내지 않는다.
fn target(c: &Choice) -> Res<(String, Option<String>)> {
    Ok(match c.provider {
        Provider::Openai => ("https://api.openai.com/v1".into(), Some(vault::key(c.provider)?)),
        Provider::Gemini => ("https://generativelanguage.googleapis.com/v1beta/openai".into(), Some(vault::key(c.provider)?)),
        _ => { crate::check_url(&c.url)?; (c.url.trim().trim_end_matches('/').into(), None) }
    })
}
async fn send(r: reqwest::RequestBuilder, key: Option<String>) -> Res<Value> {
    let r = if let Some(k) = key { r.bearer_auth(k) } else { r };
    let r = r.send().await.map_err(|e| if e.is_connect() { format!("연결하지 못했습니다. 주소가 맞는지, 모델 프로그램이 켜져 있는지 확인해 주세요.{}", crate::OTHER_MACHINE) } else { format!("연결 오류: {}", e.without_url()) })?;
    let code = r.status();
    let body = r.text().await.map_err(|e| format!("답을 읽지 못했습니다: {}", e.without_url()))?;
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    if code.is_success() { return if v.is_null() { Err("알아볼 수 없는 답이 왔습니다".into()) } else { Ok(v) }; }
    let e = if v.is_array() { &v[0]["error"] } else { &v["error"] };
    let why = e["message"].as_str().or(e.as_str()).map(String::from).unwrap_or(body).chars().take(300).collect::<String>();
    Err(format!("오류 {}{}: {why}", code.as_u16(), match code.as_u16() { 401 | 403 => " (API 키를 확인해 주세요)", 429 => " (한도를 넘었거나 잔액이 없습니다)", _ => "" }))
}
fn http(c: &Choice) -> reqwest::Client {
    let b = reqwest::Client::builder().timeout(std::time::Duration::from_secs(900)).redirect(reqwest::redirect::Policy::none());
    // http로 적은 내 컴퓨터의 모델에는 프록시를 거치지 않고 곧장 붙는다. 거치면 붙지 못하거나, 편집 내용이 프록시로 나간다.
    let b = if c.provider == Provider::Local && !c.url.trim().to_lowercase().starts_with("https:") { b.no_proxy() } else { b };
    b.build().unwrap()
}

pub async fn models(c: &Choice) -> Res<Vec<String>> {
    let (base, key) = target(c)?;
    let v = send(http(c).get(format!("{base}/models")), key).await?;
    let mut out: Vec<String> = v["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str()).map(|s| s.trim_start_matches("models/").to_string()).collect();
    out.sort();
    // 말로 편집할 수 없는 것(그림, 목소리, 찾기용)은 뺀다. 다 빠지면 이름이 다른 것이니 그대로 보여 준다.
    let talk: Vec<String> = out.iter().filter(|m| talks(m)).cloned().collect();
    Ok(if talk.is_empty() { out } else { talk })
}
fn talks(model: &str) -> bool { let m = model.to_lowercase(); !["embed", "tts", "whisper", "image", "imagen", "audio", "realtime", "transcribe", "moderation", "dall-e", "sora", "veo"].iter().any(|k| m.contains(k)) }

pub async fn run(c: &Choice, history: &mut Vec<Value>, q: Ask<'_>) -> Res<String> {
    let (base, key) = target(c)?;
    let http = http(c);
    let tools: Vec<Value> = q.tools.list().into_iter().map(|t| json!({ "type": "function", "function": { "name": t.name, "description": t.description, "parameters": t.schema } })).collect();
    let start = history.len();
    history.push(json!({ "role": "user", "content": q.message() }));
    let r = async {
        for _ in 0..TURNS {
            let mut messages = vec![json!({ "role": "system", "content": q.system })];
            messages.extend(history.iter().cloned());
            let mut body = json!({ "model": c.model, "messages": messages, "tools": tools });
            // 적지 않으면 프로젝트의 설정에 따라 대본과 장면 그림이 OpenAI의 기록 화면에 쌓일 수 있다. 다른 서버는 이 칸을 모를 수 있어 넣지 않는다.
            if c.provider == Provider::Openai { body["store"] = json!(false); }
            let v = send(http.post(format!("{base}/chat/completions")).json(&body), key.clone()).await?;
            let choice = &v["choices"][0];
            let m = &choice["message"];
            if m.is_null() { return Err("답이 비어 있습니다".to_string()); }
            match choice["finish_reason"].as_str() {
                Some("length") => return Err("답이 너무 길어 끊겼습니다. 나눠서 시켜 주세요.".into()),
                Some("content_filter") => return Err("AI가 이 요청에 답하지 않았습니다.".into()),
                _ => {}
            }
            let calls = m["tool_calls"].as_array().cloned().unwrap_or_default();
            if calls.is_empty() { history.push(m.clone()); return Ok(m["content"].as_str().unwrap_or("").trim().to_string()); }
            // 도구를 부른 말과 그 답은 다 모아서 한꺼번에 넣는다. 도중에 멈추면(취소) 답 없는 부름만 남아, 그 뒤의 부탁이 모두 오류가 난다.
            let (mut turn, mut pictures) = (vec![m.clone()], vec![]);
            for t in calls {
                let name = t["function"]["name"].as_str().unwrap_or("").to_string();
                (q.on_step)(&name);
                let raw = &t["function"]["arguments"];
                let args = match raw { Value::String(s) if s.trim().is_empty() => Ok(json!({})), Value::String(s) => serde_json::from_str(s), v => Ok(v.clone()) };
                let text = match args {
                    Ok(a) => { let o = q.tools.call(name, a).await; pictures.extend(o.image); if o.error { format!("오류: {}", o.text) } else { o.text } }
                    Err(e) => format!("오류: 도구에 준 값이 올바른 JSON이 아닙니다 ({e})"),
                };
                turn.push(json!({ "role": "tool", "tool_call_id": t["id"], "content": text }));
            }
            // 도구 답에는 그림을 넣을 수 없어 바로 뒤에 따로 보여 준다.
            for (mime, data) in pictures { turn.push(json!({ "role": "user", "content": [{ "type": "text", "text": "방금 도구가 만든 장면" }, { "type": "image_url", "image_url": { "url": format!("data:{mime};base64,{data}") } }] })); }
            history.extend(turn);
        }
        Err(format!("{TOO_LONG} 나눠서 시켜 주세요."))
    }.await;
    r.map_err(|e| crate::drop_half(history, start, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ToolDef, ToolOut, Tools};
    use std::{io::{Read, Write}, sync::{Arc, Mutex}};
    struct Fake;
    impl Tools for Fake {
        fn list(&self) -> Vec<ToolDef> { vec![ToolDef { name: "undo".into(), description: "되돌린다".into(), schema: json!({ "type": "object", "properties": {} }) }] }
        fn call(&self, _: String, _: Value) -> std::pin::Pin<Box<dyn std::future::Future<Output = ToolOut> + Send + '_>> { Box::pin(async { ToolOut { text: "됨".into(), ..Default::default() } }) }
    }
    /// 정해 둔 답을 차례로 돌려주는 가짜 모델 서버. 받은 요청은 모아 둔다.
    fn server(answers: Vec<(u16, Value)>) -> (String, Arc<Mutex<Vec<String>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (url, seen) = (format!("http://{}/v1", l.local_addr().unwrap()), Arc::new(Mutex::new(vec![])));
        let s = seen.clone();
        std::thread::spawn(move || for (code, a) in answers {
            let (mut c, _) = l.accept().unwrap();
            let (mut buf, mut b) = (vec![], [0u8; 65536]);
            loop {
                let n = c.read(&mut b).unwrap(); buf.extend(&b[..n]);
                let t = String::from_utf8_lossy(&buf).to_string();
                let Some(i) = t.find("\r\n\r\n") else { continue };
                let len = t[..i].to_lowercase().lines().find_map(|l| l.strip_prefix("content-length: ").and_then(|v| v.parse::<usize>().ok())).unwrap_or(0);
                if buf.len() >= i + 4 + len { s.lock().unwrap().push(t); break; }
            }
            let a = a.to_string();
            write!(c, "HTTP/1.1 {code} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{a}", a.len()).unwrap();
        });
        (url, seen)
    }
    fn ask<'a>(step: &'a (dyn Fn(&str) + Send + Sync)) -> Ask<'a> { Ask { system: "편집", context: "", text: "되돌려", tools: Arc::new(Fake), mcp_url: "", mcp_key: "", dir: std::path::Path::new("."), on_step: step, links: Default::default() } }

    #[tokio::test]
    async fn 도구를_쓰고_답한다_그리고_오류면_대화를_되돌린다() {
        let (url, seen) = server(vec![
            (200, json!({ "data": [{ "id": "models/b" }, { "id": "a" }] })),
            (200, json!({ "choices": [{ "finish_reason": "tool_calls", "message": { "role": "assistant", "content": null, "tool_calls": [{ "id": "1", "type": "function", "function": { "name": "undo", "arguments": "" } }] } }] })),
            (200, json!({ "choices": [{ "finish_reason": "stop", "message": { "role": "assistant", "content": "되돌렸습니다" } }] })),
            (429, json!({ "error": { "message": "한도" } })),
        ]);
        let c = Choice { provider: Provider::Local, model: "m".into(), url };
        assert_eq!(models(&c).await.unwrap(), ["a", "b"]);
        let mut h = vec![];
        assert_eq!(run(&c, &mut h, ask(&|_| {})).await.unwrap(), "되돌렸습니다");
        assert_eq!(h.len(), 4);
        assert!(run(&c, &mut h, ask(&|_| {})).await.unwrap_err().contains("한도"));
        assert_eq!(h.len(), 4);
        assert!(seen.lock().unwrap().iter().all(|r| !r.to_lowercase().contains("authorization")), "직접 적은 주소에는 열쇠를 보내지 않는다");
    }
    #[test]
    fn 내_컴퓨터의_모델에는_프록시를_거치지_않는다() {
        // 환경 변수는 프로그램 전체의 것이다. 그래서 바로 위의 시험을 프록시(아무도 없는 곳)가 적힌 채로 따로 한 번 더 돌린다.
        let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
        let o = cmd.args(["--exact", "compat::tests::도구를_쓰고_답한다_그리고_오류면_대화를_되돌린다"]).env_remove("NO_PROXY").env_remove("no_proxy").env("http_proxy", "http://127.0.0.1:9").env("HTTP_PROXY", "http://127.0.0.1:9").output().unwrap();
        let said = String::from_utf8_lossy(&o.stdout);
        assert!(o.status.success() && said.contains("1 passed"), "{said}");
    }

    /// 부르면 끝나지 않는 도구
    struct Stuck(tokio::sync::Notify);
    impl Tools for Stuck {
        fn list(&self) -> Vec<ToolDef> { Fake.list() }
        fn call(&self, _: String, _: Value) -> std::pin::Pin<Box<dyn std::future::Future<Output = ToolOut> + Send + '_>> { Box::pin(async { self.0.notify_one(); std::future::pending().await }) }
    }
    #[tokio::test]
    async fn 도구를_쓰는_도중에_멈춰도_대화를_이어_갈_수_있다() {
        let said = |t: &str| (200, json!({ "choices": [{ "finish_reason": "stop", "message": { "role": "assistant", "content": t } }] }));
        let (url, seen) = server(vec![(200, json!({ "choices": [{ "finish_reason": "tool_calls", "message": { "role": "assistant", "content": null, "tool_calls": [{ "id": "1", "type": "function", "function": { "name": "undo", "arguments": "{}" } }] } }] })), said("네"), said("또 네")]);
        let (c, mut s, stuck) = (Choice { provider: Provider::Local, model: "m".into(), url }, crate::Session::default(), Arc::new(Stuck(Default::default())));
        tokio::select! { r = crate::ask(&c, &mut s, Ask { tools: stuck.clone(), ..ask(&|_| {}) }) => panic!("{r:?}"), _ = stuck.0.notified() => {} }
        assert_eq!(crate::ask(&c, &mut s, ask(&|_| {})).await.as_deref(), Ok("네"));
        assert_eq!(crate::ask(&c, &mut s, ask(&|_| {})).await.as_deref(), Ok("또 네"));
        let sent: Vec<Value> = seen.lock().unwrap().iter().map(|r| serde_json::from_str::<Value>(r.split_once("\r\n\r\n").unwrap().1).unwrap()["messages"].take()).collect();
        assert!(sent.iter().all(|m| !m.to_string().contains("tool_calls")), "답 없는 부름이 남으면 그 뒤의 부탁이 모두 오류가 난다: {sent:?}");
        let last = |i: usize| sent[i].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().to_string();
        assert_eq!([last(0).contains("도중에 멈췄습니다"), last(1).contains("도중에 멈췄습니다"), last(2).contains("도중에 멈췄습니다")], [false, true, false], "멈춘 바로 다음 부탁에만 알린다");
    }
}
