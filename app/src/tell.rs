//! AI에게 주는 상태와 목록. 화면이 쓰는 것(Core::view)과 달리 짧아야 한다.
//! 한 시간짜리 녹화는 자막과 자른 곳이 천 개가 넘어서 그대로 적으면 40만 자가 된다. Claude Code는 5만 자가 넘는 답을 AI에게 주지 않고(파일로 빼 두는데 앱의 AI는 파일을 못 읽는다),
//! Codex는 1만 토큰쯤에서 자르고, 나머지 AI에서는 편집할 때마다 대화에 쌓인다. 그래서 들어갈 만큼만 적고, 남은 것은 구간을 나눠 보게 한다.
use crate::state::*;
use duocut_core::{transcript::Token, Kind, Status};
use duocut_engine::Engine;
use serde_json::{json, Map, Value};
use unicode_normalization::UnicodeNormalization;

/// 답 하나에 적는 글자 수
pub const ROOM: usize = 20_000;
/// 바꾼 뒤에 덧붙이는 상태는 더 짧게
const AFTER: usize = 6_000;

fn size(v: &Value) -> usize { v.to_string().chars().count() + 1 }
/// 남은 자리만큼 앞에서부터 담는다. 다 담지 못하면 남은 수와, 남은 첫 것이 시작하는 시간을 준다.
fn fill(l: Vec<Value>, room: &mut usize) -> (Vec<Value>, Option<Value>) {
    let mut n = 0;
    for x in &l { let s = size(x); if s > *room { break; } *room -= s; n += 1; }
    let left = l.get(n).map(|x| json!({ "left": l.len() - n, "next": if x.is_array() { &x[0] } else { &x["start"] } }));
    (l.into_iter().take(n).collect(), left)
}
/// 빈 값은 빼고, 시간은 천분의 일 초까지만 적는다.
fn slim(v: &mut Value) {
    match v {
        Value::Number(n) if n.is_f64() => *v = json!((v.as_f64().unwrap_or(0.0) * 1000.0).round() / 1000.0),
        Value::Array(l) => l.iter_mut().for_each(slim),
        Value::Object(o) => { o.retain(|_, x| !x.is_null()); o.values_mut().for_each(slim); }
        _ => {}
    }
}
fn take(v: Option<&mut Value>, k: &str) -> Vec<Value> { match v.and_then(Value::as_object_mut).and_then(|o| o.remove(k)) { Some(Value::Array(l)) => l, _ => vec![] } }

