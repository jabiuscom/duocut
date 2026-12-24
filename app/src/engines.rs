//! 내 컴퓨터에서 도는 생성 모델 연결. 모델은 사용자가 고르고, 여기서는 부탁을 보내고 결과 파일을 받아 온다.
//!  - comfy:   ComfyUI (작업 흐름 파일을 그대로 쓴다. 이미지·영상·소리 모두 가능)
//!  - sd:      Draw Things, Stable Diffusion WebUI처럼 /sdapi/v1/txt2img를 여는 앱 (이미지)
//!  - command: 터미널 명령 ({output}에 파일을 만들면 된다)
use crate::{connect::Temp, make::Made, shell, state::*};
use base64::{prelude::BASE64_STANDARD as B64, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{path::Path, sync::atomic::{AtomicUsize, Ordering::Relaxed}, time::{Duration, Instant}};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Maker { pub id: String, pub name: String, pub r#type: String, pub makes: String, pub address: String, pub body: String }
#[derive(Clone)]
pub struct Values { pub prompt: String, pub seconds: f64, pub width: i64, pub height: i64, pub image: Option<String>, pub seed: i64 }

pub fn load(c: &Core) -> Vec<Maker> {
    // 공개 전의 맥용 앱(DuoCut 1)에서 만든 연결이 있으면 처음에 한 번 가져온다(읽기만 한다).
    let old = || crate::projects::old_dir().with_file_name("engines.json");
    std::fs::read(c.data.join("engines.json")).or_else(|_| std::fs::read(old())).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
}
pub fn save(c: &Core, m: Vec<Maker>) -> Res<()> {
    for x in &m { x.problem()?; }
    crate::prefs::write_private(&c.data.join("engines.json"), &serde_json::to_vec_pretty(&m).unwrap()).map_err(|e| format!("저장하지 못했습니다: {e}"))
}

/// 이 컴퓨터나 집·회사 안의 주소인지. 암호 없는 http는 그런 곳에만 허락되므로, 같은 주소를 http로 바꿔 물어보면 알 수 있다.
fn near(u: &reqwest::Url) -> bool { duocut_ai::check_url(&format!("http://{}", u.host_str().unwrap_or(""))).is_ok() }
/// 가까운 모델에는 프록시를 거치지 않고 곧장 붙는다. 거치면 붙지 못하거나, 설명과 그림이 프록시로 나간다.
fn http(url: &str, s: u64) -> reqwest::Client {
    let b = reqwest::Client::builder().timeout(Duration::from_secs(s));
    if reqwest::Url::parse(url).is_ok_and(|u| near(&u)) { b.no_proxy() } else { b }.build().unwrap()
}
async fn data(q: reqwest::RequestBuilder) -> Res<Vec<u8>> {
    let r = q.send().await.map_err(|e| if e.is_connect() { format!("연결하지 못했습니다. 모델 프로그램이 켜져 있는지, 주소와 번호가 맞는지 확인해 주세요.{}", duocut_ai::OTHER_MACHINE) } else { e.to_string() })?;
    let code = r.status();
    let d = r.bytes().await.map_err(|e| e.to_string())?.to_vec();
    if code.is_success() { return Ok(d); }
    let o: Value = serde_json::from_slice(&d).unwrap_or_default();
    let nodes: Vec<&str> = o["node_errors"].as_object().into_iter().flatten().filter_map(|n| n.1["errors"][0]["details"].as_str()).collect();
    Err(format!("모델 서버 오류 {}: {} {}", code.as_u16(), o["error"]["message"].as_str().map(String::from).unwrap_or_else(|| String::from_utf8_lossy(&d).chars().take(300).collect()), nodes.join("; ")).trim().into())
}
/// ComfyUI에 다 됐는지 묻는 사이. 시험은 기다리지 않게 짧게 한다.
const ROUND: Duration = Duration::from_millis(if cfg!(test) { 30 } else { 1000 });
/// 이만큼은 답이 없어도 기다린다. 공유기가 끊겼거나 노트북이 잠들었다 깨어난 동안에도 만드는 일은 그쪽에서 계속된다.
const LOST: Duration = ROUND.saturating_mul(120);
fn object(d: Vec<u8>) -> Res<Value> { serde_json::from_slice(&d).map_err(|_| "알아볼 수 없는 답이 왔습니다".into()) }

impl Maker {
    fn url(&self, path: &str) -> Res<String> {
        let u = reqwest::Url::parse(self.address.trim().trim_end_matches('/')).ok().filter(|u| ["http", "https"].contains(&u.scheme()) && u.host_str().is_some()).ok_or("주소가 올바르지 않습니다")?;
        duocut_ai::check_url(u.as_str())?;   // 인터넷 너머로는 https만
        Ok(format!("{}{path}", u.as_str().trim_end_matches('/')))
    }
    fn get(&self, path: &str, s: u64) -> Res<reqwest::RequestBuilder> { let u = self.url(path)?; Ok(http(&u, s).get(u)) }
    fn post(&self, path: &str, s: u64) -> Res<reqwest::RequestBuilder> { let u = self.url(path)?; Ok(http(&u, s).post(u)) }
    /// 설명과 그림이 이 컴퓨터와 집 안의 망을 벗어나면 그 주소. AI가 시킬 때는 먼저 허락을 받는다.
    pub fn away(&self) -> Option<String> {
        if self.r#type == "command" { return None; }
        let u = reqwest::Url::parse(self.address.trim()).ok()?;
        u.host_str().filter(|_| !near(&u)).map(Into::into)
    }
    pub fn problem(&self) -> Res<()> {
        if self.name.trim().is_empty() { return Err("이름을 적어 주세요".into()); }
        match self.r#type.as_str() {
            "command" => safe(&self.body, cfg!(windows)),
            "sd" => self.url("").map(|_| ()),
            "comfy" => { self.url("")?; self.graph(&Values { prompt: "시험".into(), seconds: 4.0, width: 1024, height: 576, image: None, seed: 1 }).map(|_| ()) }
            _ => Err("모르는 연결 방식입니다".into()),
        }
    }
    /// {{prompt}} 같은 표시가 있으면 그 자리에, 없으면 '긍정 문장' 칸과 씨앗 값을 찾아 넣는다.
    pub fn graph(&self, v: &Values) -> Res<Value> {
        let o: Map<String, Value> = serde_json::from_str(&self.body).map_err(|_| "작업 흐름 파일을 읽지 못했습니다 (JSON이 아닙니다)")?;
        if o.get("nodes").is_some_and(Value::is_array) { return Err("화면용 파일입니다. ComfyUI 메뉴에서 'File > Export Workflow (API)'로 저장한 파일을 골라 주세요".into()); }
        let mut g: Map<String, Value> = o.into_iter().filter(|(_, n)| n["class_type"].is_string()).collect();
        if g.is_empty() { return Err("ComfyUI 작업 흐름이 아닙니다".into()); }
        let words = [("prompt", json!(v.prompt)), ("seconds", json!(v.seconds)), ("width", json!(v.width)), ("height", json!(v.height)), ("seed", json!(v.seed)), ("frames", json!((v.seconds * 24.0) as i64 + 1)), ("image", json!(v.image.clone().unwrap_or_default()))];
        for n in g.values_mut() { if !n["inputs"].is_object() { n["inputs"] = json!({}); } fill(&mut n["inputs"], &words); }
        let mut keys: Vec<String> = g.keys().cloned().collect();
        keys.sort();
        if !self.body.contains("{{prompt}}") {
            let mut spot = keys.iter().find_map(|k| text_node(&g, &g[k]["inputs"]["positive"], 0));
            if spot.is_none() {
                let c: Vec<_> = keys.iter().filter(|k| g[*k]["inputs"]["text"].is_string()).collect();
                if c.len() == 1 { spot = Some((c[0].clone(), "text")); }
            }
            let (k, n) = spot.ok_or("설명을 넣을 칸을 찾지 못했습니다. 파일에서 그 자리를 {{prompt}}로 바꿔 주세요")?;
            g[&k]["inputs"][n] = json!(v.prompt);
        }
        for n in g.values_mut() {
            let kind = n["class_type"].as_str().unwrap_or("").to_string();
            let i = &mut n["inputs"];
            if !self.body.contains("{{seed}}") { for s in ["seed", "noise_seed"] { if i[s].is_number() { i[s] = json!(v.seed); } } }
            // 가로·세로가 화면 모양과 반대로 되어 있으면 맞바꾼다.
            if kind.contains("Latent") { if let (Some(w), Some(h)) = (i["width"].as_i64(), i["height"].as_i64()) { if w != h && v.width != v.height && (w > h) != (v.width > v.height) { i["width"] = json!(h); i["height"] = json!(w); } } }
            if kind == "LoadImage" && !self.body.contains("{{image}}") { if let Some(img) = &v.image { i["image"] = json!(img); } }
        }
        Ok(Value::Object(g))
    }

    /// 만들어서 (확장자, 결과)를 준다. 보관함에 넣는 것은 부른 쪽이 한다.
    pub async fn run(&self, prompt: &str, seconds: f64, size: (i64, i64), image: Option<&str>, note: impl Fn(&str)) -> Res<(String, Made)> {
        // 많은 모델이 64의 배수 크기만 받는다. 1백만 화소 안팎으로 맞춘다.
        let k = 1024.0 / size.0.max(size.1) as f64;
        let near = |x: i64| ((x as f64 * k / 64.0).round() as i64 * 64).max(64);
        let mut v = Values { prompt: prompt.into(), seconds, width: near(size.0), height: near(size.1), image: image.map(Into::into), seed: (uuid::Uuid::new_v4().as_u128() % 999_999_999) as i64 + 1 };
        match self.r#type.as_str() {
            "command" => {
                safe(&self.body, cfg!(windows))?;   // DuoCut 1에서 가져온 것은 저장할 때의 검사를 거치지 않았다
                let ext = match self.makes.as_str() { "image" => "png", "video" => "mp4", _ => "wav" };
                let out = Temp::new(&format!(".{ext}"));   // 보관함에 바로 쓰게 하면, 실패하거나 멈췄을 때 만들다 만 파일이 거기 남는다
                note(&format!("{} 실행 중…", self.name));
                // 윈도우의 배치 파일은 파일 이름에 든 &와 %도 명령으로 푼다. 그런 이름이면 다른 이름으로 베껴서 넘긴다.
                let copy = match image.filter(|p| cfg!(windows) && strip(p) != **p) {
                    Some(p) => { let t = Temp::new(&format!(".{}", Path::new(p).extension().unwrap_or_default().to_string_lossy())); std::fs::copy(p, &t.0).map_err(|_| "첫 그림을 읽지 못했습니다")?; Some(t) }
                    None => None,
                };
                let picture = copy.as_ref().map(|t| t.0.to_string_lossy().to_string()).or(image.map(Into::into)).unwrap_or_default();
                let env = [("DC_PROMPT", plain(prompt)), ("DC_OUTPUT", out.0.to_string_lossy().into()), ("DC_SECONDS", seconds.to_string()), ("DC_WIDTH", v.width.to_string()), ("DC_HEIGHT", v.height.to_string()), ("DC_SEED", v.seed.to_string()), ("DC_IMAGE", picture)];
                let (bin, args) = command(&self.body, cfg!(windows));
                let home = dirs::home_dir().unwrap_or_default().join(".local/bin");
                let r = shell::run(Path::new(bin), &args, None, Some(&home), &env, |s| if let Some(l) = s.lines().rev().map(str::trim).find(|l| !l.is_empty()) { note(&shell::tail(l, 90)) }).await?;
                if r.0 != 0 { return Err(format!("명령이 실패했습니다({}): {}", r.0, shell::tail(&r.1, 500))); }
                if !out.0.is_file() { return Err(format!("명령은 끝났지만 {{output}} 자리에 파일이 없습니다: {}", shell::tail(&r.1, 300))); }
                Ok((ext.into(), Made::File(out)))
            }
            "sd" => {
                note(&format!("{}이(가) 그리는 중…", self.name));
                let o = object(data(self.post("/sdapi/v1/txt2img", 3600)?.json(&json!({ "prompt": prompt, "width": v.width, "height": v.height }))).await?)?;
                let d = o["images"][0].as_str().and_then(|s| B64.decode(s.rsplit(',').next().unwrap_or(s)).ok()).ok_or("이미지가 오지 않았습니다")?;
                Ok(("png".into(), Made::Bytes(d)))
            }
            _ => {
                if let Some(p) = image { v.image = Some(self.upload(p).await?); }
                note(&format!("{}에 보내는 중…", self.name));
                let o = object(data(self.post("/prompt", 120)?.json(&json!({ "prompt": self.graph(&v)? }))).await?)?;
                let job = o["prompt_id"].as_str().ok_or("ComfyUI가 작업을 받지 않았습니다")?.to_string();
                let mut stop = Stop(Some((self.clone(), job.clone())));
                let began = Instant::now();
                let (mut round, mut heard) = (0, began);
                loop {
                    tokio::time::sleep(ROUND).await;
                    note(&format!("{}이(가) 만드는 중… {}초", self.name, began.elapsed().as_secs()));
                    // ComfyUI의 화면에서 지운 작업은 기록에도 남지 않는다. 가끔 할 일의 목록도 본다. 목록을 먼저 보아야, 그 사이에 막 끝난 것을 없어졌다고 하지 않는다.
                    round += 1;
                    let listed = round % 10 != 0 || self.queued(&job).await.is_none_or(|q| q.0 || q.1);
                    let h = match data(self.get(&format!("/history/{job}"), 60)?).await.and_then(object) {
                        Ok(h) => { heard = Instant::now(); h[&job].clone() }
                        Err(_) if heard.elapsed() < LOST => continue,
                        Err(e) => return Err(e),
                    };
                    if h.is_null() && listed { continue; }
                    stop.0 = None;
                    if h.is_null() { return Err("ComfyUI에서 이 작업이 지워졌습니다".into()); }
                    if h["status"]["status_str"] == "error" {
                        let why = h["status"]["messages"].as_array().into_iter().flatten().filter_map(|m| m.as_array()?.last()?["exception_message"].as_str()).next_back().unwrap_or("이유를 알 수 없습니다");
                        return Err(format!("ComfyUI에서 실패했습니다: {}", why.chars().take(400).collect::<String>()));
                    }
                    let f = result(&h, &self.makes)?;
                    let name = f["filename"].as_str().unwrap();
                    let u = reqwest::Url::parse_with_params(&self.url("/view")?, [("filename", name), ("subfolder", f["subfolder"].as_str().unwrap_or("")), ("type", f["type"].as_str().unwrap_or("output"))]).map_err(|e| e.to_string())?;
                    let d = data(http(u.as_str(), 600).get(u)).await?;
                    return Ok((Path::new(name).extension().unwrap_or_default().to_string_lossy().to_lowercase(), Made::Bytes(d)));
                }
            }
        }
    }
    /// ComfyUI가 그 작업을 (하고 있는지, 하려고 줄에 세워 두었는지). 물어볼 수 없으면 None.
    async fn queued(&self, job: &str) -> Option<(bool, bool)> {
        let q = object(data(self.get("/queue", 10).ok()?).await.ok()?).ok()?;
        let has = |k: &str| q[k].as_array().is_some_and(|l| l.iter().any(|e| e[1] == job));
        Some((has("queue_running"), has("queue_pending")))
    }
    /// ComfyUI의 입력 폴더에 그림을 올리고 그 이름을 돌려준다.
    async fn upload(&self, path: &str) -> Res<String> {
        let d = std::fs::read(path).ok().filter(|_| is_image(path)).ok_or("첫 그림을 읽지 못했습니다")?;
        let (mark, ext) = (format!("duocut-{}", uuid::Uuid::new_v4()), Path::new(path).extension().unwrap_or_default().to_string_lossy().to_lowercase());
        let mut b = format!("--{mark}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"duocut-{}.{ext}\"\r\nContent-Type: application/octet-stream\r\n\r\n", duocut_core::new_id()).into_bytes();
        b.extend(d);
        b.extend(format!("\r\n--{mark}--\r\n").into_bytes());
        let o = object(data(self.post("/upload/image", 120)?.header("Content-Type", format!("multipart/form-data; boundary={mark}")).body(b)).await?)?;
        let n = o["name"].as_str().ok_or("그림을 올리지 못했습니다")?;
        Ok(match o["subfolder"].as_str() { Some(s) if !s.is_empty() => format!("{s}/{n}"), _ => n.into() })
    }
    /// 연결만 확인한다.
    pub async fn ping(&self) -> String {
        if let Err(e) = self.problem() { return e; }
        let path = match self.r#type.as_str() { "command" => return "명령은 만들 때 실행됩니다".into(), "comfy" => "/system_stats", _ => "/sdapi/v1/options" };
        match self.get(path, 4) { Ok(q) => match data(q).await { Ok(_) => "연결됩니다".into(), Err(e) => e }, Err(e) => e }
    }
}
/// 취소되면 ComfyUI에 우리가 맡긴 작업만 멈춘다.
struct Stop(Option<(Maker, String)>);
static STOPPING: AtomicUsize = AtomicUsize::new(0);
/// 멈춰 달라고 알리는 중인지. 앱이 꺼질 때 알릴 틈을 준다. 그러지 않으면 모델이 혼자 계속 돈다.
pub fn stopping() -> bool { STOPPING.load(Relaxed) > 0 }
impl Drop for Stop {
    fn drop(&mut self) {
        let Some((m, job)) = self.0.take() else { return };
        STOPPING.fetch_add(1, Relaxed);
        tauri::async_runtime::spawn(async move {
            let post = async |path: &str, v: Value| { if let Ok(q) = m.post(path, 10) { let _ = data(q.json(&v)).await; } };
            post("/queue", json!({ "delete": [job] })).await;
            // 예전 ComfyUI는 번호를 보지 않고 지금 하는 것을 멈춘다. 다른 사람의 작업일 수 있어서 우리 것일 때만 부탁한다.
            if m.queued(&job).await.is_none_or(|q| q.0) { post("/interrupt", json!({ "prompt_id": job })).await; }
            STOPPING.fetch_sub(1, Relaxed);
        });
    }
}
fn fill(x: &mut Value, words: &[(&str, Value)]) {
    match x {
        Value::String(s) => {
            if let Some(w) = words.iter().find(|w| *s == format!("{{{{{}}}}}", w.0)) { *x = w.1.clone(); return; }   // 칸 전체가 표시면 숫자는 숫자로
            for (k, w) in words { *s = s.replace(&format!("{{{{{k}}}}}"), &w.as_str().map(String::from).unwrap_or_else(|| w.to_string())); }
        }
        Value::Array(a) => a.iter_mut().for_each(|v| fill(v, words)),
        Value::Object(o) => o.values_mut().for_each(|v| fill(v, words)),
        _ => {}
    }
}
/// 이어진 칸을 거슬러 올라가 글자를 넣는 칸을 찾는다.
fn text_node(g: &Map<String, Value>, link: &Value, depth: usize) -> Option<(String, &'static str)> {
    if depth > 7 { return None; }
    let k = link.as_array()?.first()?.as_str()?;
    let i = &g.get(k)?["inputs"];
    if let Some(n) = ["text", "prompt", "value", "string"].into_iter().find(|n| i[*n].is_string()) { return Some((k.into(), n)); }
    ["text", "prompt", "positive", "conditioning", "conditioning_1", "value", "string"].iter().find_map(|n| text_node(g, &i[*n], depth + 1))
}
/// 노드마다 결과 이름(images, gifs, audio 등)이 달라서, 파일 이름이 있는 것을 모두 모아 종류에 맞는 것을 고른다.
fn result(h: &Value, makes: &str) -> Res<Value> {
    let files: Vec<&Value> = h["outputs"].as_object().into_iter().flatten().flat_map(|n| n.1.as_object().into_iter().flatten()).flat_map(|a| a.1.as_array().into_iter().flatten()).filter(|f| f["filename"].is_string()).collect();
    let ok: Vec<&&Value> = files.iter().filter(|f| { let n = f["filename"].as_str().unwrap(); match makes { "image" => is_image(n), "video" => is_video(n), _ => is_sound(n) } }).collect();
    ok.iter().rev().find(|f| f["type"] == "output").or(ok.last()).map(|f| (**f).clone()).ok_or_else(|| if files.is_empty() { "결과 파일이 없습니다. 작업 흐름에 저장(Save) 노드가 있는지 확인해 주세요".into() } else { format!("원하는 종류의 파일이 아닙니다: {}", files[0]["filename"].as_str().unwrap()) })
}
/// 명령에 넘길 설명 글. 붙임표(-)로 시작하면 프로그램이 선택 사항으로 알아들을 수 있어 앞에 빈칸을 둔다.
/// 윈도우는 배치 파일(.cmd)이 값을 다시 풀이하고 따옴표를 옮기는 규칙도 프로그램마다 달라서, 뜻이 생길 수 있는 기호를 뺀다.
fn plain(prompt: &str) -> String {
    let mut s = prompt.to_string();
    if cfg!(windows) { s = strip(&s); }
    if s.starts_with('-') { s.insert(0, ' '); }
    s
}
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn strip(s: &str) -> String { s.chars().map(|c| if "\"%&|<>^".contains(c) || c.is_control() { ' ' } else { c }).collect::<String>().trim_end_matches(['\\', ' ']).into() }
const NAMES: [&str; 7] = ["prompt", "output", "seconds", "width", "height", "seed", "image"];
/// 명령 틀을 써도 되는지. 돌린 뒤에 알면 설명 글이 명령으로 실행되었거나 엉뚱한 그림이 나온 다음이다.
fn safe(body: &str, windows: bool) -> Res<()> {
    if !body.contains("{output}") || !body.contains("{prompt}") { return Err("명령에 {prompt}와 {output}이 있어야 합니다".into()); }
    let script = if windows { "스크립트 파일을 만들고 그 안에서 받아 쓰세요(.ps1은 $args[0], .cmd는 %1)" } else { "스크립트 파일을 만들고 그 안에서 $1처럼 받아 쓰세요" };
    if let Some(w) = reader(body) { return Err(format!("{w}에 {{prompt}}를 넘기면 설명 글이 명령으로 실행될 수 있어 쓸 수 없습니다. {script}")); }
    let (mut quote, mut from, mut it) = (None, 0, body.char_indices());
    while let Some((i, c)) = it.next() {
        match quote {
            Some('\'') if c != '\'' => {}
            Some(q) if c == q => {
                let t = &body[from..i];
                if q == '\'' && NAMES.iter().any(|n| t.contains(&format!("{{{n}}}")) && t != format!("{{{n}}}")) { return Err(format!("작은따옴표 안에 다른 글과 함께 적은 {{prompt}} 같은 표시는 채워지지 않습니다. 큰따옴표로 묶거나, {script}")); }
                quote = None;
            }
            _ if c == if windows { '`' } else { '\\' } => { it.next(); }   // 바로 뒤의 따옴표를 글자로 만드는 기호
            None if c == '"' || c == '\'' => (quote, from) = (Some(c), i + 1),
            None if windows && body[i..].starts_with("&&") => return Err("윈도우의 PowerShell에서는 &&로 이을 수 없습니다. ;으로 잇거나, 스크립트 파일을 만들어 쓰세요".into()),
            _ => {}
        }
    }
    Ok(())
}
/// 받은 글을 다시 명령으로 풀이하는 프로그램이 명령에 들어 있으면 그 이름.
fn reader(body: &str) -> Option<String> {
    let words: Vec<&str> = body.split(|c: char| c.is_whitespace() || "|;&()`\"'".contains(c)).filter(|w| !w.is_empty()).collect();
    let name = |w: &str| { let w = w.rsplit(['/', '\\']).next().unwrap_or(w).to_lowercase(); w.strip_suffix(".exe").map(Into::into).unwrap_or(w) };
    let has = |x: &str| words.iter().any(|w| w.eq_ignore_ascii_case(x));
    words.iter().enumerate().map(|(i, w)| (name(w), &words[i + 1..])).find(|(p, rest)| {
        // (뒤의 글을 명령으로 푸는 선택 사항, 뒤에 값이 하나 따라오는 것, 거기서부터는 다른 프로그램의 것)
        let (runs, takes, ends) = match p.as_str() {
            "ssh" | "eval" | "osascript" | "invoke-expression" | "iex" => return true,
            "powershell" | "pwsh" => return !has("-file"),
            "wsl" => return !has("-e") && !has("--exec"),   // 이것이 없으면 리눅스의 셸을 거친다
            "cmd" => return rest.iter().take_while(|w| w.starts_with('/')).any(|w| w.get(..2).is_some_and(|f| ["/c", "/k"].contains(&f.to_lowercase().as_str()))),
            "sh" | "bash" | "zsh" | "fish" | "dash" | "ksh" => ("c", "oO", ""),
            "node" | "bun" => ("ep", "rC", ""),
            "perl" => ("eE", "IMmiFx", ""),
            "ruby" => ("e", "IrECFix", ""),
            p if p == "py" || p.strip_prefix("python").is_some_and(|v| v.chars().all(|c| c.is_ascii_digit() || ".w".contains(c))) => ("c", "WX", "m"),
            _ => return false,
        };
        let mut value = false;
        for w in *rest {
            if std::mem::take(&mut value) && !w.starts_with('-') { continue; }
            let Some(f) = w.strip_prefix(['-', '+']) else { return false };   // 여기부터는 스크립트와 거기에 넘기는 값이다
            if f.starts_with('-') { if ["-eval", "-print", "-command", "-init-command"].iter().any(|x| f.starts_with(x)) { return true; } continue; }
            for (i, c) in f.char_indices() {
                if runs.contains(c) { return true; }
                if ends.contains(c) { return false; }
                // -Wignore처럼 이어 적은 값은 건너뛴다. 셸의 -o는 묶음의 가운데 있어도 값이 다음 낱말에 온다.
                if takes.contains(c) { value = takes == "oO" || i + 1 == f.len(); if takes != "oO" { break; } }
            }
        }
        false
    }).map(|x| x.0)
}
/// 글자를 명령에 직접 끼우지 않고 환경 변수로 넘긴다. 따옴표나 $가 들어 있어도 셸은 글로만 본다.
/// 다만 그 글을 받은 프로그램이 다시 명령으로 풀이하면 막을 수 없어서, 그런 명령은 `reader`가 거른다.
fn command(body: &str, windows: bool) -> (&'static str, Vec<String>) {
    let mut cmd = body.trim().to_string();
    for n in NAMES {
        // 윈도우는 PowerShell의 변수를 쓴다. 중괄호가 없으면 바로 뒤에 붙은 글자(x, 한글)까지 변수의 이름으로 읽는다.
        let var = if windows { format!("${{env:DC_{}}}", n.to_uppercase()) } else { format!("\"${{DC_{}}}\"", n.to_uppercase()) };
        for q in [format!("\"{{{n}}}\""), format!("'{{{n}}}'"), format!("{{{n}}}")] { cmd = cmd.replace(&q, &var); }
    }
    if !windows { return ("/bin/zsh", vec!["-lc".into(), cmd]); }
    if cmd.starts_with(['"', '\'']) { cmd.insert_str(0, "& "); }   // 따옴표로 시작하면 PowerShell은 프로그램이 아니라 글로 본다
    // 한국어 윈도우의 글자표로 주고받으면 한글이 깨진다. 스크립트 파일(.ps1, npx)은 따로 허락하지 않으면 처음부터 막혀 있다.
    ("powershell.exe", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &format!("$OutputEncoding=[Console]::OutputEncoding=New-Object Text.UTF8Encoding; {cmd}")].map(Into::into).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn m(t: &str, body: &str) -> Maker { Maker { id: "a".into(), name: "시험".into(), r#type: t.into(), makes: "image".into(), address: "http://127.0.0.1:1".into(), body: body.into() } }
    #[test]
    fn 작업_흐름을_채운다() {
        let v = Values { prompt: "고양이".into(), seconds: 2.0, width: 576, height: 1024, image: None, seed: 7 };
        let g = m("comfy", r#"{"1":{"class_type":"KSampler","inputs":{"positive":["2",0],"negative":["3",0],"seed":1}},"2":{"class_type":"CLIPTextEncode","inputs":{"text":"old"}},"3":{"class_type":"CLIPTextEncode","inputs":{"text":"bad"}},"4":{"class_type":"EmptyLatentImage","inputs":{"width":1024,"height":576}}}"#).graph(&v).unwrap();
        assert_eq!((g["2"]["inputs"]["text"].as_str(), g["3"]["inputs"]["text"].as_str(), g["1"]["inputs"]["seed"].as_i64(), g["4"]["inputs"]["width"].as_i64()), (Some("고양이"), Some("bad"), Some(7), Some(576)));
        let g = m("comfy", r#"{"1":{"class_type":"X","inputs":{"a":"{{prompt}}!","n":"{{frames}}"}}}"#).graph(&v).unwrap();
        assert_eq!((g["1"]["inputs"]["a"].as_str(), g["1"]["inputs"]["n"].as_i64()), (Some("고양이!"), Some(49)));
        assert!(m("comfy", r#"{"nodes":[]}"#).problem().is_err() && m("command", "x {prompt}").problem().is_err() && m("sd", "").problem().is_ok());
    }
    #[test]
    fn 위험한_명령과_먼_주소를_거른다() {
        for ok in ["bash -euo pipefail make.sh -c {prompt} {output}", "python3 -m pkg -c cfg {prompt} {output}", "python3 -mpkg.cli -c cfg {prompt} {output}", "python3.12 -u -Wignore::DeprecationWarning gen.py {prompt} {output}", "node --max-old-space-size=8000 gen.js -p {prompt} {output}", "perl -MTime::HiRes gen.pl {prompt} {output}", "wsl -d Ubuntu --exec gen {prompt} {output}", "echo \"it's {prompt}\" > '{output}'", "mflux --prompt {prompt} --output {output}", "~/bin/make.sh {prompt} {output}", "python3 gen.py --config x --prompt {prompt} -o {output}", "/opt/x/bash-tool {prompt} {output}", "bash -e make.sh {prompt} {output}", "pwsh -NoProfile -File make.ps1 {prompt} {output}"] { assert!(m("command", ok).problem().is_ok(), "{ok}"); }
        for bad in ["bash -l -c \"gen {prompt} {output}\"", "bash -euo pipefail -c \"gen {prompt} {output}\"", "bash -o pipefail -c \"{prompt} {output}\"", "bash -euxc \"{prompt} {output}\"", "bash -oc pipefail \"{prompt} {output}\"", "fish --command=\"{prompt} {output}\"", "python3 -u -c x {prompt} {output}", "python3 -W ignore -c x {prompt} {output}", "python3 -X utf8 -c x {prompt} {output}", "/usr/bin/python3.12 -Bc x {prompt} {output}", "py -3 -c x {prompt} {output}", "node -r x/y --eval x {prompt} {output}", "bun -e x {prompt} {output}", "perl -Ilib -lane x {prompt} {output}", "cmd /d /C gen {prompt} {output}", "cmd.exe /v:on /c gen {prompt} {output}", "wsl gen {prompt} {output}", r#"curl -d '{"prompt":"{prompt}"}' -o {output}"#, "gen '{prompt}{seed}' {output}", "ssh gpu gen {prompt} > {output}", "sh -c \"gen {prompt}\" > {output}", "/bin/bash -lc 'gen {prompt}' > {output}", "eval gen {prompt} {output}", "cat x | zsh -c {prompt} {output}", "python3 -c {prompt} > {output}", "cmd.exe /c gen {prompt} {output}", "pwsh -NoProfile gen {prompt} {output}"] { assert!(m("command", bad).problem().is_err(), "{bad}"); }
        assert_eq!(strip("고양이 \"&calc|a>b%PATH%\n끝\\ \\"), "고양이   calc a b PATH  끝");
        assert_eq!((plain("--help").as_str(), plain("a-b").as_str()), (" --help", "a-b"));
        let at = |a: &str| Maker { address: a.into(), ..m("sd", "") };
        assert!(at("http://192.168.0.7:7860").problem().is_ok() && at("http://example.com").problem().is_err() && at("https://example.com/a").problem().is_ok());
        assert_eq!((at("http://127.0.0.1:7860").away(), at("https://example.com:9/a").away(), at("https://10.0.0.2").away()), (None, Some("example.com".into()), None));
    }
    #[test]
    fn 윈도우의_명령을_짓는다() {
        let w = |t: &str| { let (bin, args) = command(t, true); assert_eq!((bin, &args[..4]), ("powershell.exe", &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command"].map(String::from)[..])); args[4].split_once("; ").unwrap().1.to_string() };
        assert_eq!(w("gen --size {width}x{height} --text \"{prompt}를 그려\" -o '{output}'"), "gen --size ${env:DC_WIDTH}x${env:DC_HEIGHT} --text \"${env:DC_PROMPT}를 그려\" -o ${env:DC_OUTPUT}");
        assert_eq!(w(r#" "C:\Program Files\gen\gen.exe" -p "{prompt}" -o {output}"#), r#"& "C:\Program Files\gen\gen.exe" -p ${env:DC_PROMPT} -o ${env:DC_OUTPUT}"#);
        assert_eq!(w("'C:\\a b\\gen.exe' {prompt} {output}"), "& 'C:\\a b\\gen.exe' ${env:DC_PROMPT} ${env:DC_OUTPUT}");
        // 저장할 때 알려 주는 것들. 역슬래시로 끝나는 폴더 뒤의 따옴표는 글자가 아니다.
        assert!(safe(r#"cd "C:\gen\"; .\gen.ps1 {prompt} {output}"#, true).is_ok() && safe("gen \"a && b\" {prompt} {output}", true).is_ok() && safe("cd x && gen {prompt} {output}", false).is_ok());
        assert!(safe("cd x && gen {prompt} {output}", true).unwrap_err().contains("&&") && safe("pwsh -c {prompt} {output}", true).unwrap_err().contains("$args[0]") && safe("sh -c {prompt} {output}", false).unwrap_err().contains("$1"));
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn 명령에_글자를_안전하게_넘긴다() {
        let odd = "a\"; echo 바뀜 `date` $HOME '";
        let make = async |body: &str| m("command", body).run(odd, 1.0, (100, 100), None, |_| {}).await;
        let (ext, Made::File(f)) = make("printf %s {prompt} > '{output}'").await.unwrap() else { panic!() };
        assert_eq!((ext.as_str(), std::fs::read_to_string(&f.0).unwrap().as_str()), ("png", odd));
        // 실패한 명령이 만들다 만 파일은 남지 않는다. 검사를 거치지 않은 예전 명령은 돌리기 전에 막는다.
        let e = make("echo {output}; echo 반쪽 {prompt} > {output}; exit 3").await.err().unwrap();
        let left = e.split_whitespace().find(|w| w.ends_with(".png")).unwrap();
        assert!(e.contains("(3)") && !Path::new(left).exists(), "{e}");
        assert!(make("bash -l -c \"echo {prompt} > {output}\"").await.err().unwrap().contains("bash"));
    }
}
