#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod asks;
mod awake;
mod capture;
mod clips;
mod connect;
mod engines;
mod lang;
mod log;
mod make;
mod mcp;
mod motion;
mod prefs;
mod projects;
mod rank;
mod remote;
mod shell;
mod social;
mod state;
mod talk;
mod tell;
mod tools;
mod voices;
mod youtube;
mod insta;
#[cfg(all(test, target_os = "macos"))]
mod tests;

use lang::told;
use asks::Who;
use duocut_ai::{config::Job, Choice, Provider};
use duocut_core::Project;
use duocut_engine::{Engine, Mark, NativeStage, Stage};
use duocut_messenger::Kind;
use serde_json::{json, Value};
use state::{lock, Core, Res};
use std::{path::PathBuf, sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc, Mutex}};
use tauri::{Emitter, Manager, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

type S<'a> = tauri::State<'a, Arc<Core>>;

async fn work<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> { tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())? }

#[tauri::command]
async fn tool(c: S<'_>, name: String, args: Value) -> Res<String> { let c = c.inner().clone(); work(move || tools::run(&c, Who::User, &name, &args)).await }
#[tauri::command]
async fn view(c: S<'_>) -> Res<Value> { let c = c.inner().clone(); work(move || Ok(c.view())).await }
#[tauri::command]
async fn media(c: S<'_>) -> Res<Value> { let c = c.inner().clone(); work(move || c.media()).await }
/// 파일 고르기. kinds: video, image, sound, json
#[tauri::command]
async fn pick(app: tauri::AppHandle, title: String, kinds: Vec<String>, many: bool) -> Res<Vec<String>> {
    work(move || {
        let ext: Vec<&str> = kinds.iter().flat_map(|k| match k.as_str() { "video" => state::VIDEO, "image" => state::pictures(), "sound" => state::SOUND, "text" => &["txt", "md", "srt", "vtt"], _ => &["json"] }).copied().collect();
        let d = app.dialog().file().set_title(title).add_filter(told("파일"), &ext);
        let v = if many { d.blocking_pick_files().unwrap_or_default() } else { d.blocking_pick_file().into_iter().collect() };
        Ok(v.into_iter().filter_map(|f| f.into_path().ok()).map(|p| p.to_string_lossy().into()).collect())
    }).await
}
#[tauri::command]
async fn pick_folder(app: tauri::AppHandle, title: String) -> Res<Option<PathBuf>> { work(move || Ok(app.dialog().file().set_title(title).blocking_pick_folder().and_then(|f| f.into_path().ok()))).await }
#[tauri::command]
async fn home(c: S<'_>) -> Res<Value> { let c = c.inner().clone(); work(move || Ok(json!({ "projects": projects::list(&c), "broken": projects::broken(&c) }))).await }
/// 녹화 폴더의 영상들. 네트워크 폴더면 오래 걸릴 수 있어서, 프로젝트 목록은 먼저 보이게 따로 준다.
#[tauri::command]
async fn recordings(c: S<'_>) -> Res<Value> { let c = c.inner().clone(); work(move || Ok(c.recorded())).await }
/// 고른 영상과 폴더를 한꺼번에 살펴본다(순위 쇼츠)
#[tauri::command]
async fn look(c: S<'_>, paths: Vec<String>) -> Res<Vec<Value>> { let c = c.inner().clone(); work(move || Ok(rank::look(&c, &paths))).await }
#[tauri::command]
async fn assets(c: S<'_>) -> Res<Vec<Value>> { let c = c.inner().clone(); work(move || Ok(clips::assets(&c))).await }
#[tauri::command]
async fn source_thumb(c: S<'_>, path: String, at: f64) -> Res<String> { let c = c.inner().clone(); work(move || c.thumb_at(&path, at)).await }
#[tauri::command]
async fn thumb(c: S<'_>, path: String) -> Res<String> { let c = c.inner().clone(); work(move || c.thumb(&path)).await }
/// 편집 목록의 그림은 바뀔 수 있어서 기억하지 않는다.
#[tauri::command]
async fn picture(c: S<'_>, path: String) -> Res<String> { let c = c.inner().clone(); work(move || if path.ends_with(".jpg") { c.engine.thumb(&path, 0.0, 360.0) } else { c.thumb(&path) }).await }
#[tauri::command]
async fn make_options(c: S<'_>) -> Res<Value> { let c = c.inner().clone(); work(move || Ok(make::options(&c))).await }
/// 돈이 드는 만들기면 어림한 금액.
#[tauri::command]
fn make_cost(c: S, r: make::Request) -> Res<Option<String>> { make::cost(&c, r) }
#[tauri::command]
async fn paid_voices(provider: Provider) -> Res<Vec<(String, String)>> { if provider == Provider::Gemini { Ok(duocut_ai::gen::GEMINI_VOICES.map(|v| (v.into(), v.into())).to_vec()) } else { duocut_ai::gen::voices().await } }
/// 목소리 탭과 올리기 탭이 고를 것들
#[tauri::command]
async fn voice_options(c: S<'_>) -> Res<Value> { let c = c.inner().clone(); work(move || Ok(json!({ "voice": voices::options(&c), "social": social::options() }))).await }
/// 녹음한 시간과 소리 크기. 녹음하고 있지 않으면 null.
#[tauri::command]
async fn recording(c: S<'_>) -> Res<Option<(f64, f64)>> { Ok(c.engine.recording()) }
// 촬영. 사람만 쓴다(도구 목록에는 없다).
#[tauri::command]
async fn capture_sources(c: S<'_>) -> Res<Value> { let c = c.inner().clone(); work(move || capture::sources(&c)).await }
/// 구성대로 장치를 열어 미리보기를 시작한다. 처음 쓰는 장치는 여기서 운영체제가 허락을 묻는다.
#[tauri::command]
async fn capture_open(c: S<'_>, setup: duocut_engine::Setup) -> Res<Value> { let c = c.inner().clone(); work(move || capture::open(&c, setup)).await }
#[tauri::command]
async fn capture_close(c: S<'_>) -> Res<()> { let c = c.inner().clone(); work(move || { capture::close(&c); Ok(()) }).await }
/// 장치 하나의 새 미리보기 장면. stage_frame과 같은 꼴이다: 앞 8바이트는 장면 번호(f64), 그 뒤는 JPEG. 새 장면이 없으면 빈 답.
#[tauri::command]
async fn capture_frame(c: S<'_>, id: String, after: u64) -> Result<tauri::ipc::Response, String> {
    let mut b = Vec::new();
    if let Some((n, jpeg)) = c.engine.capture_frame(&id, after) { b.reserve(8 + jpeg.len()); b.extend_from_slice(&(n as f64).to_le_bytes()); b.extend_from_slice(&jpeg); }
    Ok(tauri::ipc::Response::new(b))
}
#[tauri::command]
async fn capture_start(c: S<'_>) -> Res<Vec<String>> { let c = c.inner().clone(); work(move || capture::start(&c)).await }
#[tauri::command]
async fn capture_state(c: S<'_>) -> Res<Value> { Ok(capture::state(&c)) }
/// 찍기를 마치고 그 녹화를 편집으로 연다.
#[tauri::command]
async fn capture_stop(c: S<'_>) -> Res<Value> { let c = c.inner().clone(); work(move || capture::stop(&c)).await }
/// 촬영 화면의 장면을 바꾼다. 찍는 중이면 그 시각을 적는다. 사람만 쓴다(도구에는 없다).
#[tauri::command]
async fn capture_scene(c: S<'_>, id: String) -> Res<Value> { capture::scene(&c, &id) }
/// 이 구성의 소스들(편집에서 보일 번호와 이름)과 기본 장면
#[tauri::command]
async fn capture_default_scenes(setup: duocut_engine::Setup) -> Res<Value> { Ok(capture::plan(&setup)) }
#[tauri::command]
async fn capture_setups(c: S<'_>) -> Res<Value> { let p = lock(&c.prefs).clone(); Ok(json!({ "setups": p.setups, "last": p.setup })) }
#[tauri::command]
async fn capture_save_setup(c: S<'_>, name: String, setup: duocut_engine::Setup) -> Res<Vec<capture::Saved>> { capture::save(&c, &name, setup) }
#[tauri::command]
async fn capture_delete_setup(c: S<'_>, name: String) -> Res<Vec<capture::Saved>> { capture::delete(&c, &name) }
/// 화면(웹)에서 난 오류나 알림(미리보기 방식 등)을 기록에 남긴다.
#[tauri::command]
fn note(text: String) { log::add(&format!("화면: {text}")); }
#[tauri::command]
fn answer(c: S, id: String, how: String) { c.asks.answer(&id, &how); }
/// 폴더나 파일을 파일 탐색기에서 보여 준다. 글 파일은 글 편집기로 연다.
#[tauri::command]
async fn reveal(app: tauri::AppHandle, c: S<'_>, path: String) -> Res<()> {
    let make = |p: PathBuf| std::fs::create_dir_all(&p).map(|_| p).map_err(|e| format!("폴더를 만들지 못했습니다: {e}"));
    let p = match path.as_str() {
        "assets" => make(c.assets())?, "exports" => make(c.exports())?, "recordings" => make(c.recordings())?, "data" => c.data.clone(),
        "log" => log::path().ok_or("기록이 없습니다")?.into(),
        "notices" => notices(&app, &c.data).ok_or("이 앱에는 고지 파일이 들어 있지 않습니다. 저장소의 도구(tools/notices)로 만들 수 있습니다")?,
        p => p.into(),
    };
    if !p.exists() { return Err(format!("찾을 수 없습니다: {}", p.display())); }
    let text = p.extension().is_some_and(|e| e == "txt" || e == "log");
    #[cfg(target_os = "macos")] let mut k = { let mut k = std::process::Command::new("/usr/bin/open"); if text { k.arg("-t"); } else if p.is_file() { k.arg("-R"); } k.arg(&p); k };
    #[cfg(windows)] let mut k = if text { let mut k = std::process::Command::new("notepad.exe"); k.arg(&p); k } else { let mut k = std::process::Command::new("explorer.exe"); if p.is_file() { k.arg("/select,").arg(&p); } else { k.arg(&p); } k };
    k.spawn().map(|_| ()).map_err(|e| e.to_string())
}
/// 나레이션 대본으로 쓸 글 파일을 읽는다. 사용자가 방금 고른 파일이다.
#[tauri::command]
async fn read_text(path: String) -> Res<String> {
    work(move || {
        let p = PathBuf::from(&path);
        if !p.extension().is_some_and(|e| ["txt", "md", "srt", "vtt"].contains(&&*e.to_string_lossy().to_lowercase())) { return Err("글 파일(txt, md, srt, vtt)을 골라 주세요".into()); }
        if p.metadata().map_err(|_| "파일을 읽지 못했습니다")?.len() > 1 << 20 { return Err("파일이 너무 큽니다. 1MB까지 읽을 수 있습니다".into()); }
        String::from_utf8(std::fs::read(&p).map_err(|e| format!("파일을 읽지 못했습니다: {e}"))?).map(|t| t.trim_start_matches('\u{feff}').replace("\r\n", "\n")).map_err(|_| "글자를 알아볼 수 없습니다. 파일을 UTF-8로 저장해 주세요".into())
    }).await
}
/// 고른 목소리로 한 마디를 읽어 들려준다. (형식, base64)
#[tauri::command]
async fn voice_sample(c: S<'_>, r: make::Request) -> Res<(String, String)> { let c = c.inner().clone(); work(move || voices::sample(&c, r)).await }
/// 안내에 나오는 주소를 브라우저로 연다. 화면이 준 주소를 그대로 열지 않고 정해 둔 것만 연다.
#[tauri::command]
async fn visit(c: S<'_>, what: String) -> Res<()> {
    let url = match what.as_str() { "botfather" => "https://t.me/BotFather".to_string(), "discordApps" => "https://discord.com/developers/applications".into(), "code" => env!("CARGO_PKG_REPOSITORY").into(), "issues" => concat!(env!("CARGO_PKG_REPOSITORY"), "/issues").into(), "discord" => remote::link(&c, Kind::Discord).ok_or("아직 봇과 이어지지 않았습니다")?,
        "releases" => concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest").into(), "connect" => format!("{}/blob/main/docs/{}connect.md", env!("CARGO_PKG_REPOSITORY"), if lang::foreign() { "" } else { "ko/" }),
        "claudeInstall" => format!("https://code.claude.com/docs/{}/terminal-guide", if lang::foreign() { "en" } else { "ko" }), "codexInstall" => if lang::foreign() { "https://learn.chatgpt.com/docs/codex/cli" } else { "https://learn.chatgpt.com/ko-KR/docs/codex/cli" }.into(),
        "anthropicKey" => "https://platform.claude.com/keys/api-keys".into(), "openaiKey" => "https://platform.openai.com/api-keys".into(), "geminiKey" => "https://aistudio.google.com/apikey".into(), "elevenlabsKey" => "https://elevenlabs.io/app/developers/api-keys".into(),
        "ollama" => "https://ollama.com/download".into(), "lmstudio" => "https://lmstudio.ai/download".into(), "node" => "https://nodejs.org/en/download".into(), "youtubeUpload" => "https://www.youtube.com/upload".into(), "googleProject" => "https://console.cloud.google.com/projectcreate".into(), "googleApi" => "https://console.cloud.google.com/apis/library/youtube.googleapis.com".into(), "googleAuth" => "https://console.cloud.google.com/auth/overview".into(), "googleClients" => "https://console.cloud.google.com/auth/clients".into(),
        "googleApps" => "https://myaccount.google.com/connections".into(), "youtubeTerms" => "https://www.youtube.com/t/terms".into(), "googlePrivacy" => "https://policies.google.com/privacy".into(), "youtubeStudio" => "https://studio.youtube.com/".into(), "privacy" => format!("{}/blob/main/docs/{}privacy.md", env!("CARGO_PKG_REPOSITORY"), if lang::foreign() { "" } else { "ko/" }),
        "metaApps" => "https://developers.facebook.com/apps/".into(), "metaExplorer" => "https://developers.facebook.com/tools/explorer/".into(), "metaPrivacy" => "https://www.facebook.com/privacy/policy/".into(), "instaTerms" => "https://help.instagram.com/581066165581870".into(), "instaGuide" => concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/docs/connect.md#인스타그램-계정").into(),
        "instagram" => "https://www.instagram.com/".into(), "tiktokUpload" => "https://www.tiktok.com/upload".into(), "mic" if cfg!(target_os = "macos") => "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone".into(), "camera" if cfg!(target_os = "macos") => "x-apple.systempreferences:com.apple.preference.security?Privacy_Camera".into(), "screen" if cfg!(target_os = "macos") => "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture".into(), "connectors" => "https://claude.ai/customize/connectors".into(), _ => return Err("모르는 주소입니다".into()) };
    browse(&url)
}
fn browse(url: &str) -> Res<()> {
    #[cfg(target_os = "macos")] let r = std::process::Command::new("/usr/bin/open").arg(url).spawn();
    #[cfg(windows)] let r = std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

// 인스타그램
#[tauri::command]
async fn insta_view(c: S<'_>) -> Res<Value> { Ok(insta::view(&c)) }
/// 편집 시간의 한 자리가 완성 영상의 몇 초인지. 표지를 고를 때 쓴다
#[tauri::command]
async fn insta_cover(c: S<'_>, time: f64) -> Res<f64> { let p = c.need()?; Ok(duocut_core::Project::out_time(&p.segments(), time)) }
#[tauri::command]
async fn insta_connect(c: S<'_>, app: String, secret: String, token: String, pick: Option<String>) -> Res<Value> { insta::connect(&c, &app, &secret, &token, pick).await }
#[tauri::command]
async fn insta_disconnect(c: S<'_>) -> Res<String> { insta::disconnect(&c).await }
#[tauri::command]
async fn insta_upload(c: S<'_>, u: insta::Upload) -> Res<()> { let c = c.inner().clone(); work(move || insta::upload(&c, u)).await }
/// what: upload(올리기 멈춤), done(끝난 알림 치우기), open(올린 릴스 열기)
#[tauri::command]
async fn insta_do(c: S<'_>, what: String) -> Res<()> {
    match what.as_str() { "upload" => insta::stop(&c), "done" => insta::clear(&c), "open" => browse(insta::view(&c)["sending"]["link"].as_str().unwrap_or("https://www.instagram.com/"))?, _ => return Err("모르는 일입니다".into()) }
    Ok(())
}

// 유튜브
#[tauri::command]
async fn youtube_view(c: S<'_>) -> Res<Value> { Ok(youtube::view(&c)) }
#[tauri::command]
async fn youtube_client(c: S<'_>, id: String, secret: String) -> Res<()> { let c = c.inner().clone(); work(move || youtube::client(&c, &id, &secret)).await }
#[tauri::command]
async fn youtube_file(c: S<'_>, path: String) -> Res<()> { let c = c.inner().clone(); work(move || youtube::client_file(&c, &path)).await }
#[tauri::command]
async fn youtube_connect(c: S<'_>) -> Res<String> { youtube::connect(&c, browse).await }
#[tauri::command]
async fn youtube_disconnect(c: S<'_>, all: bool) -> Res<String> { youtube::disconnect(&c, all).await }
#[tauri::command]
async fn youtube_upload(c: S<'_>, u: youtube::Upload) -> Res<()> { let c = c.inner().clone(); work(move || youtube::upload(&c, u)).await }
/// what: login(로그인 기다리기 그만), upload(올리기 멈춤), done(끝난 알림 치우기), open(올린 영상 열기)
#[tauri::command]
async fn youtube_do(c: S<'_>, what: String) -> Res<()> {
    match what.as_str() { "login" => youtube::give_up(&c), "upload" => youtube::stop(&c), "done" => youtube::clear(&c), "open" => browse(youtube::view(&c)["sending"]["link"].as_str().ok_or("올린 영상이 없습니다")?)?, _ => return Err("모르는 일입니다".into()) }
    Ok(())
}
/// 함께 들어 있는 남의 코드의 고지문. 맥은 앱 묶음의 Resources에 있다. 윈도우는 실행 파일 하나만 나눠 주므로 그 안에 넣어 두고(build.rs), 저장 폴더에 꺼내서 보여 준다.
fn notices(app: &tauri::AppHandle, data: &std::path::Path) -> Option<PathBuf> {
    const TEXT: &str = include_str!(concat!(env!("OUT_DIR"), "/notices.txt"));
    const NAME: &str = "THIRD-PARTY-NOTICES.txt";
    if !TEXT.is_empty() { let f = data.join(NAME); return std::fs::write(&f, TEXT).is_ok().then_some(f); }
    let exe = std::env::current_exe().ok()?;
    [exe.parent()?.join("../Resources"), exe.parent()?.into(), app.path().resource_dir().ok()?].into_iter().map(|d| d.join(NAME)).find(|f| f.is_file())
}

// 설정 > 일반
#[tauri::command]
async fn general(c: S<'_>) -> Res<Value> { Ok(c.general()) }
#[tauri::command]
async fn set_folder(c: S<'_>, what: String, path: Option<PathBuf>) -> Res<()> { c.set_folder(&what, path) }
#[tauri::command]
async fn set_language(c: S<'_>, language: String) -> Res<()> { c.set_language(&language) }
#[tauri::command]
async fn habits(c: S<'_>) -> Res<Value> { Ok(c.habits()) }
#[tauri::command]
async fn set_pref(#[allow(unused)] app: tauri::AppHandle, c: S<'_>, key: String, value: Value) -> Res<()> {
    c.set_pref(&key, &value)?;
    // 화면의 말을 바꾸면 맥의 위쪽 메뉴도 새로 만든다. 메뉴는 앞의 실에서만 바꿀 수 있다.
    #[cfg(target_os = "macos")] if key == "screen" { let h = app.clone(); let _ = app.run_on_main_thread(move || { let _ = menu(&h).and_then(|m| h.set_menu(m)); }); }
    Ok(())
}
/// 새 편집의 처음 설정. change가 없으면 모두 처음 값으로 돌린다.
#[tauri::command]
async fn set_start(c: S<'_>, change: Option<serde_json::Map<String, Value>>) -> Res<()> { c.set_start(change.as_ref()) }
#[tauri::command]
async fn start_here(c: S<'_>) -> Res<()> { c.start_here() }
/// 깃허브에 새 판이 나왔는지 본다. 사람이 단추를 눌렀을 때만 묻고, 이 컴퓨터에 대한 것은 보내지 않는다.
#[tauri::command]
async fn newest() -> Res<Value> {
    let api = env!("CARGO_PKG_REPOSITORY").replace("https://github.com/", "https://api.github.com/repos/") + "/releases/latest";
    let no = |_| "깃허브에 닿지 못했습니다. 인터넷 연결을 확인해 주세요".to_string();
    let r = reqwest::Client::builder().user_agent("DuoCut").timeout(std::time::Duration::from_secs(15)).build().map_err(no)?.get(api).send().await.map_err(no)?;
    if !r.status().is_success() { return Err(format!("깃허브가 답하지 않았습니다 ({}). 잠시 뒤 다시 해 주세요", r.status().as_u16())); }
    let v = r.json::<Value>().await.map_err(no)?["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_string();
    Ok(json!({ "version": v, "newer": later(&v, env!("CARGO_PKG_VERSION")) }))
}
/// a가 b보다 뒤에 나온 판인지. 읽지 못한 번호는 새것으로 보지 않는다.
fn later(a: &str, b: &str) -> bool { let n = |s: &str| s.split('.').map(|x| x.parse::<u32>().ok()).collect::<Option<Vec<_>>>(); n(a).zip(n(b)).is_some_and(|(a, b)| a > b) }
/// 바깥 AI에서 지시받기를 켜고 끈다. fresh면 열쇠를 새로 만든다.
#[tauri::command]
async fn set_outside(c: S<'_>, on: bool, fresh: bool) -> Res<()> { c.set_outside(on, fresh) }

// 설정 > 메신저
#[tauri::command]
async fn remote_view(c: S<'_>) -> Res<Value> { Ok(remote::view(&c)) }
/// 토큰은 운영체제의 보관함에만 넣는다. 되돌려 주는 길은 만들지 않는다.
#[tauri::command]
async fn remote_connect(c: S<'_>, kind: Kind, token: String) -> Res<()> { let c = c.inner().clone(); work(move || remote::connect(&c, kind, &token)).await }
#[tauri::command]
async fn remote_disconnect(c: S<'_>, kind: Kind) -> Res<()> { let c = c.inner().clone(); work(move || remote::disconnect(&c, kind)).await }
#[tauri::command]
async fn remote_code(c: S<'_>, kind: Kind) -> Res<()> { remote::code(&c, kind) }
#[tauri::command]
async fn remote_set(c: S<'_>, kind: Kind, what: String, on: bool) -> Res<()> { remote::choose(&c, kind, &what, on) }
#[tauri::command]
async fn remote_test(c: S<'_>, kind: Kind) -> Res<()> { let c = c.inner().clone(); remote::test(&c, kind).await }

// 설정 > 로컬 모델, 바깥 도구
#[tauri::command]
async fn makers(c: S<'_>) -> Res<Vec<engines::Maker>> { Ok(engines::load(&c)) }
#[tauri::command]
async fn makers_save(c: S<'_>, list: Vec<engines::Maker>) -> Res<()> { engines::save(&c, list)?; c.changed(); Ok(()) }
#[tauri::command]
async fn maker_ping(maker: engines::Maker) -> Res<String> { Ok(maker.ping().await) }
#[tauri::command]
async fn read_flow(path: String) -> Res<String> { let m = std::fs::metadata(&path).map_err(|e| e.to_string())?; if m.len() > 5_000_000 || !path.to_lowercase().ends_with(".json") { return Err("작업 흐름 파일(json)이 아닙니다".into()); } std::fs::read_to_string(path).map_err(|e| e.to_string()) }
#[tauri::command]
async fn links(c: S<'_>) -> Res<Value> { let c = c.inner().clone(); work(move || Ok(connect::view(&c))).await }
#[tauri::command]
async fn links_save(c: S<'_>, saved: connect::Saved) -> Res<()> { connect::save(&c, &saved)?; c.asks.forget(Who::Ai); Ok(()) }   // "앱을 끌 때까지" 허락한 것은 그때 그 이름으로 연결한 곳에 한 것이다
#[tauri::command]
async fn link_key(id: String, key: String) -> Res<()> { work(move || duocut_ai::vault::set_link(&id, &key)).await }
/// claude.ai에 연결해 둔 도구를 찾는다. 다시 로그인해야 하는 것의 이름을 돌려준다.
#[tauri::command]
async fn find_links(c: S<'_>) -> Res<Vec<String>> {
    let found = duocut_ai::connectors(&c.data.join("ai")).await?;
    let mut s = connect::load(&c);
    s.known = found.iter().map(|f| f.0.clone()).collect();
    s.known.sort();
    s.on.retain(|n| s.known.contains(n));
    connect::save(&c, &s)?;
    Ok(found.into_iter().filter(|f| f.1).map(|f| f.0.replace("claude.ai ", "")).collect())
}

// 미리보기는 화면 줄기에서만 다룬다. async가 아닌 명령은 화면 줄기에서 돈다.
#[tauri::command]
fn place(w: WebviewWindow, pic: [f64; 4], view: [f64; 4]) -> Res<()> {
    #[cfg(target_os = "macos")] let p = w.ns_view().map_err(|e| e.to_string())?;
    #[cfg(windows)] let p = w.hwnd().map_err(|e| e.to_string())?.0;
    NativeStage::default().place(p, pic, view);
    Ok(())
}
#[tauri::command]
fn play(on: bool) { NativeStage::default().play(on) }
/// 결과 영상의 시간으로 옮겨 재생한다. 음수면 끝에서부터(아웃트로 보기).
#[tauri::command]
fn play_out(time: f64) { let s = NativeStage::default(); s.seek_out(time); s.play(true) }
#[tauri::command]
fn mark(what: Option<Mark>) { NativeStage::default().mark(what.as_ref()) }
#[tauri::command]
fn seek(c: S, time: f64) {
    lock(&c.at).0 = time;
    NativeStage::default().seek(time);
}
#[tauri::command]
fn now(c: S) -> Value {
    let s = NativeStage::default().state();
    if s.playing { lock(&c.at).0 = s.time; }
    let mut v = json!(s);
    // 윈도우에서는 엔진이 그린 장면을 화면(웹)이 받아 그린다.
    if NativeStage::default().soft() { v["soft"] = json!(true); }
    v
}
/// 그려서 넘기는 미리보기의 새 장면. 앞 8바이트는 장면 번호(f64), 그 뒤는 JPEG(없으면 지우라는 뜻). 새 장면이 없으면 빈 답.
#[tauri::command]
async fn stage_frame(after: u64) -> tauri::ipc::Response {
    let mut b = Vec::new();
    if let Some((n, jpeg)) = NativeStage::default().frame(after) {
        b.reserve(8 + jpeg.len());
        b.extend_from_slice(&(n as f64).to_le_bytes());
        b.extend_from_slice(&jpeg);
    }
    tauri::ipc::Response::new(b)
}
/// 미리보기의 소리: 결과 영상의 from초부터 seconds초(48kHz, 두 채널, 16비트).
#[tauri::command]
async fn stage_audio(from: f64, seconds: f64) -> tauri::ipc::Response { tauri::ipc::Response::new(NativeStage::default().audio(from, seconds)) }
#[tauri::command]
fn picked(c: S, what: Value) { lock(&c.at).1 = what; }

// AI
#[tauri::command]
async fn ai_view(c: S<'_>) -> Res<Value> { let c = c.inner().clone(); work(move || { let a = lock(&c.ai).clone(); Ok(json!({ "jobs": a.view() })) }).await }
#[tauri::command]
async fn ai_choose(c: S<'_>, job: Job, provider: Provider) -> Res<()> { c.set_ai(|a| a.choose(job, provider)) }
#[tauri::command]
async fn ai_edit(c: S<'_>, choice: Choice) -> Res<()> { c.set_ai(|a| a.edit(choice)) }
/// 열쇠는 운영체제의 보관함에만 넣는다. 되돌려 주는 길은 만들지 않는다.
#[tauri::command]
async fn ai_key(provider: Provider, key: String) -> Res<()> { work(move || duocut_ai::vault::set(provider, &key)).await }
#[tauri::command]
async fn ai_models(choice: Choice) -> Res<Vec<String>> { duocut_ai::models(&choice).await }
/// 지금 정말 이어지는지. 돈이 드는 요청은 보내지 않는다.
#[tauri::command]
async fn ai_check(choice: Choice) -> Res<String> { duocut_ai::check(&choice).await }
/// 이 컴퓨터에 깔아 둔 Claude Code나 Codex에 로그인되어 있는지. 모르면 null.
#[tauri::command]
async fn ai_signed(provider: Provider) -> Res<Option<bool>> { Ok(duocut_ai::signed(provider).await) }
#[tauri::command]
async fn ai_send(c: S<'_>, text: String, extra: Option<String>) -> Res<()> { talk::send(&c, text, extra, None).map(|_| ()) }
#[tauri::command]
async fn ai_stop(c: S<'_>) -> Res<()> { talk::stop(&c); Ok(()) }
#[tauri::command]
async fn ai_new(c: S<'_>) -> Res<()> { let c = c.inner().clone(); talk::reset(&c); Ok(()) }

/// 지금 꺼도 되는지. 하던 일이 있으면 창 위에서 묻고, 끄겠다고 하면 그때 끈다.
fn leave(app: &tauri::AppHandle) -> bool {
    static ASKING: AtomicBool = AtomicBool::new(false);
    let (Some(what), Some(w)) = (app.try_state::<Arc<Core>>().and_then(|c| c.doing()), app.get_webview_window("main")) else { return true };
    if ASKING.swap(true, Relaxed) { return false; }
    let _ = w.unminimize();
    let h = app.clone();
    // 창에 붙이지 않으면 맥이 따로 떠 있는 상자로 보여 주는데, 그 상자는 앱이 꺼져도 화면에 남는다.
    app.dialog().message(told(&format!("{what}입니다. 지금 끄면 하던 일이 사라집니다."))).title("DuoCut").parent(&w).buttons(MessageDialogButtons::OkCancelCustom(told("끄기"), told("계속하기")))
        .show(move |yes| { ASKING.store(false, Relaxed); if yes { let c = h.state::<Arc<Core>>().inner().clone(); tauri::async_runtime::spawn(async move { remote::bye(&c).await; h.exit(0); }); } });
    false
}
/// Dock의 '종료'와 로그아웃은 위의 메뉴나 창 닫기를 거치지 않는다. 그때도 하던 일이 있으면 먼저 묻게, 맥이 "꺼도 되나"를 묻는 자리에 답을 넣는다(tao에는 그 자리가 비어 있다).
#[cfg(target_os = "macos")]
fn ask_before_quit(app: &tauri::AppHandle) {
    use objc2::{ffi, runtime::{AnyClass, AnyObject, Imp, Sel}, sel};
    static APP: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();
    type Should = extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> usize;
    extern "C-unwind" fn should(_: &AnyObject, _: Sel, _: *mut AnyObject) -> usize { APP.get().is_none_or(leave) as usize }   // 1 = 꺼도 된다, 0 = 끄지 않는다
    let _ = APP.set(app.clone());
    let added = AnyClass::get(c"TaoAppDelegateParent").is_some_and(|c| unsafe { ffi::class_addMethod(c as *const AnyClass as *mut AnyClass, sel!(applicationShouldTerminate:), std::mem::transmute::<Should, Imp>(should), c"Q@:@".as_ptr()).as_bool() });
    if !added { log::add("Dock의 종료를 먼저 묻게 하지 못했습니다"); }
}
/// 맥의 위쪽 메뉴. 저절로 생기는 것은 영어라서 한국어로 다시 만든다. 글 칸의 복사·붙여넣기 단축키도 이 메뉴가 있어야 듣는다.
#[cfg(target_os = "macos")]
fn menu(app: &tauri::AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem as P, Submenu, WINDOW_SUBMENU_ID};
    let info = app.package_info();
    let (name, line) = (&info.name, P::separator(app)?);
    let about = AboutMetadata { name: Some(name.clone()), version: Some(info.version.to_string()), credits: Some(told("Rust로 만든 무료 오픈소스 영상 편집 앱입니다.")), ..Default::default() };
    Menu::with_items(app, &[
        &Submenu::with_items(app, name, true, &[&P::about(app, Some(&told(&format!("{name} 정보"))), Some(about))?, &line, &MenuItem::with_id(app, "settings", told("설정…"), true, Some("Cmd+,"))?, &line, &P::services(app, Some(&told("서비스")))?, &line,
            &P::hide(app, Some(&told(&format!("{name} 가리기"))))?, &P::hide_others(app, Some(&told("기타 가리기")))?, &P::show_all(app, Some(&told("모두 보기")))?, &line, &MenuItem::with_id(app, "quit", told(&format!("{name} 종료")), true, Some("Cmd+Q"))?])?,
        &Submenu::with_items(app, told("편집"), true, &[&P::undo(app, Some(&told("실행 취소")))?, &P::redo(app, Some(&told("다시 실행")))?, &line, &P::cut(app, Some(&told("오려두기")))?, &P::copy(app, Some(&told("복사하기")))?, &P::paste(app, Some(&told("붙여넣기")))?, &P::select_all(app, Some(&told("모두 선택")))?])?,
        &Submenu::with_items(app, told("보기"), true, &[&P::fullscreen(app, Some(&told("전체 화면")))?])?,
        &Submenu::with_id_and_items(app, WINDOW_SUBMENU_ID, told("윈도우"), true, &[&P::minimize(app, Some(&told("최소화")))?, &P::maximize(app, Some(&told("확대/축소")))?, &line, &P::close_window(app, Some(&told("윈도우 닫기")))?])?,
    ])
}

#[cfg(windows)]
const WEBVIEW2: &str = "https://developer.microsoft.com/microsoft-edge/webview2/consumer/";

fn main() {
    // 윈도우의 앱에는 터미널이 없어서, 갑자기 멈춘 까닭을 기록에 남긴다.
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| { log::add(&format!("멈춤: {i}")); usual(i); }));
    let app = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let app = app.on_menu_event(|app, e| match e.id().as_ref() { "quit" => if leave(app) { app.exit(0) }, "settings" => { let _ = app.emit("settings", ()); } _ => {} });
    app.plugin(tauri_plugin_dialog::init())
        .on_window_event(|w, e| if let tauri::WindowEvent::CloseRequested { api, .. } = e { if !leave(w.app_handle()) { api.prevent_close(); } })
        .setup(|app| {
            // 윈도우 10에는 화면을 그리는 WebView2가 없을 수 있다. 없으면 창을 열지 못하니 받는 곳을 알려 준다.
            #[cfg(windows)]
            if tauri::webview_version().is_err() {
                let h = app.handle().clone();
                app.dialog().message(told("화면을 그리는 마이크로소프트의 무료 프로그램 WebView2가 이 컴퓨터에 없습니다.\n받아서 설치한 뒤 DuoCut을 다시 열어 주세요.")).title("DuoCut").kind(MessageDialogKind::Warning).buttons(MessageDialogButtons::OkCancelCustom(told("받는 곳 열기"), told("닫기")))
                    .show(move |yes| { if yes { let _ = std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", WEBVIEW2]).spawn(); } h.exit(1); });
                return Ok(());
            }
            // 켜지 못하면 까닭을 알리고 끈다. 여기서 오류를 돌려주면 앱이 까닭 없이 죽는다.
            let go = || -> Res<()> {
                let (data, key) = prefs::home()?;
                log::start(&data);
                lang::set(&prefs::Prefs::load(&data).screen);
                #[cfg(target_os = "macos")] { let _ = menu(app.handle()).and_then(|m| app.set_menu(m)); }
                // 두 개가 함께 켜지면 서로의 편집을 덮어쓴다. 자물쇠는 앱이 끝나면 저절로 풀린다.
                if matches!(key.try_lock(), Err(std::fs::TryLockError::WouldBlock)) {
                    let h = app.handle().clone();
                    app.dialog().message(told("DuoCut이 이미 켜져 있습니다. 켜져 있는 창을 써 주세요.")).title("DuoCut").show(move |_| h.exit(0));
                    return Ok(());
                }
                app.manage(key);
                let damaged = prefs::damaged(&data)?;
                let h = app.handle().clone();
                let shown = Arc::new(Mutex::new(None::<Project>));
                let core = Arc::new(Core::new(data, Box::new(move |name, v| {
                    let _ = h.emit(name, v.clone());
                    let (h2, shown) = (h.clone(), shown.clone());
                    match name {
                        // 편집이 정말 바뀌었을 때만 미리보기를 다시 만든다.
                        "state" => { let _ = h.run_on_main_thread(move || {
                            let c = h2.state::<Arc<Core>>();
                            let p = c.project().map(|mut p| { p.post = None; p.script = None; p });   // 올릴 글을 적는 동안 미리보기를 다시 만들지 않는다
                            let mut s = lock(&shown);
                            if *s == p { return; }
                            // 다른 편집은 처음부터 본다. 닫는 동안에도 예전 영상이 재생되고 있어서, now가 그 시각을 여기에 적어 놓았다.
                            if s.as_ref().map(|p| &p.screen_path) != p.as_ref().map(|p| &p.screen_path) { NativeStage::default().play(false); lock(&c.at).0 = 0.0; }
                            NativeStage::default().load(p.as_ref(), lock(&c.at).0);
                            *s = p;
                        }); }
                        "seek" => { let t = v.as_f64().unwrap_or(0.0); let _ = h.run_on_main_thread(move || NativeStage::default().seek(t)); }
                        "play" => { let on = v == json!(true); let _ = h.run_on_main_thread(move || NativeStage::default().play(on)); }
                        // 허락을 물을 때 알린다(맥은 앱을 볼 때까지 Dock의 아이콘이 튀고, 윈도우는 작업 표시줄이 깜빡인다). 하던 일을 가리지 않게 창을 앞으로 꺼내지는 않는다. 그만 부르기(None)는 윈도우에서만 통한다.
                        "ask" => if let Some(w) = h.get_webview_window("main") { let _ = w.request_user_attention(v.as_bool().map(|here| if here { tauri::UserAttentionType::Critical } else { tauri::UserAttentionType::Informational })); },
                        _ => {}
                    }
                })));
                app.manage(core.clone());
                #[cfg(target_os = "macos")]
                ask_before_quit(app.handle());
                let data = core.data.clone();
                std::thread::spawn(move || { connect::sweep(&std::env::temp_dir()); voices::sweep(&data); });
                let (c, h) = (core.clone(), app.handle().clone());
                tauri::async_runtime::spawn(async move { if let Err(e) = mcp::serve(c).await { log::add(&format!("MCP: {e}")); let _ = h.emit("error", json!(format!("Claude Code와 Codex가 붙을 연결 서버를 열지 못했습니다: {e}"))); } });
                // 봇의 키를 보관함에서 읽느라 운영체제가 허락을 물을 수 있다. 그동안에도 창은 떠야 한다.
                tauri::async_runtime::spawn_blocking(move || remote::start(&core));
                // 창은 준비가 끝난 뒤에 연다(tauri.conf.json의 create: false).
                let w = WebviewWindowBuilder::from_config(app.handle(), &app.config().app.windows[0]).and_then(|b| b.initialization_script(format!("window.LANG='{}'", lang::now().code)).build()).map_err(|e| format!("창을 열지 못했습니다: {e}"))?;
                if !damaged.is_empty() { app.dialog().message(told(&format!("설정 파일을 읽지 못해 처음 값으로 시작했습니다: {}\n읽지 못한 파일은 저장 폴더에 .bak이라는 이름으로 남겨 두었습니다. 편집은 그대로 있습니다.", damaged.join(", ")))).title("DuoCut").parent(&w).show(|_| {}); }
                Ok(())
            };
            if let Err(e) = go() {
                log::add(&format!("켜지 못했습니다: {e}"));
                let h = app.handle().clone();
                app.dialog().message(told(&format!("DuoCut을 켜지 못했습니다.\n{e}"))).title("DuoCut").kind(MessageDialogKind::Error).show(move |_| h.exit(1));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![look, tool, view, media, pick, pick_folder, home, recordings, assets, thumb, source_thumb, picture, make_options, make_cost, paid_voices, insta_view, insta_cover, insta_connect, insta_disconnect, insta_upload, insta_do, youtube_view, youtube_client, youtube_file, youtube_connect, youtube_disconnect, youtube_upload, youtube_do, voice_options, read_text, voice_sample, recording, capture_sources, capture_open, capture_close, capture_frame, capture_start, capture_state, capture_stop, capture_scene, capture_default_scenes, capture_setups, capture_save_setup, capture_delete_setup, note, answer, reveal, visit, general, set_folder, set_language, set_outside, habits, set_pref, set_start, start_here, newest,
            remote_view, remote_connect, remote_disconnect, remote_code, remote_set, remote_test, makers, makers_save, maker_ping, read_flow, links, links_save, link_key, find_links,
            place, play, play_out, mark, seek, now, stage_frame, stage_audio, picked, ai_view, ai_choose, ai_edit, ai_key, ai_models, ai_check, ai_signed, ai_send, ai_stop, ai_new])
        .build(tauri::generate_context!())
        .expect("앱을 시작하지 못했습니다")
        .run(|app, e| if let tauri::RunEvent::Exit = e { if let Some(c) = app.try_state::<Arc<Core>>() {
            let _ = c.flush();   // Dock의 종료와 로그아웃까지, 끝나는 길은 모두 여기를 지난다
            talk::quit(&c);
            if lock(&c.taking).is_some() { let _ = voices::stop(&c, None, true); }   // 녹음하다 끄면 여기까지를 보관함에 남긴다
            capture::quit(&c);   // 촬영하다 끄면 파일을 마무리한 뒤에 끈다
            if let Some(f) = lock(&c.export).part.take() { let _ = std::fs::remove_file(f); }
        } });
}
