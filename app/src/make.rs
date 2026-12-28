//! 만들기: 모션 그래픽, 이미지, 영상, 음성, 효과음, 배경 음악. 결과는 보관함에 두고 타임라인에 놓는다.
use crate::{asks::{self, cut, Keep, Who}, clips, connect::Temp, engines, motion, state::*, talk::{self, Flag, Heed, Turn}};
use duocut_ai::{config::Job as Work, gen, Provider};
use duocut_core::{sound, Clip, Kind, Place, Project, Proposal, Shape};
use duocut_engine::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{path::{Path, PathBuf}, sync::{atomic::Ordering::Relaxed, Arc, Mutex}};
use tokio::task::AbortHandle;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Make { Motion, Image, Video, Voice, Sfx, Music }
impl Make {
    pub const ALL: [Make; 6] = [Make::Motion, Make::Image, Make::Video, Make::Voice, Make::Sfx, Make::Music];
    pub fn label(self) -> &'static str { match self { Make::Motion => "모션 그래픽", Make::Image => "이미지", Make::Video => "영상", Make::Voice => "음성", Make::Sfx => "효과음", Make::Music => "배경 음악" } }
    fn work(self) -> Option<Work> { Some(match self { Make::Motion => return None, Make::Image => Work::Image, Make::Video => Work::Video, Make::Voice => Work::Voice, Make::Sfx => Work::Sound, Make::Music => Work::Music }) }
    /// 고를 수 있는 곳. Motion은 언제나 이 컴퓨터에서 만든다.
    fn providers(self) -> &'static [Provider] { self.work().map_or(&[Provider::System], |w| w.providers()) }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Request {
    pub kind: Make, pub provider: Option<Provider>, /// 직접 연결한 로컬 모델의 id나 이름
    pub engine: Option<String>, /// 설명, 읽을 글, 효과음·분위기 이름
    pub prompt: String, pub code: Option<String>, pub template: String, pub seconds: Option<f64>, pub transparent: bool, pub shape: Option<String>, pub image_path: Option<String>,
    pub voice: Option<String>, pub speed: f64, /// 말투(차분하게…). Gemini만 듣는다
    pub tone: String, pub accent: String, /// layer, clip, none
    pub put: String, pub start: Option<f64>, pub end: Option<f64>, pub scale: Option<f64>, pub place: Option<Place>, pub volume: Option<f64>,
}
impl Default for Request {
    fn default() -> Self { Request { kind: Make::Motion, provider: None, engine: None, prompt: String::new(), code: None, template: "title".into(), seconds: None, transparent: false, shape: None, image_path: None, voice: None, speed: 1.0, tone: String::new(), accent: "#21CCD6".into(), put: "layer".into(), start: None, end: None, scale: None, place: None, volume: None } }
}
impl Request {
    /// 사람에게 보일 설명. 앱이 만드는 소리는 고른 것의 이름이다(bright → 밝은)
    fn words(&self) -> &str {
        let given = matches!(self.kind, Make::Sfx | Make::Music).then(|| sound::EFFECTS.iter().chain(&sound::MOODS).find(|m| m.0 == self.prompt)).flatten();
        given.map_or(&self.prompt, |m| m.1)
    }
    /// 돈이 드는 요청이면 예상 비용(2026-12 공개 가격 기준). ElevenLabs는 요금제마다 값이 달라서 양만 알린다.
    pub fn cost(&self) -> Option<String> {
        if self.engine.is_some() { return None; }
        match (self.kind, self.provider?) {
            (_, Provider::System) => None,
            (Make::Image, Provider::Openai) => Some("약 $0.04".into()),
            (Make::Image, _) => Some("약 $0.05".into()),
            (Make::Video, _) => Some(format!("약 ${:.2}", gen::video_seconds(self.seconds.unwrap_or(6.0)) as f64 * 0.07)),
            (Make::Voice, Provider::Gemini) => Some(format!("Gemini 사용료, 글자 {}자 분량. 무료 키면 0원", self.prompt.trim().chars().count())),
            (Make::Voice, _) if !self.prompt.trim().is_empty() => Some(format!("ElevenLabs 크레딧, 글자 {}자 분량", self.prompt.trim().chars().count())),
            (Make::Sfx | Make::Music, _) if self.length().is_some() => Some(format!("ElevenLabs 크레딧, {}초 분량", (self.length().unwrap_or(0.0) * 10.0).round() / 10.0)),
            _ => Some("ElevenLabs 크레딧 사용".into()),
        }
    }
    /// 유료 소리의 실제 길이. 보낼 때 이 안으로 맞춰지므로(ai/src/gen.rs) 물을 때도 같은 값을 보인다.
    fn length(&self) -> Option<f64> { if self.kind == Make::Music { Some(self.seconds.unwrap_or(60.0).clamp(3.0, 600.0)) } else { self.seconds.map(|s| s.clamp(0.5, 30.0)) } }
    /// 어디로 보내는지와, "앱을 끌 때까지" 허락할 수 있는 만큼. 직접 연결한 모델이 이 컴퓨터와 집 안에 있으면 None.
    fn sends(&self, c: &Core) -> Option<(String, Option<Keep>)> {
        if let Some(e) = &self.engine {
            let (name, host) = engines::load(c).into_iter().find(|m| m.id == *e).and_then(|m| m.away().map(|h| (m.name, h)))?;
            return Some((format!("{name}({host})"), Some(Keep { kind: format!("engine:{host}"), amount: 0.0, covers: format!("'앱을 끌 때까지 허용'을 누르면 {host}에 글만 보내는 일은 다시 묻지 않습니다. 그림을 함께 보낼 때는 다시 묻습니다.") })));
        }
        self.cost()?;
        let (p, k) = (self.provider?, self.kind);
        let (amount, limit) = match k { Make::Voice => (self.prompt.trim().chars().count() as f64, "글자 수가 이번보다 많지 않으면 "), Make::Sfx | Make::Music => (self.length().unwrap_or(30.0), "길이가 이번보다 길지 않으면 "), _ => (0.0, "") };
        // 영상은 비싸서 매번 묻는다.
        Some((p.label().into(), (k != Make::Video).then(|| Keep { kind: format!("paid:{}:{}", p.id(), k.label()), amount, covers: format!("'앱을 끌 때까지 허용'을 누르면 {}의 {} 만들기는 {limit}몇 번을 하든 다시 묻지 않습니다. 돈은 할 때마다 듭니다.", p.label(), k.label()) })))
    }
}

