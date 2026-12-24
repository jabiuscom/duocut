//! 돈이 들거나 바깥으로 나가는 일, AI가 고른 파일과 코드를 쓰는 일은 사용자가 허락해야 한다.
use crate::{remote::Room, state::{lock, Core, Res}, talk};
use serde_json::{json, Value};
use std::{collections::HashMap, sync::Mutex, time::Duration};
use tokio::sync::oneshot;

/// 누가 시킨 일인지. 사용자가 화면에서 직접 한 일은 다시 묻지 않는다. 말소리를 바깥으로 보내는 받아쓰기만은 누가 시켰든 묻는다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who { User, /// 앱 안의 AI
    Ai, /// MCP로 붙은 바깥 프로그램
    Outside }
impl Who {
    pub fn subject(self) -> &'static str { match self { Who::Outside => "바깥 프로그램이", _ => "AI가" } }
}

/// "앱을 끌 때까지 허용"을 누르면 기억할 것. 이것이 없는 물음에는 그 단추가 없고, 매번 묻는다.
/// kind가 같은 일은 그 뒤로 묻지 않되, 드는 양(amount)이 허락한 것보다 많으면 다시 묻는다. covers는 그 단추가 어디까지인지 알리는 말.
pub struct Keep { pub kind: String, pub amount: f64, pub covers: String }
struct Ask { id: String, who: Who, title: String, detail: String, keep: Option<Keep>, tx: oneshot::Sender<bool> }
/// remembered: "앱을 끌 때까지" 허락한 종류와 양. 파일로 남기지 않는다.
#[derive(Default)]
pub struct Asks { list: Mutex<Vec<Ask>>, remembered: Mutex<HashMap<String, f64>> }

/// 시킨 쪽마다 한꺼번에 기다릴 수 있는 허락의 수. 창을 쌓아 놓고 무심코 누르게 만들지 못하게 한다.
const WAITING: usize = 5;

impl Asks {
    pub fn view(&self) -> Value { json!(lock(&self.list).iter().map(|a| json!({ "id": a.id, "title": a.title, "detail": a.detail, "always": a.keep.is_some(), "covers": a.keep.as_ref().map(|k| &k.covers) })).collect::<Vec<_>>()) }
    /// how: "once" | "always" | "none"(기다리는 것 모두 거절) | 그 밖은 거절. 이미 답한 것이면 false.
    pub fn answer(&self, id: &str, how: &str) -> bool {
        let mut l = lock(&self.list);
        let Some(i) = l.iter().position(|a| a.id == id) else { return false };
        if how == "none" { l.clear(); return true; }
        let a = l.remove(i);
        if let (true, Some(k)) = (how == "always", &a.keep) {
            let mut r = lock(&self.remembered);
            let most = r.entry(k.kind.clone()).or_insert(k.amount);
            *most = most.max(k.amount);
            // 뒤에서 같은 것을 물으며 기다리던 일도 함께 허락한다. 그러지 않으면 믿고 자리를 뜬 사이에 거절된다.
            for b in l.extract_if(.., |b| b.keep.as_ref().is_some_and(|b| b.kind == k.kind && b.amount <= *most)) { let _ = b.tx.send(true); }
        }
        let _ = a.tx.send(how == "once" || how == "always");
        true
    }
    /// 그쪽에 "앱을 끌 때까지" 허락한 것을 잊고, 기다리던 물음은 거절한다.
    pub fn forget(&self, who: Who) {
        let mut l = lock(&self.list);
        l.retain(|a| a.who != who);
        lock(&self.remembered).retain(|k, _| !k.starts_with(&format!("{who:?} ")));
    }
}

