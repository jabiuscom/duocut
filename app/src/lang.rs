//! 앱이 쓰는 말. 코드에는 한국어로 적고, 사용자에게 보일 때 영어로 옮긴다. 옮긴 글은 화면과 함께 쓰는 ui/en.js에 있다.
//! 값이 끼워진 글은 틀을 찾아 맞춘다. 화면의 ui/lang.js와 같은 방식이다.
use std::{collections::HashMap, sync::{atomic::{AtomicBool, Ordering::Relaxed}, OnceLock}};

static ENGLISH: AtomicBool = AtomicBool::new(false);
pub fn english() -> bool { ENGLISH.load(Relaxed) }
/// 고른 것(ko, en). 비어 있으면 컴퓨터의 말을 따른다.
pub fn set(picked: &str) {
    let on = match picked { "ko" => false, "en" => true, _ => !system().to_lowercase().starts_with("ko") };
    ENGLISH.store(on, Relaxed);
    duocut_messenger::ENGLISH.store(on, Relaxed);
    duocut_engine::ENGLISH.store(on, Relaxed);
}
/// 컴퓨터에서 맨 앞에 둔 말. 알 수 없으면 한국어로 본다.
fn system() -> String {
    static S: OnceLock<String> = OnceLock::new();
    S.get_or_init(|| ask().filter(|l| !l.trim().is_empty()).unwrap_or("ko".into())).clone()
}

#[cfg(target_os = "macos")]
fn ask() -> Option<String> {
    let o = std::process::Command::new("/usr/bin/defaults").args(["read", "-g", "AppleLanguages"]).output().ok()?;
    String::from_utf8_lossy(&o.stdout).split('"').nth(1).map(Into::into)
}
#[cfg(windows)]
fn ask() -> Option<String> { let mut b = [0u16; 85]; let n = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut b) }; (n > 1).then(|| String::from_utf16_lossy(&b[..n as usize - 1])) }
#[cfg(not(any(target_os = "macos", windows)))]
fn ask() -> Option<String> { std::env::var("LANG").ok() }

struct Frame { key: &'static str, said: Vec<&'static str>, at: Vec<&'static str>, size: usize }
type Words = HashMap<&'static str, &'static str>;
struct Book { words: Words, frames: Vec<Frame> }
fn hangul(s: &str) -> usize { s.chars().filter(|c| ('가'..='힣').contains(c)).count() }
/// "가 {0} 나 {1}" → (["가 ", " 나 ", ""], ["0", "1"]). 숫자가 아닌 중괄호는 글자로 본다.
fn split(k: &str) -> (Vec<&str>, Vec<&str>) {
    let (mut said, mut at, mut from, mut i) = (vec![], vec![], 0, 0);
    while let Some(a) = k[i..].find('{').map(|a| a + i) {
        i = a + 1;
        let n = k[i..].bytes().take_while(u8::is_ascii_digit).count();
        if n > 0 && k[i + n..].starts_with('}') { said.push(&k[from..a]); at.push(&k[i..i + n]); i += n + 1; from = i; }
    }
    said.push(&k[from..]);
    (said, at)
}
fn book() -> &'static Book {
    static B: OnceLock<Book> = OnceLock::new();
    B.get_or_init(|| {
        let t = include_str!("../ui/en.js");
        let m: HashMap<String, String> = serde_json::from_str(t.trim_start_matches("window.EN = ").trim_end().trim_end_matches(';')).expect("en.js");
        let words: Words = m.into_iter().map(|(k, v)| (&*k.leak(), &*v.leak())).collect();
        let mut frames: Vec<Frame> = words.keys().filter_map(|k| { let (said, at) = split(k); let size = hangul(k); (!at.is_empty() && size > 0).then_some(Frame { key: k, said, at, size }) }).collect();
        frames.sort_by(|a, b| b.size.cmp(&a.size).then(b.key.chars().count().cmp(&a.key.chars().count())).then(a.key.cmp(b.key)));
        Book { words, frames }
    })
}
fn fits(b: &Book, f: &Frame, t: &str) -> Option<Vec<(&'static str, String)>> {
    let last = f.said.len() - 1;
    if !t.starts_with(f.said[0]) || !t.ends_with(f.said[last]) { return None; }
    let (mut i, end, mut got) = (f.said[0].len(), t.len() - f.said[last].len(), vec![]);
    for n in 1..=last {
        if i > t.len() { return None; }
        let j = if n == last { end } else { t[i..].find(f.said[n])? + i };
        if j < i { return None; }
        // 빈 줄 다음에 오는 것은 옮겨 적은 내용(보낼 글, 코드)이다. 통째로 아는 글이 아니면 손대지 않는다.
        let x = &t[i..j];
        got.push((f.at[n - 1], if f.said[n - 1].ends_with("\n\n") { b.words.get(x).copied().unwrap_or(x).into() } else { turn(b, x) }));
        i = j + f.said[n].len();
    }
    Some(got)
}
fn frame(b: &Book, t: &str, weak: bool) -> Option<String> {
    b.frames.iter().filter(|f| (f.size < 4) == weak).find_map(|f| {
        let got = fits(b, f, t)?;
        let (said, at) = split(b.words[f.key]);
        let mut o = String::from(said[0]);
        for (n, a) in at.iter().enumerate() { if let Some(g) = got.iter().find(|g| g.0 == *a) { o += &g.1; } o += said[n + 1]; }
        Some(o)
    })
}
fn turn(b: &Book, t: &str) -> String {
    if hangul(t) == 0 { return t.into(); }
    if let Some(e) = b.words.get(t) { return e.to_string(); }
    if let Some(e) = frame(b, t, false) { return e; }
    for by in ["\n", ". ", ": "] {
        if !t.contains(by) { continue; }
        let l: Vec<&str> = t.split(by).collect();
        return l.iter().enumerate().map(|(i, x)| match b.words.get(format!("{x}.").as_str()) { Some(e) if by == ". " && i + 1 < l.len() => e.trim_end_matches('.').into(), _ => turn(b, x) }).collect::<Vec<_>>().join(by);
    }
    if t.chars().count() <= 60 { frame(b, t, true).unwrap_or(t.into()) } else { t.into() }
}
/// 사용자에게 보일 글을 고른 말로 옮긴다. 모르는 글은 그대로 둔다.
pub fn told(t: &str) -> String { if english() { turn(book(), t) } else { t.into() } }