#[derive(Clone, Serialize)]
pub struct Job { pub id: String, pub kind: Make, pub title: String, pub state: &'static str, pub note: String, pub progress: Option<f64>, pub path: Option<String>, #[serde(rename = "placedId")] pub item: Option<String>, pub seconds: Option<f64>,
    #[serde(skip)] pub who: Who, /// 앱 안의 AI가 시킨 것이면 그 부탁
    #[serde(skip)] pub turn: Option<Arc<Turn>>, /// 서 있으면 타임라인을 바꾸지 않는다
    #[serde(skip)] pub stop: Flag, /// 돈이 드는 요청을 이미 보냈다
    #[serde(skip)] pub paid: bool, #[serde(skip)] pub handle: AbortHandle }

fn change(c: &Core, id: &str, f: impl FnOnce(&mut Job)) {
    let mut l = lock(&c.jobs);
    if let Some(j) = l.iter_mut().find(|j| j.id == id && j.state == "running") { f(j); }
    let v = json!(*l);
    drop(l);
    (c.emit)("jobs", v);
}
fn note(c: &Core, id: &str, t: &str, p: Option<f64>) { change(c, id, |j| { j.note = t.into(); j.progress = p; }) }

/// 화면에 보일 어림 금액. 만드는 곳을 정하지 않았으면 설정에서 고른 곳으로 본다.
pub fn cost(c: &Core, mut r: Request) -> Res<Option<String>> {
    if r.engine.as_deref().is_some_and(|e| !e.is_empty()) { return Ok(None); }
    r.engine = None;
    if r.provider.is_none() { r.provider = Some(r.kind.work().map_or(Provider::System, |w| lock(&c.ai).get(w).provider)); }
    Ok(r.cost())
}

/// 만드는 곳을 정한다. 시키지 않았으면 설정에서 고른 곳이다.
fn settle(c: &Core, r: &mut Request) -> Res<()> {
    if let Some(e) = &r.engine {
        // 이름이 같은 것이 둘이면(ComfyUI를 이미지와 영상에 따로 연결) 이 종류를 만드는 것을 고른다.
        let same: Vec<_> = engines::load(c).into_iter().filter(|m| m.id == *e || m.name == *e).collect();
        let m = same.iter().find(|m| json!(r.kind) == json!(m.makes)).or(same.first()).ok_or("그런 로컬 모델이 없습니다")?.clone();
        if json!(r.kind) != json!(m.makes) { return Err(format!("{}(으)로는 {} 만들기를 할 수 없습니다", m.name, r.kind.label())); }
        r.engine = Some(m.id);
        r.provider = None;
    } else {
        let p = r.provider.unwrap_or_else(|| r.kind.work().map_or(Provider::System, |w| lock(&c.ai).get(w).provider));
        if !r.kind.providers().contains(&p) { return Err(format!("{}은(는) {} 만들기에 쓸 수 없습니다", p.label(), r.kind.label())); }
        duocut_ai::key_ready(p)?;
        r.provider = Some(p);
    }
    Ok(())
}
/// 나레이션 여러 줄을 읽기 전에 만드는 곳을 정하고 허락을 받는다. text는 새로 읽을 글 전부. 화면에서 누른 것은 화면이 먼저 묻는다.
pub fn ready(c: &Core, who: Who, r: &mut Request, text: &str) -> Res<()> {
    settle(c, r)?;
    if text.is_empty() { return Ok(()); }
    let all = Request { prompt: text.into(), ..r.clone() };
    let Some((to, keep)) = all.sends(c).filter(|_| who != Who::User) else { return Ok(()) };
    let detail = format!("아래 글이 {to}(으)로 전송됩니다.{}{}\n\n{}", if all.cost().is_some() { " 그 계정에서 돈이 나갑니다." } else { "" }, rule(&all), cut(text, 4000));
    asks::permit(c, who, keep, &format!("{} 나레이션을 만들려고 합니다{}", who.subject(), all.cost().map_or(String::new(), |k| format!(" ({k})"))), &detail, "사용자가 허락하지 않았거나 5분 안에 답이 없었습니다")
}
/// 한 마디를 읽는다. 돈이 드는 곳이면 보내는 순간 돈이 든다.
pub fn speak(c: &Arc<Core>, r: &Request) -> Res<(String, Made)> {
    let e = Errand { id: String::new(), who: Who::User, turn: None, stop: Flag::default(), at: 0.0, size: (0, 0), screen: None, picture: None };
    tauri::async_runtime::block_on(talk::unless(produce(c, r, &e)))
}

/// 만들기를 시작하고 작업 번호를 바로 준다. 사용자가 화면에서 누른 것이 아니면 돈이 들거나 바깥으로 보내거나 코드를 돌리기 전에 허락을 받는다.
pub fn start(c: &Arc<Core>, who: Who, mut r: Request) -> Res<String> {
    if r.engine.as_deref() == Some("") { r.engine = None; }
    if r.image_path.as_deref() == Some("") { r.image_path = None; }
    if r.prompt.trim().is_empty() && r.code.is_none() { return Err("내용이 비어 있습니다".into()); }
    if let Some(p) = &r.image_path { if !is_image(p) { return Err(unusable(p)); } if !Path::new(p).is_file() { return Err(format!("파일이 없습니다: {}", file_name(p))); } }
    settle(c, &mut r)?;
    if r.kind == Make::Motion { r.accent = motion::color(&r.accent).ok_or("강조 색은 #RRGGBB로 적어 주세요")?; } else { r.code = None; }
    if let Some(k) = &r.code { motion::check(k)?; }
    if !["layer", "clip", "none"].contains(&r.put.as_str()) { return Err("put은 layer, clip, none 중 하나입니다".into()); }
    // 비치지 않는 그래픽을 위에 얹으면 녹화를 통째로 가린다.
    if r.kind == Make::Motion && r.transparent && c.engine.lacks().contains(&"clear") {
        if r.put == "layer" { return Err("이 컴퓨터에서는 뒤가 비치는 그래픽을 아직 영상 위에 얹을 수 없습니다. put=clip으로 이어 붙이거나, 영상을 덮어도 되면 transparent=false로 만드세요".into()); }
        r.transparent = false;
    }
    let p = c.project();
    if r.shape.is_none() { r.shape = Some(p.as_ref().map_or("wide", |p| { let s = c.canvas(p); if s.0 > s.1 { "wide" } else if s.0 == s.1 { "square" } else { "tall" } }).into()); }
    if Shape::parse(r.shape.as_deref().unwrap()).is_none() { return Err("shape은 wide, square, tall 중 하나입니다".into()); }
    writable(c, 1)?;
    let id = duocut_core::new_id();
    let title = if r.code.is_some() && r.prompt.is_empty() { "직접 만든 모션".into() } else { r.words().replace('\n', " ").chars().take(40).collect() };
    // 끝날 때는 다른 영상이 열려 있거나 재생 위치가 옮겨져 있을 수 있다. 시킬 때의 것을 적어 둔다.
    let at = r.start.unwrap_or_else(|| lock(&c.at).0);   // 따로 읽는다. 화면 크기를 재는 동안 재생 위치를 쥐고 있으면 창이 굳는다
    let e = Errand { id: id.clone(), who, turn: talk::turn(), stop: Flag::default(), at, size: motion_size(c, p.as_ref()), screen: p.map(|p| p.screen_path), picture: r.image_path.as_ref().and_then(|p| std::fs::canonicalize(p).ok()) };
    let (turn, stop, kind) = (e.turn.clone(), e.stop.clone(), r.kind);
    {
        let mut l = lock(&c.jobs);   // 쥔 채로 시작한다. 멈출 길(handle)이 아직 없는 작업이 남의 눈에 띄지 않게
        let (c2, id2) = (c.clone(), id.clone());
        let h = tauri::async_runtime::spawn(async move {
            if let Err(e) = work(&c2, r, e).await { change(&c2, &id2, |j| { j.state = "failed"; j.progress = None; j.note = e; }); }
            c2.changed();
        });
        l.push(Job { id: id.clone(), kind, title, state: "running", note: "준비 중…".into(), progress: None, path: None, item: None, seconds: None, who, turn, stop, paid: false, handle: h.inner().abort_handle() });
        while l.len() > 40 { let Some(i) = l.iter().position(|j| j.state != "running") else { break }; l.remove(i); }
    }
    if let Err(e) = talk::going() { cancel(c, &id); return Err(e); }   // 시작하는 바로 그 순간에 멈추라고 했다
    c.changed();
    Ok(id)
}
/// 작업 하나를 멈춘다. 돈이 드는 요청을 이미 보낸 것은 끊어도 돈이 돌아오지 않는다. 처음에는 끝까지 받아 보관함에만 넣게 하고, 한 번 더 누르면 그것도 버린다.
pub fn cancel(c: &Core, id: &str) -> &'static str {
    let found = lock(&c.jobs).iter().find(|j| j.id == id && j.state == "running").map(|j| (j.stop.swap(true, Relaxed), j.paid, j.handle.clone()));
    match found {
        Some((false, true, _)) => { note(c, id, KEEPS, None); "돈이 이미 든 것이라, 다 되면 보관함에만 넣습니다. 그것도 버리려면 한 번 더 누르세요" }
        Some((_, _, h)) => { h.abort(); change(c, id, |j| { j.state = "cancelled"; j.progress = None; j.note = "멈췄습니다".into(); }); c.changed(); "멈췄습니다" }
        None => "이미 끝난 작업입니다",
    }
}
const KEEPS: &str = "멈췄습니다. 돈이 이미 든 것이라, 다 되면 보관함에만 넣습니다. 한 번 더 멈추면 그것도 버립니다";
/// 앱 안의 AI가 시킨 만들기를 멈춘다. turn이 있으면 그 부탁에서 시작한 것만. 사용자나 바깥 프로그램이 시킨 것은 그대로 둔다. 멈춘 것이 없으면 false.
/// 돈이 드는 요청을 이미 보낸 것은 끊어도 돈이 돌아오지 않는다. 끝까지 받되 보관함에만 넣는다.
pub fn stop(c: &Core, turn: Option<&Arc<Turn>>) -> bool {
    let mine = |j: &&Job| j.state == "running" && j.who == Who::Ai && turn.is_none_or(|t| j.turn.as_ref().is_some_and(|x| Arc::ptr_eq(x, t))) && !j.stop.swap(true, Relaxed);
    let l: Vec<(String, bool)> = lock(&c.jobs).iter().filter(mine).map(|j| (j.id.clone(), j.paid)).collect();
    for (id, paid) in &l { if *paid { note(c, id, KEEPS, None); } else { cancel(c, id); } }
    !l.is_empty()
}
/// 앱이 꺼진다. 누가 시켰든 모두 끊고, 다 끊겼는지 볼 수 있게 준다.
pub fn quit(c: &Core) -> Vec<AbortHandle> { lock(&c.jobs).iter().filter(|j| j.state == "running").map(|j| { j.stop.store(true, Relaxed); j.handle.abort(); j.handle.clone() }).collect() }
/// 돈이 드는 요청을 보내기 바로 전에 적는다. 멈추기와 엇갈리지 않게 같은 자물쇠 안에서 본다.
fn pay(c: &Core, id: &str) -> Res<()> {
    match lock(&c.jobs).iter_mut().find(|j| j.id == id && !j.stop.load(Relaxed)) { Some(j) => { j.paid = true; Ok(()) } None => Err("멈췄습니다".into()) }
}
pub fn view(c: &Core, id: &str) -> Res<Value> { lock(&c.jobs).iter().find(|j| j.id == id).map(|j| json!(j)).ok_or("그런 작업이 없습니다".into()) }

