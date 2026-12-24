//! 돈을 내고 쓰는 만들기 서비스(이미지·영상·음성·효과음·음악). 열쇠는 머리글로만, 정해진 회사 주소로만 보낸다.
use crate::{config::Provider, vault, Res};
use base64::{prelude::BASE64_STANDARD as B64, Engine as _};
use serde_json::{json, Value};
use std::time::Duration;

fn http() -> reqwest::Client { reqwest::Client::builder().timeout(Duration::from_secs(1200)).redirect(reqwest::redirect::Policy::none()).build().unwrap() }
/// 받지 못한 까닭과, 조금 뒤에 다시 하면 될 만한 일인지
struct Fail { why: String, again: bool }
impl From<Fail> for String { fn from(f: Fail) -> String { f.why } }
async fn send(q: reqwest::RequestBuilder) -> Result<Vec<u8>, Fail> {
    let r = q.send().await.map_err(|e| Fail { why: format!("연결하지 못했습니다: {}", e.without_url()), again: true })?;
    let (code, host) = (r.status(), r.url().host_str().unwrap_or("").to_string());
    let d = r.bytes().await.map_err(|e| Fail { why: format!("답을 받다가 끊겼습니다: {}", e.without_url()), again: true })?;
    if code.is_success() { return Ok(d.to_vec()); }
    let o: Value = serde_json::from_slice(&d).unwrap_or_default();
    let why = o["error"]["message"].as_str().or(o["detail"]["message"].as_str()).map(String::from).unwrap_or_else(|| String::from_utf8_lossy(&d).to_string());
    let hint = match code.as_u16() { 401 | 403 => " (API 키를 확인해 주세요)", 429 => " (한도를 넘었거나 잔액이 없습니다)", _ => "" };
    Err(Fail { why: format!("{host} 오류 {}{hint}: {}", code.as_u16(), why.chars().take(300).collect::<String>()), again: code.is_server_error() || [408, 429].contains(&code.as_u16()) })
}
/// 이미 값을 치른 결과를 받는다. 받는 일은 돈이 들지 않으므로, 잠깐 끊기거나 그쪽이 바쁘면 이만큼(천분의 일 초)씩 쉬었다가 다시 한다.
const RESTS: [u64; 6] = [1000, 3000, 8000, 20_000, 40_000, 60_000];
async fn fetch(rests: &[u64], q: impl Fn() -> reqwest::RequestBuilder) -> Res<Vec<u8>> {
    let mut rests = rests.iter();
    loop {
        match send(q()).await {
            Ok(d) => return Ok(d),
            Err(f) => match rests.next().filter(|_| f.again) { Some(ms) => tokio::time::sleep(Duration::from_millis(*ms)).await, None => return Err(f.why) },
        }
    }
}
fn object(d: Vec<u8>) -> Res<Value> { serde_json::from_slice(&d).map_err(|_| "알아볼 수 없는 답이 왔습니다".into()) }

pub async fn openai_image(prompt: &str, shape: &str, transparent: bool) -> Res<Vec<u8>> {
    let size = match shape { "square" => "1024x1024", "tall" => "864x1536", _ => "1536x864" };
    let o = object(send(http().post("https://api.openai.com/v1/images/generations").bearer_auth(vault::key(Provider::Openai)?)
        .json(&json!({ "model": "gpt-image-2.6-flare", "prompt": prompt, "size": size, "quality": "medium", "background": if transparent { "transparent" } else { "auto" }, "output_format": "png" }))).await?)?;
    o["data"][0]["b64_json"].as_str().and_then(|b| B64.decode(b).ok()).ok_or("이미지가 오지 않았습니다".into())
}

