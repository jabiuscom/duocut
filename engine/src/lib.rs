//! 영상 엔진. 운영체제마다 가장 빠른 기능을 쓰도록 갈래를 나눈다.
//! - 맥: AVFoundation, Vision, Core Image, Speech (mac/의 Swift 코드)
//! - 윈도우: Media Foundation으로 읽고 쓰고(그래픽 카드가 있으면 푸는 일은 Direct3D 11로), 합치는 일은 CPU로 한다 (windows.rs, soft/)
//! 편집 계산(duocut-core)과 화면은 이 약속(Engine, Stage)만 보고 동작한다.
use duocut_core::{analysis::Activity, captions::Heard, Project};
use serde::{Deserialize, Serialize};

pub mod soft;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::{call, MacEngine as Native};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use crate::windows::WinEngine as Native;

/// 빈 화면 파일이면 그 색(#RRGGBB). 파일이 없어도 이름만 보고 안다.
pub use soft::media::blank_hex;
/// 내보내는 영상의 크기(4K까지, 짝수)
pub use soft::plan::{frame_size, sharp};

/// 모양을 정하지 않은 편집에서 결과 영상의 크기를 정하는 영상: 처음 연 녹화가 타임라인에 있으면 그것, 없으면 빈 화면이 아닌 첫 영상.
/// 빈 화면뿐이면 None이고, 그때는 1920x1080으로 한다(빈 화면 파일은 본디 64x64짜리다).
/// 앱과 엔진이 크기를 다르게 알면 끌어 놓은 자리가 결과에서 어긋난다. 그래서 여기서만 정한다. 맥 엔진(Compositor.swift)도 이 규칙과 같아야 한다.
pub fn leading(p: &Project) -> Option<String> {
    let t: Vec<_> = p.track().into_iter().filter(|c| blank_hex(&c.path).is_none()).collect();
    t.iter().find(|c| c.path == p.screen_path).or(t.first()).map(|c| c.path.clone())
}

/// 기록을 남기는 곳. 앱이 정하지 않으면 표준 오류로 나간다.
static LOG: std::sync::OnceLock<fn(&str)> = std::sync::OnceLock::new();
pub fn set_log(f: fn(&str)) { let _ = LOG.set(f); }
pub(crate) fn log(text: &str) { match LOG.get() { Some(f) => f(text), None => eprintln!("{text}") } }

pub type Res<T> = Result<T, String>;
pub type Progress<'a> = &'a (dyn Fn(f64) + Sync);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Probe { pub duration: f64, pub width: f64, pub height: f64, pub audio: usize }
impl Probe {
    /// 머리글이 깨진 파일은 길이가 숫자가 아니거나 몇백 년으로 나온다. 길이만큼 자리를 잡는 계산이 많아서 여기서 막는다.
    fn sane(mut self) -> Probe { self.duration = if self.duration.is_finite() { self.duration.clamp(0.0, duocut_core::DAY) } else { 0.0 }; self }
}

