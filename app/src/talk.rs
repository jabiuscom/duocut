//! 앱 안의 AI와 나누는 대화. 화면에서 시킨 말도 메신저로 온 말도 하나의 대화로 이어진다.
use crate::{asks::Who, connect, make, remote::Room, state::{self, lock, Core, Res}, tools::AppTools};
use duocut_ai::{config::Job, tree, Ask, Choice, Provider, Session};
use duocut_core::{History, Project};
use serde_json::json;
use std::{cell::RefCell, future::Future, sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc, Mutex}, time::{Duration, Instant}};
use tokio::{sync::oneshot, task::AbortHandle};

const PROMPT: &str = include_str!("../prompt.txt");
/// 화면을 영어로 쓰는 사람에게
const ENGLISH: &str = "- 이 사용자는 앱을 영어로 쓴다. 위에 한국어로 답하라고 적힌 곳은 모두 영어로 바꾸어 따른다: 답은 짧고 쉬운 영어로 하고, 영상에 넣는 제목·자막·대본도 사용자가 다른 말을 원하지 않으면 영어로 쓴다. 다만 사용자가 다른 언어로 말하면 그 언어로 답한다. 도구가 돌려주는 한국어 글은 그대로 옮기지 말고 뜻만 전한다.";

/// 한 번의 부탁. 거기서 나온 도구와 만들기가 함께 들고 있다.
#[derive(Default)]
pub struct Turn {
    /// 멈췄거나 끝났다. 그 뒤에 온 도구는 아무것도 바꾸지 못한다.
    over: Flag,
    /// 메신저에서 시킨 일이면 그 방
    pub room: Option<Room>,
    /// 맡은 편집의, 일하기 전 모습. AI가 스스로 다른 것을 열면 그것으로 바뀐다.
    was: Mutex<Option<Project>>,
    /// AI가 편집을 바꿨는지
    edited: AtomicBool,
    /// AI가 일하는 동안 사용자도 고쳤는지
    mixed: AtomicBool,
}
impl Turn {
    /// 맡은 편집이 그대로 열려 있는지 본다. 사용자가 그 사이에 다른 것을 열었으면 AI는 거기에 손대지 않는다.
    pub fn fits(&self, now: Option<&Project>) -> Res<()> {
        let mut was = lock(&self.was);
        if was.is_none() { *was = now.cloned(); }   // 아무것도 열지 않고 시켰다. 처음 만난 것을 맡는다
        if was.as_ref().map(|p| &p.screen_path) == now.map(|p| &p.screen_path) { return Ok(()); }
        Err("사용자가 그 사이에 이 편집을 닫거나 다른 것을 열었습니다. 지금 열린 것을 고치지 말고, 하던 것을 다시 열지도 말고, 어디까지 했는지 사용자에게 알리세요".into())
    }
    pub fn mark(&self) { self.edited.store(true, Relaxed); }
}

#[derive(Default)]
pub struct Talk { session: tokio::sync::Mutex<Session>, /// 마지막 부탁. 끝나거나 멈춘 뒤에도 남겨 두어, 늦게 온 도구를 가린다
    now: Mutex<Option<(AbortHandle, Arc<Turn>)>>, /// 다음 부탁부터 새 대화로 시작할지
    fresh: AtomicBool, /// AI가 마친 바로 뒤의 편집
    after: Mutex<Option<Project>> }
impl Talk {
    pub fn last(&self) -> Option<Arc<Turn>> { lock(&self.now).as_ref().map(|n| n.1.clone()) }
    fn turn(&self) -> Option<Arc<Turn>> { self.last().filter(|t| !t.over.load(Relaxed)) }
    pub fn busy(&self) -> bool { self.turn().is_some() }
    /// 지금 하는 일을 메신저에서 시켰으면 그 방
    pub fn room(&self) -> Option<Room> { self.turn().and_then(|t| t.room.clone()) }
    /// AI가 마친 뒤에 사용자가 더 고쳤는지. 그러면 'AI가 한 일 되돌리기'가 그것까지 되돌린다.
    pub fn touched(&self, now: Option<&Project>) -> bool { lock(&self.after).as_ref().is_some_and(|p| now != Some(p)) || self.last().is_some_and(|t| t.mixed.load(Relaxed)) }
    /// AI가 일하는 동안 다른 쪽(화면)이 고쳤다. 편집의 자물쇠를 쥔 채로 부르지 않는다.
    pub fn also(&self) { if HEED.with_borrow(|h| h.turn.is_none() && !h.ai) { if let Some(t) = self.turn() { t.mixed.store(true, Relaxed); } } }
}