#[cfg(test)]
mod tests {
    use super::*;
    fn e(t: &str) -> String { turn(book(), t) }
    #[test]
    fn 값이_끼워진_글도_옮긴다() {
        assert_eq!(e("저장했습니다"), "Saved");
        assert_eq!(e("영상 5개로 20초짜리 순위 쇼츠를 만들었습니다"), "Made a 20s ranking short from 5 videos");
        assert_eq!(e("영상 9개로 200초짜리 순위 쇼츠를 만들었습니다. 쇼츠는 3분까지라서 더 줄여야 합니다"), "Made a 200s ranking short from 9 videos. Shorts can be up to 3 minutes, so it needs to be shorter");
        assert_eq!(e("파일을 찾을 수 없습니다: /a/내 영상.mp4"), "File not found: /a/내 영상.mp4");
        assert_eq!(e("already English {0}"), "already English {0}");
    }
    #[test]
    fn 보내려는_내용은_옮기지_않는다() {
        let t = format!("아래 글이 {}(으)로 전송됩니다.\n\n저장했습니다. 이건 사용자가 쓴 글", "OpenAI");
        assert!(e(&t).ends_with("저장했습니다. 이건 사용자가 쓴 글"), "{}", e(&t));
        assert!(e(&t).starts_with("The text below is sent to OpenAI"), "{}", e(&t));
    }
    /// 화면의 글(tx)이 모두 en.js에 있고, 끼워 넣는 자리가 서로 같은지 본다. 글을 고치면 en.js도 함께 고쳐야 한다.
    #[test]
    fn 화면의_글은_모두_영어로도_있다() {
        let b = book();
        for (k, v) in &b.words {
            let (mut x, mut y) = (split(k).1, split(v).1);
            x.sort(); x.dedup(); y.sort(); y.dedup();
            assert_eq!(x, y, "끼워 넣는 자리가 다릅니다: {k} → {v}");
            assert_eq!(hangul(v), 0, "영어에 한글이 있습니다: {v}");
        }
        let mut lack = vec![];
        for f in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/ui")).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "js") && !["en.js", "lang.js"].contains(&&*f.file_name().to_string_lossy())) {
            for k in keys(&std::fs::read_to_string(f.path()).unwrap()) { if !b.words.contains_key(k.as_str()) { lack.push(format!("{:?}: {k}", f.file_name())); } }
        }
        assert!(lack.is_empty(), "en.js에 없는 글:\n{}", lack.join("\n"));
    }
    /// 자바스크립트에서 tx('…')와 tx`…`의 열쇠를 꺼낸다. 템플릿 속의 ${…}는 {0}, {1}이 되고, 그 안의 tx도 찾는다.
    fn keys(s: &str) -> Vec<String> {
        let c: Vec<char> = s.chars().collect();
        let (mut out, mut i) = (vec![], 0);
        while i + 3 < c.len() {
            let start = c[i] == 't' && c[i + 1] == 'x' && (i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == '_' || c[i - 1] == '.'));
            if start && c[i + 2] == '`' { i = template(&c, i + 3, &mut out); }
            else if start && c[i + 2] == '(' && (c[i + 3] == '\'' || c[i + 3] == '"') {
                let (q, mut k, mut j) = (c[i + 3], String::new(), i + 4);
                while c[j] != q { if c[j] == '\\' { j += 1; k.push(if c[j] == 'n' { '\n' } else { c[j] }); } else { k.push(c[j]); } j += 1; }
                out.push(k);
                i = j + 1;
            } else { i += 1; }
        }
        out
    }
    fn template(c: &[char], mut i: usize, out: &mut Vec<String>) -> usize {
        let (mut k, mut n) = (String::new(), 0);
        while c[i] != '`' {
            if c[i] == '\\' { i += 1; k.push(if c[i] == 'n' { '\n' } else { c[i] }); i += 1; }
            else if c[i] == '$' && c[i + 1] == '{' {
                k += &format!("{{{n}}}");
                n += 1;
                let (from, mut deep) = (i + 2, 1);
                i += 2;
                while deep > 0 {
                    match c[i] {
                        '{' => deep += 1, '}' => deep -= 1,
                        q @ ('\'' | '"') => { i += 1; while c[i] != q { if c[i] == '\\' { i += 1; } i += 1; } }
                        '`' => { let mut skip = vec![]; i = template(c, i + 1, &mut skip); continue; }
                        _ => {}
                    }
                    i += 1;
                }
                out.extend(keys(&c[from..i - 1].iter().chain(&[' '; 4]).collect::<String>()));
            } else { k.push(c[i]); i += 1; }
        }
        out.push(k);
        i + 1
    }
}