async fn block<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> { tokio::task::spawn_blocking(f).await.map_err(|e| e.to_string())? }

/// 만들기 하나를 하는 동안 들고 다니는 것
struct Errand { id: String, who: Who, turn: Option<Arc<Turn>>, stop: Flag, at: f64, size: (i64, i64), screen: Option<String>, picture: Option<PathBuf> }

/// 일하는 도중에 사용자의 허락을 기다린다. 화면에서 직접 누른 일이면 묻지 않는다.
async fn permit(c: &Arc<Core>, e: &Errand, waiting: &str, keep: Option<Keep>, title: String, detail: String, no: &str) -> Res<()> {
    if e.who == Who::User { return Ok(()); }
    note(c, &e.id, waiting, None);
    asks::wait(c, e.who, e.turn.as_ref().and_then(|t| t.room.clone()), keep, &title, &detail, no).await
}
/// AI가 쓴 코드를 돌려도 되는지 물을 때, 막아 둔 것이 얼마나 튼튼한지 알리는 말. 맥에서는 운영체제가 한 번 더 가둔다(motion/cage.sb).
const WALL: &str = if cfg!(target_os = "macos") { "그래도 완벽하다고 장담할 수는 없습니다." } else { "그래도 완벽하다고 장담할 수는 없고, 윈도우에서는 맥보다 막는 벽이 하나 적습니다." };
/// Remotion의 이용 조건. 회사에서 쓰면 돈을 내야 할 수 있어 받기 전에 알린다(https://www.remotion.dev/docs/license, 2026-12 확인).
pub const REMOTION: &str = "Remotion은 다른 회사가 만든 도구입니다. 개인과 3명 이하 회사(대표와 외주 인력도 셉니다), 비영리 단체는 무료로 쓸 수 있고, 더 큰 회사는 유료 이용권이 필요합니다. 학교와 공공기관은 먼저 Remotion의 허락을 받아야 합니다(remotion.dev/docs/license).";
/// 돈이 드는 것을 만들기 전에 함께 알리는, 만든 것을 쓸 때의 조건(2026-12 각 회사의 글에서 확인).
fn rule(r: &Request) -> &'static str {
    match (r.provider, r.kind) {
        (Some(Provider::Elevenlabs), Make::Music) => " 음악은 요금제에 따라 회사에서 쓰는 것이 제한되고, 영화·TV·라디오·상업 게임에는 쓸 수 없습니다(elevenlabs.io/music-terms).",
        (Some(Provider::Elevenlabs), _) => " 무료 요금제로 만든 것은 수익이 나는 영상에 쓸 수 없고, 공개할 때 출처를 밝혀야 합니다.",
        (Some(Provider::Openai | Provider::Gemini), _) => " 공개할 때는 AI로 만든 것임을 밝혀야 합니다.",
        _ => "",
    }
}