const GOOGLE: &str = "https://generativelanguage.googleapis.com/v1beta/";
/// Gemini Interactions API. 답의 steps 안에서 원하는 종류의 결과를 꺼낸다.
/// 구글은 부탁과 결과를 기본으로 보관한다(유료 55일, 무료 1일). 이어서 쓰지 않으므로 되는 곳에서는 store: false로 끈다.
async fn gemini(body: Value, want: &str) -> Res<Vec<u8>> {
    let key = vault::key(Provider::Gemini)?;
    let o = object(send(http().post(format!("{GOOGLE}interactions")).header("x-goog-api-key", &key).json(&body)).await?)?;
    match pick(&o, want)? {
        Found::Data(d) => Ok(d),
        Found::File(f) => file(GOOGLE, &key, &f, &RESTS).await,
    }
}
/// 구글에 만들어져 있는 파일을, 다 되기를 기다렸다가 내려받는다.
async fn file(base: &str, key: &str, name: &str, rests: &[u64]) -> Res<Vec<u8>> {
    let http = http();
    let get = |u: String| fetch(rests, { let (http, u) = (&http, u); move || http.get(&u).header("x-goog-api-key", key) });
    let late = |e: String| format!("구글이 만든 것을 내려받지 못했습니다. {e}");
    for _ in 0..120 {
        match object(get(format!("{base}files/{name}")).await.map_err(late)?)?["state"].as_str() { Some("FAILED") => return Err("만들다가 실패했습니다".into()), None | Some("ACTIVE") => break, _ => tokio::time::sleep(Duration::from_secs(5)).await }
    }
    get(format!("{base}files/{name}:download?alt=media")).await.map_err(late)
}
#[derive(Debug, PartialEq)]
enum Found { Data(Vec<u8>), File(String) }
fn pick(o: &Value, want: &str) -> Res<Found> {
    let parts: Vec<&Value> = o["steps"].as_array().into_iter().flatten().filter(|s| s["type"] == "model_output").flat_map(|s| s["content"].as_array().into_iter().flatten()).collect();
    let Some(hit) = parts.iter().rev().find(|p| p["type"] == want) else {
        let said: String = parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join(" ").chars().take(300).collect();
        return Err(format!("결과가 오지 않았습니다. {}", if said.is_empty() { "내용이 정책에 걸렸을 수 있습니다." } else { &said }));
    };
    if let Some(d) = hit["data"].as_str().and_then(|b| B64.decode(b).ok()) { return Ok(Found::Data(d)); }
    // 큰 결과는 파일 주소로 온다. 열쇠를 보내야 하므로 구글 주소인지 꼭 확인하고, 파일 이름만 꺼내 쓴다.
    let u = hit["uri"].as_str().and_then(|u| reqwest::Url::parse(u).ok()).filter(|u| u.scheme() == "https" && u.host_str() == Some("generativelanguage.googleapis.com"));
    let f = u.and_then(|u| u.path_segments().and_then(|mut s| s.next_back()).map(|s| s.replace(":download", ""))).filter(|f| !f.is_empty() && f.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)));
    f.map(Found::File).ok_or("결과 주소를 읽지 못했습니다".into())
}
pub async fn gemini_image(prompt: &str, shape: &str, transparent: bool) -> Res<Vec<u8>> {
    let ratio = match shape { "square" => "1:1", "tall" => "9:16", _ => "16:9" };
    gemini(json!({ "model": "gemini-nano-banana-3", "store": false, "input": [{ "type": "text", "text": prompt }],
        "response_format": { "type": "image", "mime_type": "image/png", "aspect_ratio": ratio, "image_size": "2K", "background": if transparent { "transparent" } else { "auto" } } }), "image").await
}
/// image: 첫 그림 (종류, 내용)
pub async fn gemini_video(prompt: &str, seconds: f64, shape: &str, image: Option<(&str, Vec<u8>)>) -> Res<Vec<u8>> {
    let mut input = vec![];
    if let Some((mime, d)) = image { input.push(json!({ "type": "image", "data": B64.encode(d), "mime_type": mime })); }
    input.push(json!({ "type": "text", "text": prompt }));
    // 영상은 커서 파일 주소로 받는데(delivery: uri), 그러려면 구글이 보관해야 한다. 그래서 여기서는 store를 끌 수 없다.
    gemini(json!({ "model": "gemini-omni-1.2-flash", "input": input, "response_format": { "type": "video", "aspect_ratio": if shape == "tall" { "9:16" } else { "16:9" }, "resolution": "720p", "duration": format!("{}s", video_seconds(seconds)), "delivery": "uri" } }), "video").await
}
/// 구글이 미리 만들어 둔 목소리(2026-12 공식 문서). 어느 것이든 한국어를 읽는다.
pub const GEMINI_VOICES: [&str; 30] = ["Kore", "Zephyr", "Puck", "Charon", "Fenrir", "Leda", "Orus", "Aoede", "Callirrhoe", "Autonoe", "Enceladus", "Iapetus", "Umbriel", "Algieba", "Despina", "Erinome", "Algenib", "Rasalgethi", "Laomedeia", "Achernar", "Alnilam", "Schedar", "Gacrux", "Pulcherrima", "Achird", "Zubenelgenubi", "Vindemiatrix", "Sadachbia", "Sadaltager", "Sulafat"];
/// 말투는 글과 따로 보낸다. 글에 섞으면 그것까지 소리 내어 읽는다. https://ai.google.dev/gemini-api/docs/speech-generation
fn reading(text: &str, voice: &str, tone: &str) -> Value {
    let v = GEMINI_VOICES.iter().find(|v| v.eq_ignore_ascii_case(voice.trim())).unwrap_or(&GEMINI_VOICES[0]);
    let mut said = json!({ "type": "text", "text": text });
    if !tone.trim().is_empty() { said["annotations"] = json!([{ "type": "speech_metadata", "style": tone.trim() }]); }
    json!({ "model": "gemini-3.8-flash-tts", "store": false, "input": [{ "type": "user_input", "content": [said] }], "response_format": { "type": "audio", "mime_type": "audio/wav" }, "generation_config": { "speech_config": [{ "voice": v }] } })
}
/// 글을 읽은 소리(wav, 24kHz). 모르는 목소리면 첫 번째 것으로 읽는다.
pub async fn gemini_voice(text: &str, voice: &str, tone: &str) -> Res<Vec<u8>> {
    let d = gemini(reading(text, voice, tone), "audio").await?;
    if d.starts_with(b"RIFF") { Ok(d) } else { Err("구글이 보낸 소리를 읽지 못했습니다".into()) }
}
pub fn video_seconds(s: f64) -> i64 { s.clamp(3.0, 15.0).round() as i64 }