/// 상태를 나눠 담은 것. 시간이 있는 셋은 길이가 녹화를 따라 늘어난다.
struct Parts { head: Value, clips: Vec<Value>, items: Vec<Value>, segments: Vec<Value> }
fn parts(c: &Core) -> Parts {
    let mut v = c.view();
    let o = v.as_object_mut().unwrap();
    for k in ["tokens", "layers", "canUndo", "canRedo", "engine", "asks", "canUndoAI", "aiEdited", "thinking", "clipboard", "language"] { o.remove(k); }
    o.insert("engines".into(), json!(crate::engines::load(c).iter().map(|m| json!({ "name": m.name, "makes": m.makes })).collect::<Vec<_>>()));
    // 끝난 만들기는 최근 것 몇 개면 된다.
    if let Some(l) = o.get_mut("jobs").and_then(Value::as_array_mut) { let old = l.len().saturating_sub(5); let mut i = 0; l.retain(|j| { i += 1; i > old || j["state"] == "running" }); }
    if let Some(p) = c.project() {
        o.insert("renderMs".into(), json!(c.engine.render_ms()));
        o.insert("pendingCount".into(), json!(p.proposals.iter().filter(|x| x.status == Status::Pending && x.kind.reviewable()).count()));
        o["project"].as_object_mut().unwrap().remove("clips");   // 위의 clips에 더 자세히 있다
    }
    slim(&mut v);
    let mut clips = take(Some(&mut v), "clips");
    for x in clips.iter_mut().filter_map(Value::as_object_mut) { if !x.contains_key("blank") { x.remove("name"); } x.retain(|k, x| !(k == "volume" && *x == 1.0 || k == "voice" && x.is_null() || k == "voiceOff" && *x == false || k == "faceOffset" && *x == 0.0 || k == "cameras" && x.as_array().is_some_and(|l| l.len() < 2 && l.iter().all(|m| m["number"] == 0)))); }
    let mut items = take(v.get_mut("project"), "proposals");
    for x in items.iter_mut().filter_map(Value::as_object_mut) { x.retain(|k, x| !(k == "status" && x == "accepted" || k == "origin" && x == "manual" || k == "note" && x == "")); }
    items.sort_by(|a, b| a["start"].as_f64().unwrap_or(0.0).total_cmp(&b["start"].as_f64().unwrap_or(0.0)));
    let segments = take(Some(&mut v), "segments").iter().map(|s| if !s["windows"].is_null() { json!([s["start"], s["end"], s["outStart"], s["speed"], s["cam"].as_u64().unwrap_or(0), s["main"], s["windows"]]) } else if !s["main"].is_null() { json!([s["start"], s["end"], s["outStart"], s["speed"], s["cam"].as_u64().unwrap_or(0), s["main"]]) } else if s["cam"].as_u64().unwrap_or(0) > 0 { json!([s["start"], s["end"], s["outStart"], s["speed"], s["cam"]]) } else if s["speed"] == 1.0 { json!([s["start"], s["end"], s["outStart"]]) } else { json!([s["start"], s["end"], s["outStart"], s["speed"]]) }).collect();
    Parts { head: v, clips, items, segments }
}
impl Parts {
    /// from초부터 to초까지에 걸친 것을 room자 안에서 적는다.
    fn page(&self, from: f64, to: f64, kind: Option<Kind>, room: usize) -> Value {
        let mut v = self.head.clone();
        if !v["project"].is_object() { return v; }
        let mut room = room.saturating_sub(size(&v)).max(1500);
        let inside = |a: &Value, b: &Value| b.as_f64().unwrap_or(0.0) >= from && a.as_f64().unwrap_or(0.0) <= to;
        let near = |l: &[Value]| l.iter().filter(|x| inside(&x["start"], &x["end"])).cloned().collect::<Vec<_>>();
        let mut more = Map::new();
        let mut put = |name: &str, l: Vec<Value>| { let (l, left) = fill(l, &mut room); if let Some(x) = left { more.insert(name.into(), x); } json!(l) };
        v["clips"] = put("clips", near(&self.clips));
        v["project"]["proposals"] = put("proposals", near(&self.items).into_iter().filter(|x| kind.is_none_or(|k| x["kind"] == json!(k))).collect());
        if kind.is_none() { v["segments"] = put("segments", self.segments.iter().filter(|x| inside(&x[0], &x[1])).cloned().collect()); }
        if !more.is_empty() { more.insert("how".into(), json!("길어서 다 적지 못했습니다. get_state에 start(위의 next), end, kind를 주면 그 사이를 봅니다")); v["more"] = json!(more); }
        v
    }
}

/// 지금 상태. 구간이나 종류를 주면 그것만.
pub fn state(c: &Core, from: f64, to: f64, kind: Option<Kind>) -> Value { parts(c).page(from, to, kind, ROOM) }

/// 바꾼 뒤에 덧붙이는 상태. 짧은 편집이면 모두, 길면 바꾼 곳 둘레만 적는다. a는 도구에 준 값.
pub fn after(c: &Core, a: &Value) -> Value {
    let p = parts(c);
    let all = p.page(f64::MIN, f64::MAX, None, AFTER);
    if all["more"].is_null() { return all; }
    let id = |x: &&Value| a["id"].is_string() && x["id"] == a["id"];
    let at = ["start", "at", "to", "pasteAt", "time"].iter().find_map(|k| a[*k].as_f64()).or_else(|| p.items.iter().chain(&p.clips).find(id).and_then(|x| x["start"].as_f64()));
    let mut v = at.map_or_else(|| p.page(f64::MAX, f64::MIN, None, AFTER), |t| p.page(t - 5.0, t + 15.0, None, AFTER));
    let mut kinds: Map<String, Value> = Map::new();
    for x in &p.items { let n = kinds.entry(x["kind"].as_str().unwrap_or("")).or_insert(json!(0)); *n = json!(n.as_u64().unwrap_or(0) + 1); }
    let o = v.as_object_mut().unwrap();
    for k in ["engines", "jobs", "lacks"] { o.remove(k); }
    o["project"].as_object_mut().unwrap().remove("settings");
    o.insert("counts".into(), json!({ "clips": p.clips.len(), "proposals": kinds }));
    o.remove("more");
    o.insert("note".into(), json!("긴 편집이라 바꾼 곳 둘레만 적었습니다. 나머지와 설정은 get_state로 봅니다. 길이나 순서를 바꿨으면 뒤쪽의 시간도 바뀌었습니다"));
    v
}