// 멈추기. 도구는 따로 도는 실에서 끝까지 돌기 때문에, 기다리던 쪽을 끊는 것만으로는 멈추지 않는다.
// 그래서 깃발을 세워 두고, 도구가 무엇을 바꾸거나 보내기 직전마다 본다.

pub type Flag = Arc<AtomicBool>;
/// 버려질 때 깃발을 세운다. 부른 쪽이 사라진 것(멈추기, 끊긴 연결)을 안다.
#[derive(Default)]
pub struct Leave(pub Flag);
impl Drop for Leave { fn drop(&mut self) { self.0.store(true, Relaxed); } }
/// 이 실에서 도는 일이 살펴야 할 것: 하나라도 서면 그만둘 깃발들과, 앱 안의 AI가 하는 일이면 그 부탁
#[derive(Clone, Default)]
pub struct Heed { pub flags: Vec<Flag>, pub turn: Option<Arc<Turn>>, /// 앱 안의 AI가 시켜 둔 만들기가 끝나서 넣는 것인지. 부탁이 끝난 뒤에도 넣으므로 turn으로는 알 수 없다.
    pub ai: bool }
thread_local! { static HEED: RefCell<Heed> = RefCell::default(); }
/// 살피면서 한다. 실은 다른 일이 다시 쓰므로, 끝나면(터져도) 앞의 것으로 돌려놓는다.
pub fn heeding<T>(mut h: Heed, f: impl FnOnce() -> T) -> T {
    struct Back(Heed);
    impl Drop for Back { fn drop(&mut self) { HEED.set(std::mem::take(&mut self.0)); } }
    if let Some(t) = &h.turn { h.flags.push(t.over.clone()); }
    let _back = Back(HEED.replace(h));
    f()
}
pub fn stopped() -> bool { HEED.with_borrow(|h| h.flags.iter().any(|f| f.load(Relaxed))) }
/// 계속해도 되는지. 무엇을 바꾸거나 보내거나 보관함에 넣기 직전에 본다.
pub fn going() -> Res<()> { if stopped() { Err("도중에 멈춰서 하지 않았습니다".into()) } else { Ok(()) } }
/// 이 실의 일이 앱 안의 AI가 하는 것이면 그 부탁
pub fn turn() -> Option<Arc<Turn>> { HEED.with_borrow(|h| h.turn.clone()) }
pub fn room() -> Option<Room> { turn().and_then(|t| t.room.clone()) }
/// 기다리는 동안에도 멈추라는 말을 듣는다.
pub async fn unless<T>(f: impl Future<Output = Res<T>>) -> Res<T> {
    let mut f = std::pin::pin!(f);
    loop { going()?; if let Ok(r) = tokio::time::timeout(Duration::from_millis(100), f.as_mut()).await { return r; } }
}
/// 편집을 바꾸기 직전에, 편집의 자물쇠를 쥔 채로 부른다(state.rs의 edit). 멈춘 일과, 맡지 않은 편집에 닿은 AI의 일을 막고 AI가 바꾼 것을 적어 둔다.
pub fn minding(h: &History, f: impl FnOnce(&mut Project)) -> Res<impl FnOnce(&mut Project)> {
    going()?;
    let turn = turn();
    if let Some(t) = &turn { t.fits(h.project.as_ref())?; }
    Ok(move |p: &mut Project| { let was = turn.is_some().then(|| p.clone()); f(p); if let (Some(t), Some(was)) = (turn, was) { if *p != was { t.mark(); } } })
}
/// 다른 편집을 열기 직전에 부른다(state.rs의 show). AI가 스스로 여는 것이면 그 뒤로는 그것을 맡는다.
pub fn opening(p: &Project) -> Res<()> {
    going()?;
    if let Some(t) = turn() {
        let mut was = lock(&t.was);
        if was.as_ref().is_none_or(|w| w.screen_path != p.screen_path) { *was = Some(p.clone()); t.edited.store(false, Relaxed); }
    }
    Ok(())
}