async fn work(c: &Arc<Core>, r: Request, e: Errand) -> Res<()> {
    let ai = e.who.subject();
    if let Some((to, keep)) = r.sends(c) {
        let (title, about) = match r.cost() {
            Some(k) => (format!("{ai} 돈이 드는 {} 만들기를 하려고 합니다 ({k})", r.kind.label()), format!("{to} 계정에서 돈이 나갑니다. 아래 내용이 그 회사로 전송됩니다.{}", rule(&r))),
            None => (format!("{ai} {to}에 {} 만들기를 맡기려고 합니다", r.kind.label()), "이 컴퓨터 바깥의 주소입니다. 아래 내용이 그곳으로 전송됩니다.".into()),
        };
        // 그림은 설명보다 먼저 적는다. 긴 설명 뒤에 두면 함께 보내는 줄 모르고 허락한다. 무엇을 보내는지 보고 정해야 해서, 그림이 있으면 매번 묻는다.
        let picture = r.image_path.as_ref().map(|p| format!("함께 보내는 그림: {p}\n\n")).unwrap_or_default();
        permit(c, &e, "허락을 기다리는 중", keep.filter(|_| r.image_path.is_none()), title, format!("{about}\n\n{picture}{}", cut(r.prompt.trim(), 4000)), "사용자가 이 만들기를 허락하지 않았거나 5분 안에 답이 없었습니다").await?;
    }
    if let Some(k) = &r.code {
        // 코드는 쓸 때마다 다르다. 하나를 허락했다고 다음 것까지 믿을 수 없어서 매번, 모두 보여 주고 묻는다.
        permit(c, &e, "AI가 쓴 코드를 돌려도 되는지 허락을 기다리는 중", None, format!("{ai} 직접 쓴 그래픽 코드를 이 컴퓨터에서 돌리려고 합니다"),
            format!("움직이는 그림을 그리는 코드입니다. 이 컴퓨터의 파일과 다른 프로그램, 인터넷에는 닿지 못하게 막아 둔 채로 돌립니다. {WALL} 낯선 영상의 대본이나 전달받은 글을 다루는 중이라면 내용을 살펴봐 주세요.\n\n코드 전체 ({}줄, {}자)\n\n{k}", k.lines().count(), k.chars().count()), "사용자가 코드 실행을 허락하지 않았거나 5분 안에 답이 없었습니다. 틀(template)을 써 보세요").await?;
    }
    if r.kind == Make::Motion && !motion::installed() {
        // 여럿을 한꺼번에 시켜도 한 번에 하나씩 묻고 받는다. 둘이 같은 폴더에 함께 받으면 망가진다.
        static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        note(c, &e.id, "그래픽 도구가 준비되기를 기다리는 중", None);
        let _one = ONE.lock().await;
        if !motion::installed() {
            permit(c, &e, "그래픽 도구를 내려받아도 되는지 허락을 기다리는 중", None, format!("{ai} 움직이는 그래픽 도구(Remotion)를 내려받으려고 합니다"), format!("처음 한 번, 약 1GB를 인터넷에서 내려받습니다. 몇 분 걸립니다.\n\n{REMOTION}"), "사용자가 내려받기를 허락하지 않았거나 5분 안에 답이 없었습니다").await?;
            motion::install(|t| note(c, &e.id, t, None)).await?;
        }
    }
    // 묻는 동안 그림의 바로 가기를 다른 곳으로 돌려놓으면, 보여 준 것과 다른 파일을 보내게 된다.
    if r.image_path.as_ref().and_then(|p| std::fs::canonicalize(p).ok()) != e.picture { return Err("고른 그림이 그 사이에 바뀌어서 만들지 않았습니다".into()); }
    let paid = r.cost().is_some();
    if paid { let c2 = c.clone(); block(move || writable(&c2, 32 << 20)).await?; pay(c, &e.id)?; }
    let (ext, made) = produce(c, &r, &e).await?;
    let c = c.clone();
    block(move || talk::heeding(Heed { flags: vec![e.stop.clone()], turn: None, ai: e.turn.is_some() }, || {
        if !paid { talk::going()?; }
        let path = store(&c, &r, &e.id, &ext, made)?;
        let (spot, more) = if path.starts_with(c.data.join("kept")) { ("앱의 폴더", format!(". 보관함에 저장할 수 없어서 여기에 두었습니다: {}", path.display())) } else { ("보관함", String::new()) };
        let path = path.to_string_lossy().to_string();
        let len = if is_image(&path) { None } else { c.probe(&path).ok().map(|p| (p.duration * 100.0).round() / 100.0) };
        let mut item = None;
        let said = if r.put == "none" || e.screen.is_none() { format!("{spot}에 넣었습니다") }
            else if talk::stopped() { format!("멈춘 뒤에 다 되어 {spot}에만 넣었습니다") }
            else if c.project().map(|p| p.screen_path) != e.screen { format!("다른 영상이 열려 {spot}에만 넣었습니다") }
            else { match place(&c, &r, &path, e.at) { Ok(i) => { item = Some(i); if let Some(t) = &e.turn { t.mark(); } "타임라인에 넣었습니다".into() } Err(e) => format!("{spot}에 넣었습니다. 타임라인에는 넣지 못했습니다: {e}") } };
        change(&c, &e.id, |j| { j.state = "done"; j.progress = None; j.path = Some(path); j.item = item; j.seconds = len; j.note = said + &more; });
        Ok(())
    })).await
}