/// 녹화, 프로젝트, 보관함의 목록. 새것부터 들어갈 만큼만 적고, find를 주면 그 글자가 이름에 든 것만 고른다.
pub fn rows(l: Vec<Value>, find: Option<String>) -> String {
    let flat = |s: &str| s.nfc().collect::<String>().to_lowercase();
    let want = find.map(|f| flat(f.trim())).filter(|f| !f.is_empty());
    let mut l: Vec<Value> = l.into_iter().filter(|x| want.as_ref().is_none_or(|f| ["name", "path", "screen", "folder"].iter().any(|k| x[*k].as_str().is_some_and(|s| flat(s).contains(f))))).collect();
    l.iter_mut().for_each(|x| { if let Some(o) = x.as_object_mut() { o.remove("picture"); } slim(x); });
    let (n, (some, left)) = (l.len(), fill(l, &mut { ROOM }));
    let text = json!(some).to_string();
    if left.is_none() { text } else { format!("{text}\n(모두 {n}개인데 새것부터 {}개만 적었습니다. find에 이름의 일부를 주면 찾아 줍니다)", some.len()) }
}

/// 대본. 길면 줄 사이에서 끊고, 어디부터 이어 볼지 적는다.
pub fn transcript(ts: &[Token], from: f64, to: f64) -> String {
    let all = transcript_text(ts, from, to);
    if all.chars().count() <= ROOM { return all; }
    let (mut out, mut n) = (String::new(), 0);
    for line in all.lines() {
        n += line.chars().count() + 1;
        if n > ROOM {
            let next = line.strip_prefix('[').and_then(|l| l.split(']').next()?.parse::<f64>().ok()).unwrap_or(from) - 0.1;   // 적힌 시간은 반올림한 것이라 조금 앞에서 잇는다
            return out + &format!("(뒤에 더 있습니다. start={next:.1}부터 이어서 보세요)");
        }
        out += line; out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 목록을_줄이고_찾는다() {
        let l = |n: usize| (0..n).map(|i| json!({ "name": format!("영상 {i}.mov"), "path": format!("/Users/a/Movies/영상 {i}.mov"), "picture": "/a.jpg", "face": null })).collect::<Vec<_>>();
        let few: Vec<Value> = serde_json::from_str(&rows(l(3), None)).unwrap();
        assert_eq!(few[2], json!({ "name": "영상 2.mov", "path": "/Users/a/Movies/영상 2.mov" }), "쓸 데 없는 것과 빈 값은 뺀다");
        let many = rows(l(5000), None);
        assert!(many.chars().count() < ROOM + 200 && many.contains("모두 5000개인데"), "{}", &many[many.len() - 200..]);
        // 자모가 풀린 이름과 대소문자도 찾는다.
        let one: Vec<Value> = serde_json::from_str(&rows(l(5000), Some(" 영상 4321.MOV ".nfd().collect()))).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(rows(l(9), Some("없음".into())), "[]");
    }
    #[test]
    fn 긴_대본을_이어서_본다() {
        let ts: Vec<Token> = (0..12_000).map(|i| Token { text: format!("낱말{i}"), start: i as f64 * 0.4, end: i as f64 * 0.4 + 0.3, cut: false, word: Some(i), clip: 0, path: String::new(), file_start: 0.0 }).collect();
        let (mut from, mut seen, mut turns) = (0.0, std::collections::BTreeSet::new(), 0);
        loop {
            let t = transcript(&ts, from, f64::MAX);
            assert!(t.chars().count() < ROOM + 100);
            seen.extend(t.split_whitespace().filter_map(|w| w.split_once(':').and_then(|w| w.0.parse::<usize>().ok())));
            turns += 1;
            let Some(n) = t.rsplit_once("start=").and_then(|x| x.1.split('부').next()).and_then(|x| x.parse::<f64>().ok()) else { break };
            assert!(n > from && turns < 50); from = n;
        }
        assert!(seen.len() == 12_000 && turns > 3, "{} {turns}", seen.len());
    }
}