async fn eleven(path: &str, body: Value) -> Res<Vec<u8>> { Ok(send(http().post(format!("https://api.elevenlabs.io/v1/{path}")).header("xi-api-key", vault::key(Provider::Elevenlabs)?).json(&body)).await?) }
/// ElevenLabs 계정의 목소리 (번호, 이름). 목록 보기는 돈이 들지 않는다.
pub async fn voices() -> Res<Vec<(String, String)>> {
    let o = object(send(http().get("https://api.elevenlabs.io/v2/voices?page_size=100").header("xi-api-key", vault::key(Provider::Elevenlabs)?)).await?)?;
    Ok(o["voices"].as_array().into_iter().flatten().filter_map(|v| { let id = v["voice_id"].as_str()?; Some((id.to_string(), v["name"].as_str().unwrap_or(id).to_string())) }).collect())
}
pub async fn eleven_voice(text: &str, voice: &str, speed: f64) -> Res<Vec<u8>> {
    let mut v = voice.to_string();
    if v.is_empty() || !v.chars().all(|c| c.is_ascii_alphanumeric()) { v = voices().await?.into_iter().next().ok_or("ElevenLabs 계정에 목소리가 없습니다")?.0; }
    eleven(&format!("text-to-speech/{v}"), json!({ "text": text, "model_id": "eleven_v4", "voice_settings": { "speed": speed.clamp(0.7, 1.2) } })).await
}
pub async fn eleven_sound(text: &str, seconds: Option<f64>) -> Res<Vec<u8>> {
    let mut b = json!({ "text": text, "model_id": "eleven_text_to_sound_v3" });
    if let Some(s) = seconds { b["duration_seconds"] = json!(s.clamp(0.5, 30.0)); }
    eleven("sound-generation", b).await
}
pub async fn eleven_music(prompt: &str, seconds: f64) -> Res<Vec<u8>> {
    eleven("music", json!({ "prompt": prompt, "model_id": "music_v2_5", "music_length_ms": (seconds.clamp(3.0, 600.0) * 1000.0) as i64, "force_instrumental": true })).await
}