/// 만든 결과: 받아 온 내용이거나, 다른 프로그램이 임시 자리에 만들어 둔 파일
pub enum Made { Bytes(Vec<u8>), File(Temp) }
/// 보관함에 쓸 수 있는지 size바이트를 써 본다. 돈을 낸 다음에 알면 늦다. 돈이 드는 것은 영상만큼 큰 것도 들어가는지 본다(가득 찬 디스크에도 한 글자는 써진다).
fn writable(c: &Core, size: usize) -> Res<()> {
    let f = c.assets().join(format!(".duocut-{}", duocut_core::new_id()));
    let ok = std::fs::create_dir_all(c.assets()).and_then(|_| std::fs::write(&f, vec![0; size]));
    let _ = std::fs::remove_file(&f);
    ok.map_err(|e| format!("보관함 폴더에 저장할 수 없어서 만들지 않았습니다. 디스크가 빠졌거나 가득 차지 않았는지, 설정 > 일반의 보관함이 맞는지 봐 주세요 ({e})"))
}
/// 결과를 보관함에 넣는다. 그 사이에 쓸 수 없게 되었으면(외장 디스크가 빠졌다) 버리지 않고 앱의 폴더에 둔다. 돈을 낸 것일 수 있다.
fn store(c: &Core, r: &Request, id: &str, ext: &str, made: Made) -> Res<PathBuf> {
    let text = if r.code.is_some() && r.prompt.is_empty() { if crate::lang::foreign() { "motion" } else { "모션" } } else { r.words() };
    let words: String = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-").chars().take(20).collect();
    let name = format!("{}_{words}_{id}.{ext}", crate::lang::file(r.kind.label()));
    let put = |to: PathBuf| match &made { Made::Bytes(d) => std::fs::write(&to, d), Made::File(t) => std::fs::rename(&t.0, &to).or_else(|_| std::fs::copy(&t.0, &to).map(|_| ())) }
        .map(|_| to.clone()).map_err(|e| { let _ = std::fs::remove_file(&to); e.to_string() });
    clips::asset_path(c, &name).and_then(put).or_else(|e| {
        log(&format!("보관함에 넣지 못함: {e}"));
        let dir = c.data.join("kept");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|_| put(dir.join(name))).map_err(|_| format!("저장하지 못했습니다: {e}"))
    })
}
/// 움직이는 그래픽은 프로젝트 화면과 같은 비율로, 짧은 쪽을 1080으로 그린다.
fn motion_size(c: &Core, p: Option<&Project>) -> (i64, i64) {
    let Some(p) = p else { return Shape::Wide.size() };
    let s = c.canvas(p);
    let k = 1080.0 / s.0.min(s.1).max(1) as f64;
    let even = |v: i64| (v as f64 * k / 2.0).round() as i64 * 2;
    (even(s.0), even(s.1))
}
/// 만들어서 (확장자, 결과)를 준다.
async fn produce(c: &Arc<Core>, r: &Request, e: &Errand) -> Res<(String, Made)> {
    let (id, text, shape) = (e.id.as_str(), r.prompt.trim().to_string(), r.shape.as_deref().unwrap_or("wide"));
    if let Some(e) = &r.engine {
        let m = engines::load(c).into_iter().find(|m| m.id == *e).ok_or("그런 로컬 모델이 없습니다")?;
        return m.run(&text, r.seconds.unwrap_or(5.0), Shape::parse(shape).unwrap_or(Shape::Wide).size(), r.image_path.as_deref(), |t| note(c, id, t, None)).await;
    }
    let bytes = |ext: &str, d: Vec<u8>| Ok((ext.to_string(), Made::Bytes(d)));
    match (r.kind, r.provider.unwrap_or(Provider::System)) {
        (Make::Motion, _) => {
            note(c, id, "그리는 중…", Some(0.0));
            let clear = r.put != "clip" && r.transparent;
            let ext = if clear { "mov" } else { "mp4" };
            let to = Temp::new(&format!(".{ext}"));
            let code = match &r.code { Some(k) => k.as_str(), None => motion::TEMPLATES.iter().find(|t| t.0 == r.template).ok_or("그런 틀이 없습니다")?.3 };
            motion::render(code, json!({ "lines": text.split('\n').collect::<Vec<_>>(), "accent": r.accent }), r.seconds.unwrap_or(4.0).clamp(0.5, 60.0), e.size, clear, &to.0, |f| note(c, id, &format!("그리는 중… {}%", (f * 100.0) as i32), Some(f))).await?;
            Ok((ext.into(), Made::File(to)))
        }
        (Make::Voice, Provider::System) => {
            note(c, id, "읽는 중…", None);
            let (to, c2, want, speed) = (Temp::new(".wav"), c.clone(), r.voice.clone().unwrap_or_default(), r.speed.clamp(0.5, 2.0));
            block(move || {
                let v = c2.engine.voices();
                let v = v.iter().find(|x| **x == want).or_else(|| v.iter().find(|x| !want.is_empty() && x.starts_with(&want))).or(v.first()).ok_or(if cfg!(windows) { "이 컴퓨터에 한국어 목소리가 없습니다. 윈도우 설정의 시간 및 언어 > 음성에서 추가할 수 있습니다" } else { "이 컴퓨터에 한국어 목소리가 없습니다. 시스템 설정의 손쉬운 사용 > 콘텐츠 말하기에서 받을 수 있습니다" })?;
                c2.engine.speak(&text, v, speed, &to.0.to_string_lossy())?;
                Ok(("wav".into(), Made::File(to)))
            }).await
        }
        (Make::Sfx, Provider::System) => {
            let key = sound::EFFECTS.iter().find(|e| e.0 == text || e.1.starts_with(&text)).ok_or_else(|| format!("무료 효과음은 {} 가운데 고를 수 있습니다", sound::EFFECTS.map(|e| e.0).join(", ")))?.0;
            bytes("wav", sound::wav(&sound::both(sound::effect(key).unwrap())))
        }
        (Make::Music, Provider::System) => {
            let mood = sound::MOODS.iter().find(|m| m.0 == text || m.1 == text).ok_or_else(|| format!("무료 배경음은 {} 가운데 고를 수 있습니다", sound::MOODS.map(|m| m.0).join(", ")))?.0;
            note(c, id, "만드는 중…", None);
            let sec = r.seconds.unwrap_or(60.0);
            bytes("wav", block(move || Ok(sound::wav(&sound::music(mood, sec)))).await?)
        }
        (Make::Image, Provider::Openai) => { note(c, id, "OpenAI가 그리는 중…", None); bytes("png", gen::openai_image(&text, shape, r.transparent).await?) }
        (Make::Image, _) => { note(c, id, "Gemini가 그리는 중…", None); bytes("png", gen::gemini_image(&text, shape, r.transparent).await?) }
        (Make::Video, _) => {
            note(c, id, "Gemini가 영상을 만드는 중… (몇 분 걸릴 수 있습니다)", None);
            let first = match &r.image_path {
                Some(p) => {
                    let mime = match Path::new(p).extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() { Some("png") => "image/png", Some("jpg" | "jpeg") => "image/jpeg", Some("webp") => "image/webp", _ => return Err("첫 그림은 png, jpg, webp 파일이어야 합니다".into()) };
                    Some((mime, std::fs::read(p).map_err(|_| "첫 그림을 읽지 못했습니다")?))
                }
                None => None,
            };
            bytes("mp4", gen::gemini_video(&text, r.seconds.unwrap_or(6.0), shape, first).await?)
        }
        (Make::Voice, Provider::Gemini) => { note(c, id, "Gemini가 읽는 중…", None); bytes("wav", gen::gemini_voice(&text, r.voice.as_deref().unwrap_or(""), &r.tone).await?) }
        (Make::Voice, _) => { note(c, id, "ElevenLabs가 읽는 중…", None); bytes("mp3", gen::eleven_voice(&text, r.voice.as_deref().unwrap_or(""), r.speed).await?) }
        (Make::Sfx, _) => { note(c, id, "ElevenLabs가 만드는 중…", None); bytes("mp3", gen::eleven_sound(&text, r.length()).await?) }
        (Make::Music, _) => { note(c, id, "ElevenLabs가 작곡하는 중…", None); bytes("mp3", gen::eleven_music(&text, r.length().unwrap_or(60.0)).await?) }
    }
}
/// 놓은 항목의 번호를 준다.
fn place(c: &Core, r: &Request, path: &str, at: f64) -> Res<String> {
    // 둘이 함께 끝나도 하나씩 넣는다. 영상을 이어 붙이는 동안 줄이 바뀌면 나중 것이 빠진다.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = lock(&ONE);
    let p = c.need()?;
    match r.kind {
        Make::Music => { let v = r.volume; let path = path.to_string(); c.edit(|p| { p.settings.music_path = Some(path); if let Some(v) = v { p.settings.music_volume = v.clamp(0.0, 1.0); } })?; Ok("music".into()) }
        Make::Voice | Make::Sfx => clips::sound(c, path, at, r.volume),
        Make::Image if r.put == "clip" => scene(c, path, r.start, r.seconds, r.scale, r.place),
        Make::Image => {
            let mut q = Proposal::manual(Kind::Image, at, r.end.unwrap_or(at + r.seconds.unwrap_or(4.0)));
            q.path = Some(path.into());
            q.place = Some(r.place.unwrap_or(Place::Center));
            q.scale = Some(r.scale.unwrap_or(if r.transparent { 0.5 } else { 1.0 }));
            clips::put(c, q)
        }
        Make::Motion | Make::Video => {
            if r.put == "clip" || (r.kind == Make::Video && p.track().is_empty()) { return clips::add(c, &[path.into()], r.start, None)?.into_iter().next().ok_or("넣지 못했습니다".into()); }
            clips::picture(c, path, at, None, Some(r.scale.unwrap_or(if r.kind == Make::Motion { 1.0 } else { 0.5 })), None, Some(r.place.unwrap_or(Place::Center)))
        }
    }
}