/// 떠 있는 물음 하나. 답이 나왔든 일이 취소됐든, 버려질 때 창과 메신저의 단추를 치운다.
struct Open<'a> { c: &'a Core, id: String, ok: bool }
impl Open<'_> {
    /// 화면에는 맨 앞의 물음만 보인다.
    fn shown(&self) -> bool { lock(&self.c.asks.list).first().is_some_and(|a| a.id == self.id) }
}
impl Drop for Open<'_> {
    fn drop(&mut self) {
        let left = { let mut l = lock(&self.c.asks.list); l.retain(|a| a.id != self.id); l.len() };
        if left == 0 { (self.c.emit)("ask", Value::Null); }
        crate::remote::settled(self.c, &self.id, self.ok);
        self.c.changed();
    }
}
/// 묻기 시작한다. 이미 허락해 둔 일이면 None. room: 메신저에서 시킨 일이면 그 방에서도 답할 수 있게 한다.
fn open<'a>(c: &'a Core, who: Who, room: Option<Room>, keep: Option<Keep>, title: &str, detail: &str) -> Res<Option<(Open<'a>, oneshot::Receiver<bool>)>> {
    let keep = keep.map(|k| Keep { kind: format!("{who:?} {}", k.kind), ..k });   // 앱 안의 AI에게 허락한 것이 바깥 프로그램에까지 넘어가지 않게
    let ((tx, rx), id, title, detail) = (oneshot::channel(), duocut_core::new_id(), seen(title), seen(detail));
    {
        let mut l = lock(&c.asks.list);
        // 줄을 쥔 채로 본다. 같은 것을 막 허락하는 중이면 엇갈려서 한 번 더 묻게 된다.
        if keep.as_ref().is_some_and(|k| lock(&c.asks.remembered).get(&k.kind).is_some_and(|most| k.amount <= *most)) { return Ok(None); }
        if l.iter().filter(|a| a.who == who).count() >= WAITING { return Err(format!("허락을 기다리는 일이 이미 {WAITING}개라서 묻지 못했습니다. 거절된 것은 아니니, 그 가운데 하나에 답이 나온 뒤에 다시 해 주세요")); }
        l.push(Ask { id: id.clone(), who, title: title.clone(), detail: detail.clone(), keep, tx });
    }
    (c.emit)("ask", json!(room.is_none()));
    c.changed();
    if let Some(r) = room { crate::remote::asked(c, &id, &title, &detail, r); }
    Ok(Some((Open { c, id, ok: false }, rx)))
}
/// 답이 올 때까지 기다린다. 정해 둔 시간(처음에는 5분) 동안 답이 없으면 거절로 본다. 뒤에 서 있어서 아직 보이지 않는 동안은 세지 않는다.
/// 묻던 일이 멈추거나 버려지면 물음도 사라진다. no는 허락하지 않았을 때 할 말.
pub async fn wait(c: &Core, who: Who, room: Option<Room>, keep: Option<Keep>, title: &str, detail: &str, no: &str) -> Res<()> {
    let Some((mut o, mut rx)) = open(c, who, room, keep, title, detail)? else { return Ok(()) };
    let minutes = c.minutes();
    let mut left = minutes * 600;
    while left > 0 {
        if let Ok(r) = tokio::time::timeout(Duration::from_millis(100), &mut rx).await { o.ok = r.unwrap_or(false); break; }
        talk::going()?;
        if o.shown() { left -= 1; }
    }
    if o.ok { talk::going() } else { Err(no.replace("5분 안에", &format!("{minutes}분 안에"))) }
}
/// 도구가 도는 실에서 묻는다.
pub fn permit(c: &Core, who: Who, keep: Option<Keep>, title: &str, detail: &str, no: &str) -> Res<()> { tauri::async_runtime::block_on(wait(c, who, talk::room(), keep, title, detail, no)) }
#[cfg(all(test, target_os = "macos"))]
pub fn ask(c: &Core, who: Who, kind: Option<&str>, title: &str, detail: &str) -> bool { permit(c, who, kind.map(|k| Keep { kind: k.into(), amount: 0.0, covers: String::new() }), title, detail, "").is_ok() }

/// 물음에 보일 글. 보이지 않거나 글의 방향을 바꾸는 글자는 부호로 적고, 이어진 빈 줄은 하나로 줄인다.
/// 화면에 보인 것과 실제로 하는 일이 달라 보이거나, 봐야 할 것이 한참 아래에 숨지 않게.
fn seen(text: &str) -> String {
    let hidden = |c: char| c.is_control() && c != '\t' || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}');
    let mut was = false;
    text.replace("\r\n", "\n").split('\n').filter(|l| { let blank = l.trim().is_empty(); !(std::mem::replace(&mut was, blank) && blank) })
        .map(|l| l.chars().map(|c| if hidden(c) { format!("\\u{{{:X}}}", c as u32) } else { c.into() }).collect::<String>()).collect::<Vec<_>>().join("\n")
}
/// 창에 보일 만큼만 자른다. 잘랐으면 모두 몇 자인지 함께 적어, 뒤에 숨은 것이 있음을 알린다.
pub fn cut(text: &str, max: usize) -> String {
    let n = text.chars().count();
    if n > max { format!("{}\n… (모두 {n}자 가운데 앞 {max}자)", text.chars().take(max).collect::<String>()) } else { text.into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 자른_글을_알린다() {
        assert_eq!(cut("가나다", 3), "가나다");
        assert_eq!(cut("가나다라", 3), "가나다\n… (모두 4자 가운데 앞 3자)");
    }
    #[test]
    fn 숨은_글자를_보인다() {
        assert_eq!(seen("한글 a\tb\r\n\n \n\n끝 \u{1f469}"), "한글 a\tb\n\n끝 \u{1f469}");
        assert_eq!(seen("go(\"\u{202e}gpj.exe\")\u{200b}\u{1b}[2K\u{2066}\u{feff}"), r#"go("\u{202E}gpj.exe")\u{200B}\u{1B}[2K\u{2066}\u{FEFF}"#);
    }
}