/// multipart/form-data 본문을 만든다. parts: (이름, 파일 이름(파일일 때만), 내용)
fn form(boundary: &str, parts: &[(&str, Option<&str>, &[u8])]) -> Vec<u8> {
    let mut b = vec![];
    for (name, file, data) in parts {
        b.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"").as_bytes());
        if let Some(f) = file { b.extend_from_slice(format!("; filename=\"{f}\"\r\nContent-Type: application/octet-stream").as_bytes()); }
        b.extend_from_slice(b"\r\n\r\n");
        b.extend_from_slice(data);
        b.extend_from_slice(b"\r\n");
    }
    b.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    b
}
/// ElevenLabs Scribe의 답에서 낱말만 꺼낸다: (시작 초, 끝 초, 글자). 띄어쓰기와 소리 표시(웃음 등)는 뺀다.
fn heard(o: &Value) -> Res<Vec<(f64, f64, String)>> {
    let list = o["words"].as_array().ok_or("받아쓴 결과가 오지 않았습니다")?;
    Ok(list.iter().filter(|w| w["type"].as_str().unwrap_or("word") == "word").filter_map(|w| {
        let (s, text) = (w["start"].as_f64()?, w["text"].as_str()?.trim());
        (!text.is_empty()).then(|| (s, w["end"].as_f64().unwrap_or(s).max(s), text.to_string()))
    }).collect())
}
async fn eleven_words_at(url: &str, key: &str, pcm: Vec<u8>, language: &str) -> Res<Vec<(f64, f64, String)>> {
    // 내용과 겹치지 않는 구분 글자. 소리 표본에 이 글자들이 그대로 나올 일은 사실상 없지만, 나오면 바꿔서 다시 고른다.
    let mut boundary = format!("duocut-{:032x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
    while pcm.windows(boundary.len()).any(|w| w == boundary.as_bytes()) { boundary.push('x'); }
    let lang = language.split(['-', '_']).next().unwrap_or("").to_lowercase();
    let mut parts: Vec<(&str, Option<&str>, &[u8])> = vec![("model_id", None, b"scribe_v2"), ("file_format", None, b"pcm_s16le_16"), ("timestamps_granularity", None, b"word"), ("tag_audio_events", None, b"false"), ("diarize", None, b"false")];
    if !lang.is_empty() { parts.push(("language_code", None, lang.as_bytes())); }
    parts.push(("file", Some("speech.pcm"), &pcm));
    let body = form(&boundary, &parts);
    heard(&object(send(http().post(url).header("xi-api-key", key).header("content-type", format!("multipart/form-data; boundary={boundary}")).body(body)).await?)?)
}
/// 말소리를 글자로(ElevenLabs Scribe). pcm: 16kHz, 한 채널, 16비트(작은 쪽 먼저). 낱말마다 (시작 초, 끝 초, 글자)를 준다. 길이만큼 크레딧이 든다.
pub async fn eleven_words(pcm: Vec<u8>, language: &str) -> Res<Vec<(f64, f64, String)>> {
    if pcm.len() < 3200 { return Err("받아쓸 소리가 너무 짧습니다".into()); }
    eleven_words_at("https://api.elevenlabs.io/v1/speech-to-text", &vault::key(Provider::Elevenlabs)?, pcm, language).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 고른_목소리로_읽게_한다() {
        let voice = |v: &str| reading("안녕", v, " ")["generation_config"]["speech_config"][0]["voice"].clone();
        assert_eq!([voice("puck"), voice(""), voice("없는 목소리")], ["Puck", "Kore", "Kore"]);
        let o = json!({ "steps": [{ "type": "model_output", "content": [{ "type": "audio", "data": "UklGRg==" }] }] });
        assert_eq!(pick(&o, "audio").unwrap(), Found::Data(b"RIFF".to_vec()));
    }
    #[test]
    fn 받아쓴_낱말을_꺼낸다() {
        let o = json!({ "language_code": "kor", "language_probability": 0.99, "text": "안녕하세요 여러분", "words": [
            { "text": "안녕하세요", "type": "word", "start": 0.12, "end": 0.8, "logprob": -0.1 }, { "text": " ", "type": "spacing", "start": 0.8, "end": 0.9, "logprob": 0.0 },
            { "text": "(웃음)", "type": "audio_event", "start": 0.9, "end": 1.0, "logprob": 0.0 }, { "text": "여러분.", "type": "word", "start": 1.0, "end": null, "logprob": -0.2 },
            { "text": "시간없음", "type": "word", "logprob": -0.2 }, { "text": "  ", "type": "word", "start": 2.0, "end": 2.1 }] });
        assert_eq!(heard(&o).unwrap(), vec![(0.12, 0.8, "안녕하세요".to_string()), (1.0, 1.0, "여러분.".to_string())]);
        assert!(heard(&json!({ "detail": "no" })).is_err());
        assert_eq!(heard(&json!({ "words": [] })).unwrap(), vec![]);
    }

    #[test]
    fn 여러_칸으로_된_본문을_만든다() {
        let b = form("XX", &[("model_id", None, b"scribe_v2"), ("file", Some("speech.pcm"), &[0, 255, 13, 10])]);
        let want: Vec<u8> = [&b"--XX\r\nContent-Disposition: form-data; name=\"model_id\"\r\n\r\nscribe_v2\r\n--XX\r\nContent-Disposition: form-data; name=\"file\"; filename=\"speech.pcm\"\r\nContent-Type: application/octet-stream\r\n\r\n"[..], &[0, 255, 13, 10], b"\r\n--XX--\r\n"].concat();
        assert_eq!(b, want);
    }

    /// 가짜 서버에 실제로 보내 본다: 열쇠는 머리글로 가고, 소리는 그대로 실려 가고, 답의 낱말을 돌려준다.
    #[tokio::test]
    async fn 받아쓰기_요청을_보낸다() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let pcm: Vec<u8> = (0..6400u32).flat_map(|i| ((i % 251) as i16 - 125).to_le_bytes()).collect();
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1/speech-to-text", l.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let (mut got, mut buf) = (vec![], vec![0u8; 65536]);
            loop {
                let n = s.read(&mut buf).await.unwrap();
                got.extend_from_slice(&buf[..n]);
                let Some(h) = got.windows(4).position(|w| w == b"\r\n\r\n") else { if n == 0 { break } else { continue } };
                let head = String::from_utf8_lossy(&got[..h]).to_lowercase();
                let len: usize = head.lines().find_map(|l| l.strip_prefix("content-length:")).unwrap().trim().parse().unwrap();
                if got.len() >= h + 4 + len || n == 0 { break; }
            }
            let reply = r#"{"language_code":"kor","language_probability":1.0,"text":"시험 문장","words":[{"text":"시험","type":"word","start":0.5,"end":0.9,"logprob":0},{"text":" ","type":"spacing","start":0.9,"end":1.0,"logprob":0},{"text":"문장","type":"word","start":1.0,"end":1.4,"logprob":0}]}"#;
            s.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}", reply.len()).as_bytes()).await.unwrap();
            got
        });
        let words = eleven_words_at(&url, "test-key-123", pcm.clone(), "ko-KR").await.unwrap();
        assert_eq!(words, vec![(0.5, 0.9, "시험".to_string()), (1.0, 1.4, "문장".to_string())]);
        let got = server.await.unwrap();
        let h = got.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&got[..h]).to_lowercase();
        assert!(head.starts_with("post /v1/speech-to-text http/1.1"), "{head}");
        assert!(head.contains("xi-api-key: test-key-123") && head.contains("content-type: multipart/form-data; boundary=duocut-"), "{head}");
        let body = &got[h + 4..];
        let text = String::from_utf8_lossy(body);
        for part in ["name=\"model_id\"\r\n\r\nscribe_v2\r\n", "name=\"file_format\"\r\n\r\npcm_s16le_16\r\n", "name=\"language_code\"\r\n\r\nko\r\n", "name=\"timestamps_granularity\"\r\n\r\nword\r\n", "name=\"file\"; filename=\"speech.pcm\""] { assert!(text.contains(part), "{part}"); }
        assert!(body.windows(pcm.len()).any(|w| w == &pcm[..]), "소리가 그대로 실려 가야 한다");
    }
    /// 값을 치른 영상을 받다가 끊기거나 그쪽이 잠깐 고장 나도 버리지 않는다.
    #[tokio::test]
    async fn 다_만든_파일은_끊겨도_다시_받는다() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/v1beta/", l.local_addr().unwrap());
        let ok = |body: &str, len: usize| format!("HTTP/1.1 200 OK\r\ncontent-length: {len}\r\nconnection: close\r\n\r\n{body}");
        // 바로 끊기, 고장, 다 됨, 받다가 끊기, 끝까지, 그리고 다음 파일은 없는 것
        let script = vec![String::new(), "HTTP/1.1 503 Unavailable\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".into(), ok(r#"{"state":"ACTIVE"}"#, 18), ok("영상의 앞부", 4000), ok("moov", 4), "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".into()];
        let server = tokio::spawn(async move {
            let mut asked = vec![];
            for reply in script {
                let (mut s, _) = l.accept().await.unwrap();
                let mut buf = vec![0u8; 8192];
                let n = s.read(&mut buf).await.unwrap();
                asked.push(String::from_utf8_lossy(&buf[..n]).lines().next().unwrap_or("").to_string());
                s.write_all(reply.as_bytes()).await.unwrap();
            }
            asked
        });
        assert_eq!(file(&base, "k", "ab-1", &[1, 1, 1]).await.unwrap(), b"moov");
        assert!(file(&base, "k", "없음", &[1, 1, 1]).await.unwrap_err().contains("404"), "없는 것은 다시 묻지 않는다");
        let asked = server.await.unwrap();
        assert!(asked[2].starts_with("GET /v1beta/files/ab-1 ") && asked[4].starts_with("GET /v1beta/files/ab-1:download?alt=media "), "{asked:?}");
    }
    #[test]
    fn 결과를_꺼내고_다른_주소에는_열쇠를_보내지_않는다() {
        let o = |c: Value| json!({ "steps": [{ "type": "thought" }, { "type": "model_output", "content": [c] }] });
        assert_eq!(pick(&o(json!({ "type": "image", "data": "aGk=" })), "image").unwrap(), Found::Data(b"hi".to_vec()));
        assert_eq!(pick(&o(json!({ "type": "video", "uri": "https://generativelanguage.googleapis.com/v1beta/files/ab-1:download?alt=media" })), "video").unwrap(), Found::File("ab-1".into()));
        for bad in ["https://evil.com/files/a", "http://generativelanguage.googleapis.com/files/a", "https://generativelanguage.googleapis.com.evil.com/a"] { assert!(pick(&o(json!({ "type": "video", "uri": bad })), "video").is_err(), "{bad}"); }
        assert!(pick(&o(json!({ "type": "text", "text": "안 됩니다" })), "image").unwrap_err().contains("안 됩니다"));
    }
}