/// AI에게 시킨다. 하는 일과 답은 화면에 알리고, 답은 돌려준 곳으로도 온다(도중에 멈추면 아무것도 오지 않고 닫힌다).
/// extra: 이번 부탁에만 붙는 조건. from: 메신저에서 시킨 일이면 그 방.
pub fn send(c: &Arc<Core>, text: String, extra: Option<String>, from: Option<Room>) -> Res<oneshot::Receiver<Res<String>>> {
    let choice = lock(&c.ai).get(Job::Chat);   // now를 쥐기 전에 읽는다. 쥔 채로 다른 자물쇠를 기다리면 멈추기까지 막힌다
    let mut now = lock(&c.talk.now);
    if now.as_ref().is_some_and(|n| !n.1.over.load(Relaxed)) { return Err("AI가 아직 일하고 있습니다".into()); }
    let (tx, rx) = oneshot::channel();
    *lock(&c.before_ai) = None;
    let turn = Arc::new(Turn { room: from, was: Mutex::new(c.project()), ..Default::default() });
    let (over, mark) = (Leave(turn.over.clone()), Working(c.clone(), turn.clone()));
    let door = c.door.inside();   // 열쇠는 부탁마다 새것이다. 앞서 멈춘 AI가 늦게 부른 것이 이 부탁의 일로 여겨지지 않게
    (c.emit)("ai", json!({ "start": text, "from": turn.room.as_ref().map(|r| r.kind.label()) }));
    let (c2, t2) = (c.clone(), turn.clone());
    let job = tauri::async_runtime::spawn(async move {
        let r = ask(&c2, &t2, door, &choice, &text, extra.as_deref()).await;
        drop(mark);
        if let Err(e) = &r { state::log(&format!("AI({}): {e}", choice.provider.label())); }
        (c2.emit)("ai", match &r { Ok(t) => json!({ "done": t }), Err(e) => json!({ "error": e }) });
        drop(over);   // 화면에 다 알린 다음에 끝난 것으로 치되, 답을 받은 쪽은 바로 다음 것을 시킬 수 있게 그보다 먼저
        let _ = tx.send(r);
    });
    *now = Some((job.inner().abort_handle(), turn));
    Ok(rx)
}
async fn ask(c: &Arc<Core>, turn: &Arc<Turn>, door: Res<(String, String)>, choice: &Choice, text: &str, extra: Option<&str>) -> Res<String> {
    duocut_ai::ready(choice)?;
    // 명령줄 AI는 앱의 도구를 MCP로 쓴다. 문이 열리지 않았으면 시작하지 않는다.
    let (url, key) = match choice.provider { Provider::ClaudeCode | Provider::Codex => door?, _ => Default::default() };
    let context = {
        let (a, out) = (lock(&c.at).clone(), if choice.provider == Provider::ClaudeCode { connect::names(c) } else { vec![] });
        let open = c.project().map_or("없음".into(), |p| format!("{} ({:.1}초)", state::name(&p), p.duration));
        let manner = lock(&c.prefs).manner.trim().to_string();
        let manner = if manner.is_empty() { String::new() } else { format!("[사용자가 늘 지켜 달라고 한 것]\n{manner}\n\n") };
        format!("{manner}[상황] 열린 프로젝트: {open}, 재생 위치: {:.2}초, 화면에서 고른 것: {}{}{}", a.0, if a.1.is_null() { "없음".into() } else { a.1.to_string() },
            if out.is_empty() { String::new() } else { format!(", 쓸 수 있는 바깥 도구: {}", out.join(", ")) }, extra.map(|x| format!("\n[이번 부탁의 조건]\n{x}")).unwrap_or_default())
    };
    let system = if crate::lang::english() { format!("{PROMPT}\n{ENGLISH}") } else { PROMPT.into() };
    let step = |n: &str| (c.emit)("ai", json!({ "step": n }));
    let mut session = c.talk.session.lock().await;
    if c.talk.fresh.swap(false, Relaxed) { *session = Session::default(); }
    duocut_ai::ask(choice, &mut session, Ask { system: &system, context: &context, text, tools: Arc::new(AppTools(c.clone(), Who::Ai, Some(turn.clone()))), mcp_url: &url, mcp_key: &key, dir: &c.data.join("ai"), links: connect::links(c), on_step: &step }).await
}
/// 일하는 동안의 표시. 끝나거나 멈출 때, AI가 바꾼 것이 있으면 한 번에 되돌릴 수 있게 앞의 것을 남긴다.
/// 사용자가 다른 편집을 열었거나 그 사이에 새로 시켰으면 남기지 않는다. 되돌릴 곳이 거기가 아니다.
struct Working(Arc<Core>, Arc<Turn>);
impl Drop for Working {
    fn drop(&mut self) {
        let (c, turn) = (&self.0, &self.1);
        let now = c.project();   // 한 문장에 쓰면 was를 쥔 채로 편집을 기다린다. 도구(minding)는 거꾸로 편집을 쥐고 was를 기다려서, 겹치면 앱이 굳는다
        let was = lock(&turn.was).clone();
        if let (Some(was), Some(now)) = (was, now) {
            if turn.edited.load(Relaxed) && was.screen_path == now.screen_path && was != now && c.talk.last().is_some_and(|t| Arc::ptr_eq(&t, turn)) {
                *lock(&c.before_ai) = Some(was);
                *lock(&c.talk.after) = Some(now);
            }
        }
        c.changed();
    }
}
/// 하던 일과, 그 일에서 시작한 만들기를 멈춘다. 하던 일이 없으면 앞서 AI가 시작해 둔 만들기를 멈춘다. 아무것도 없었으면 false.
pub fn stop(c: &Core) -> bool {
    let now = lock(&c.talk.now).as_ref().filter(|n| !n.1.over.swap(true, Relaxed)).cloned();
    if let Some((job, _)) = &now { job.abort(); }
    let made = make::stop(c, now.as_ref().map(|n| &n.1));
    if now.is_some() { (c.emit)("ai", json!({ "stopped": true })); }
    c.changed();
    now.is_some() || made
}
/// 멈추고 대화를 처음부터 새로 시작한다. 하던 일이 없었으면, 앞서 시작한 만들기는 그대로 끝까지 한다.
pub fn reset(c: &Core) { if c.talk.busy() { stop(c); } c.talk.fresh.store(true, Relaxed); (c.emit)("ai", json!({ "new": true })); }
/// 앱을 끄기 직전에 부른다. 띄워 둔 프로그램(claude, codex, 렌더링, 모델)은 앱이 끝나도 저절로 끝나지 않아서, 그대로 두면 혼자 남아 돈과 전기를 쓴다.
pub fn quit(c: &Core) {
    let began = Instant::now();
    let now = lock(&c.talk.now).clone();
    if let Some((job, turn)) = &now { turn.over.store(true, Relaxed); job.abort(); }
    let jobs: Vec<AbortHandle> = make::quit(c).into_iter().chain(now.map(|n| n.0)).collect();
    // 끊긴 일들이 저마다 뒷정리를 한다(모델 서버에 맡긴 작업 취소, 크롬 끝내기). 그것이 끝날 때까지 잠깐만 기다린다.
    let busy = || jobs.iter().any(|j| !j.is_finished()) || crate::engines::stopping() || !tree::running().is_empty();
    while busy() && began.elapsed() < Duration::from_millis(1500) { std::thread::sleep(Duration::from_millis(20)); }
    for p in tree::running() { tree::kill(p); }
}