/// 그림을 본 영상의 한 장면으로 끼운다(at이 없으면 맨 뒤). 영상 위에 얹기만 하면 그 자리의 영상을 가리므로, 빈 화면을 끼우고 꼭 그만큼 위에 놓는다. 끼운 장면의 번호를 준다.
pub fn scene(c: &Core, path: &str, at: Option<f64>, seconds: Option<f64>, scale: Option<f64>, place: Option<Place>) -> Res<String> {
    let p = c.need()?;
    let k = Clip { id: duocut_core::new_id(), path: c.engine.blank(&color(&p))?, face: None, start: 0.0, end: seconds.unwrap_or(4.0).clamp(0.2, 600.0), offset: None, volume: None, voice: None, cams: vec![] };
    let (id, mut from) = (k.id.clone(), 0.0);
    c.edit_same(&p, |p| {
        p.insert(vec![k], at.unwrap_or(p.duration).clamp(0.0, p.duration));
        let Ok((a, b)) = clips::range(p, &id) else { return };
        let mut q = Proposal::manual(Kind::Image, a, b);
        (q.path, q.place, q.scale) = (Some(path.into()), Some(place.unwrap_or(Place::Center)), Some(scale.unwrap_or(1.0).clamp(0.05, 5.0)));
        p.proposals.push(q);
        from = a;
    })?;
    (c.emit)("select", json!({ "clip": id }));
    c.seek(from + 0.01);
    Ok(id)
}

/// 만들기 화면에 보일 것들.
pub fn options(c: &Core) -> Value {
    let ai = lock(&c.ai).clone();
    json!({
        "kinds": Make::ALL.map(|k| json!({ "id": k, "label": k.label(), "chosen": k.work().map_or(Provider::System, |w| ai.get(w).provider),
            "providers": k.providers().iter().map(|p| json!({ "id": p, "label": if *p == Provider::System { "무료 (이 컴퓨터)" } else { p.label() }, "ready": duocut_ai::key_ready(*p).is_ok(), "cost": Request { kind: k, provider: Some(*p), ..Default::default() }.cost() })).collect::<Vec<_>>() })),
        "templates": motion::TEMPLATES.map(|t| json!({ "id": t.0, "label": t.1, "hint": t.2 })), "motionReady": motion::installed(),
        "effects": sound::EFFECTS, "moods": sound::MOODS, "voices": c.engine.voices(), "engines": engines::load(c),
    })
}