/// 앱 안에서 바로 촬영할 때 고를 수 있는 것들. 화면의 id는 "screen:번호"다.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sources { pub screens: Vec<Display>, pub cameras: Vec<Device>, pub mics: Vec<Device> }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Display { pub id: String, pub name: String, pub width: f64, pub height: f64 }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Device { pub id: String, pub name: String }
/// 촬영 구성: 화면 여러 개(없어도 된다. 첫 화면이 중심 영상), 카메라 여러 대(차례가 카메라 번호), 마이크 하나, 컴퓨터 소리. height는 파일의 가장 큰 높이(1080, 2160).
/// scenes는 찍으면서 바꿔 볼 장면들이고(번호는 편집에서 보일 소스 번호), outputs는 다 찍은 뒤 앱이 만들어 둘 영상들이다. 둘 다 엔진은 보지 않는다.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "OldSetup")]
pub struct Setup { pub screens: Vec<ScreenPick>, pub cameras: Vec<Device>, pub mic: Option<String>, pub system_audio: bool, pub height: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")] pub scenes: Vec<duocut_core::Scene>, #[serde(skip_serializing_if = "Vec::is_empty")] pub outputs: Vec<Output> }
/// 0.11.0이 저장한 구성에는 화면이 하나(screen)로 적혀 있다.
#[derive(Default, Deserialize)]
#[serde(default)]
struct OldSetup { screen: Option<ScreenPick>, screens: Vec<ScreenPick>, cameras: Vec<Device>, mic: Option<String>, system_audio: bool, height: Option<u32>, scenes: Vec<duocut_core::Scene>, outputs: Vec<Output> }
impl From<OldSetup> for Setup {
    fn from(o: OldSetup) -> Setup { Setup { screens: if o.screens.is_empty() { o.screen.into_iter().collect() } else { o.screens }, cameras: o.cameras, mic: o.mic, system_audio: o.system_audio, height: o.height, scenes: o.scenes, outputs: o.outputs } }
}
/// 다 찍은 뒤 만들어 둘 영상 하나. shape: wide, tall, square, original. quality: 1080, 2160(없으면 모양대로). scene: 처음부터 끝까지 보여 줄 장면의 id(없으면 찍으면서 바꾼 대로).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Output { pub name: String, pub shape: String, pub quality: Option<u32>, pub scene: Option<String> }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenPick { pub id: String, pub fps: u32, pub cursor: bool }
impl Default for ScreenPick { fn default() -> Self { ScreenPick { id: String::new(), fps: 30, cursor: true } } }
/// 열지 못한 장치. kind: screen, camera, mic. why: denied(허락되지 않음), missing(연결되어 있지 않음), failed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Problem { pub id: String, pub kind: String, pub why: String, pub text: String }
/// live: 영상이 오는 것들의 id. 화면들이 먼저고(고른 차례) 카메라는 그 뒤에 고른 차례다. 쓸 파일은 이 차례대로 준다.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Opened { pub problems: Vec<Problem>, pub live: Vec<String> }
/// level: 마이크 소리 크기(0~1), dropped: 버린 장면의 수(모두 합쳐), error: 쓰다가 난 문제(없으면 빈 글자)
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptureState { pub recording: bool, pub seconds: f64, pub level: f64, pub dropped: u64, pub error: String,
    /// 장면을 버린 것들: 그 id와 버린 수
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")] pub drops: std::collections::BTreeMap<String, u64> }
/// start: 이 파일의 첫 장면이 중심 영상의 첫 장면보다 늦은 시간(초). 같은 시계로 잰 것이라 정확하다.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shot { pub id: String, pub path: String, pub start: f64 }
/// 촬영한 것. screen은 중심 영상이다(화면, 화면 없이 찍었으면 첫 카메라). notes: 쓰지 못한 파일의 까닭.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Taken { pub screen: Option<Shot>, pub cameras: Vec<Shot>, pub seconds: f64, pub dropped: u64, pub notes: Vec<String> }
const NO_CAPTURE: &str = "이 컴퓨터에서는 아직 앱에서 바로 촬영하지 못합니다";

/// 화면을 영어로 쓰는지. 이 컴퓨터의 목소리를 고를 때만 본다.
pub static TONGUE: std::sync::Mutex<&str> = std::sync::Mutex::new("ko");
/// 목소리를 찾을 말. 앞에 있는 것부터 고른다. 한국어로 쓰면 한국어만.
pub(crate) fn tongues() -> Vec<&'static str> { match *TONGUE.lock().unwrap_or_else(|e| e.into_inner()) { "ko" => vec!["ko"], "en" => vec!["en", "ko"], t => vec![t, "en"] } }

/// 오래 걸리는 일들. 화면 줄기(main)가 아닌 곳에서 부른다.
pub trait Engine: Send + Sync {
    fn name(&self) -> &'static str;
    /// 이 운영체제에서 아직 못 하는 것. "matte" = 얼굴 배경 지우기, "record" = 마이크 녹음, "capture" = 앱 안에서 촬영. 화면이 보고 그 단추를 감춘다.
    fn lacks(&self) -> &'static [&'static str] { &[] }
    /// 열 수 있는 그림 파일의 확장자(소문자).
    fn pictures(&self) -> &'static [&'static str] { soft::media::PICTURES }
    /// 엔진이 만드는 파일(빈 화면)을 둘 폴더. 앱이 켜질 때 한 번 정한다. 정하지 않으면 운영체제가 앱 자료를 두는 곳의 DuoCutRust 폴더.
    fn home(&self, _dir: &str) {}
    fn probe(&self, path: &str) -> Res<Probe>;
    /// 소리 트랙마다 30ms 간격의 크기(dB).
    fn envelopes(&self, path: &str) -> Res<Vec<Vec<f32>>>;
    /// (얼굴 시간 − 화면 시간, 일치도). track은 화면 영상에서 말소리가 든 소리 트랙(0부터). 그 트랙이 없으면 첫 트랙을 쓴다.
    fn sync(&self, screen: &str, track: usize, face: &str) -> Res<Option<(f64, f64)>>;
    fn activity(&self, path: &str, duration: f64) -> Res<Activity>;
    /// 운영체제에 들어 있는 음성 인식.
    fn transcribe(&self, p: &Project, regions: &[(f64, f64)], language: &str, progress: Progress) -> Res<Vec<Heard>>;
    /// 타임라인 순서로 이은 말소리를 파일로 쓴다(16kHz, 한 채널, 16비트, 머리글 없음). 바깥 받아쓰기 서비스에 보낼 때 쓴다.
    fn voice(&self, _p: &Project, _path: &str) -> Res<()> { Err("이 컴퓨터에서는 말소리를 뽑아내지 못합니다".into()) }
    /// 소리 트랙 하나를 머리글 없는 48kHz f32(채널이 번갈아)로 쓰고 채널 수(1이나 2)를 준다. 목소리를 다듬거나 소리만 꺼낼 때 쓴다.
    fn pcm(&self, path: &str, track: usize, to: &str) -> Res<usize>;
    /// 마이크로 녹음을 시작한다. 처음에는 운영체제가 허락을 묻는다. path는 wav.
    fn record(&self, _path: &str) -> Res<()> { Err("이 컴퓨터에서는 아직 앱에서 바로 녹음하지 못합니다".into()) }
    /// 녹음한 시간(초)과 지금 소리 크기(0~1). 녹음하고 있지 않으면 None.
    fn recording(&self) -> Option<(f64, f64)> { None }
    /// 녹음을 마치고 길이(초)를 준다.
    fn record_stop(&self) -> Res<f64> { Err("녹음하고 있지 않습니다".into()) }
    /// 촬영에 쓸 수 있는 화면, 카메라, 마이크. 늘어놓기만 하고 허락은 묻지 않는다.
    fn capture_sources(&self) -> Res<Sources> { Err(NO_CAPTURE.into()) }
    /// 구성대로 장치를 열어 미리보기를 시작한다(쓰지는 않는다). 처음이면 운영체제가 허락을 묻는다. 열지 못한 것은 problems에 적고 나머지는 연다.
    fn capture_open(&self, _setup: &Setup) -> Res<Opened> { Err(NO_CAPTURE.into()) }
    fn capture_close(&self) {}
    /// 장치 하나의 가장 새 미리보기 장면(JPEG, 높이 360까지, 1초에 열 장까지). after번보다 새것이 없으면 None.
    fn capture_frame(&self, _id: &str, _after: u64) -> Option<(u64, Vec<u8>)> { None }
    /// 쓰기 시작한다. files는 capture_open이 준 live의 차례대로다. 첫 파일이 중심 영상이고 마이크(1번 트랙)와 컴퓨터 소리(2번 트랙)가 들어간다. 나머지(다른 화면과 카메라)에는 마이크만 들어간다.
    fn capture_start(&self, _files: &[String]) -> Res<()> { Err(NO_CAPTURE.into()) }
    fn capture_state(&self) -> CaptureState { CaptureState::default() }
    fn capture_stop(&self) -> Res<Taken> { Err("촬영하고 있지 않습니다".into()) }
    fn snapshot(&self, p: &Project, time: f64, height: Option<f64>, path: &str) -> Res<()>;
    fn export(&self, p: &Project, path: &str, progress: Progress) -> Res<()>;
    /// 다 만든 mp4를 bytes보다 작은 사본으로 만든다(메신저로 보낼 때). 화면을 줄이고 화질을 낮춘다.
    /// 볼 만하게 만들 수 없을 만큼 길면 Err. 실패하면 만들다 만 파일을 남기지 않는다.
    fn shrink(&self, _path: &str, _to: &str, _bytes: u64, _progress: Progress) -> Res<()> { Err("이 컴퓨터에서는 영상을 작게 만들지 못합니다".into()) }
    fn strip(&self, path: &str, count: usize) -> Res<Vec<String>>;
    /// 그림이나 영상의 작은 그림(data: 주소).
    fn thumb(&self, path: &str, at: f64, size: f64) -> Res<String>;
    /// 한 가지 색으로 된 영상 파일(600초). 이미 있으면 그대로 쓴다.
    fn blank(&self, color: &str) -> Res<String>;
    /// 운영체제에 들어 있는 한국어 목소리.
    /// TONGUE가 한국어가 아니면 그 말과 영어의 목소리를 앞에 넣는다.
    fn voices(&self) -> Vec<String>;
    /// 글을 읽어 소리 파일(wav)로 만든다.
    fn speak(&self, text: &str, voice: &str, speed: f64, path: &str) -> Res<()>;
    /// 최근 프레임을 그리는 데 걸린 평균 시간(ms).
    fn render_ms(&self) -> Option<f64>;
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StageState { pub time: f64, /// 결과 영상에서의 시간
    pub out: f64, /// 결과 영상 전체 길이(인트로·아웃트로 포함)
    pub length: f64, pub playing: bool, pub ready: bool, pub error: String,
    /// 지금 장면에 놓인 것들의 자리. 모르면 None.
    pub boxes: Option<Vec<Mark>> }

/// 화면에 대한 비율. x·y는 가운데다.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark { pub id: String, pub kind: String, pub x: f64, pub y: f64, pub w: f64, pub h: f64, pub handles: bool, pub guides: Vec<String> }

/// 창 안의 미리보기. 화면 줄기(main)에서만 부른다. 주고받는 시간은 모두 타임라인 초다.
pub trait Stage {
    /// parent: 맥은 NSView, 윈도우는 HWND. pic은 그림이 놓일 자리(x, y, w, h)고, 보기를 키우면 view(보이는 자리)보다 크다. 넘치는 곳은 잘라 낸다.
    fn place(&self, parent: *mut std::ffi::c_void, pic: [f64; 4], view: [f64; 4]);
    /// None이면 비운다.
    fn load(&self, p: Option<&Project>, time: f64);
    /// 고른 것의 테두리를 영상 위에 그린다.
    fn mark(&self, m: Option<&Mark>);
    /// 결과 영상의 시간으로 옮긴다. 음수면 끝에서부터.
    fn seek_out(&self, time: f64);
    fn play(&self, on: bool);
    fn seek(&self, time: f64);
    fn state(&self) -> StageState;
    /// 화면(웹)이 장면을 받아 직접 그려야 하는 미리보기인가. 창에 바로 그리는 맥은 아니다.
    fn soft(&self) -> bool { false }
    /// after번보다 새 장면(JPEG)이 있으면 번호와 함께 준다. 비어 있으면 지울 때다.
    fn frame(&self, _after: u64) -> Option<(u64, std::sync::Arc<Vec<u8>>)> { None }
    /// 결과 시간 from부터 seconds만큼의 소리(48kHz, 두 채널, 16비트).
    fn audio(&self, _from: f64, _seconds: f64) -> Vec<u8> { vec![] }
}

/// 미리보기를 다루는 손잡이. 맥은 창에 바로 그리고, 윈도우는 장면을 그려 화면(웹)에 넘긴다.
#[derive(Default)]
pub struct NativeStage;
#[cfg(target_os = "macos")]
fn stage() -> &'static (dyn Stage + Sync) {
    // 개발용: DUOCUT_SOFT=1이면 윈도우용 미리보기(공통 코드)를 맥에서 돌려 본다. 영상은 ffmpeg로 읽는다.
    static SOFT: std::sync::OnceLock<Option<soft::stage::SoftStage>> = std::sync::OnceLock::new();
    match SOFT.get_or_init(|| std::env::var_os("DUOCUT_SOFT").and_then(|_| soft::ff::Ff::find()).map(|f| soft::stage::SoftStage::new(std::sync::Arc::new(f)))) {
        Some(s) => s,
        None => mac::stage(),
    }
}
#[cfg(windows)]
fn stage() -> &'static (dyn Stage + Sync) { crate::windows::stage() }
impl Stage for NativeStage {
    fn place(&self, parent: *mut std::ffi::c_void, pic: [f64; 4], view: [f64; 4]) { stage().place(parent, pic, view) }
    fn load(&self, p: Option<&Project>, time: f64) { stage().load(p, time) }
    fn mark(&self, m: Option<&Mark>) { stage().mark(m) }
    fn seek_out(&self, time: f64) { stage().seek_out(time) }
    fn play(&self, on: bool) { stage().play(on) }
    fn seek(&self, time: f64) { stage().seek(time) }
    fn state(&self) -> StageState { stage().state() }
    fn soft(&self) -> bool { stage().soft() }
    fn frame(&self, after: u64) -> Option<(u64, std::sync::Arc<Vec<u8>>)> { stage().frame(after) }
    fn audio(&self, from: f64, seconds: f64) -> Vec<u8> { stage().audio(from, seconds) }
}
