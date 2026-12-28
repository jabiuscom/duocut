//! 앱이 쓰는 말. 코드에는 한국어로 적고, 사용자에게 보일 때 옮긴다. 옮긴 글은 화면과 함께 쓰는 ui/lang/<말>.js에 있다.
//! 언어팩에 없는 글은 영어로, 영어에도 없으면 한국어 그대로 보인다.
//! 값이 끼워진 글은 틀을 찾아 맞춘다. 화면의 ui/lang.js와 같은 방식이다.
use std::{collections::HashMap, sync::{atomic::{AtomicUsize, Ordering::Relaxed}, OnceLock}};

/// 언어 하나: 부호, 스스로 부르는 이름, AI에게 알려 줄 이름, 컴퓨터의 목소리를 찾을 말, 받아쓸 말, 언어팩
pub struct Lang { pub code: &'static str, pub name: &'static str, pub english: &'static str, voice: &'static str, pub heard: &'static str, pack: &'static str }
macro_rules! langs { ($($code:literal $name:literal $english:literal $voice:literal $heard:literal)*) => { &[
    Lang { code: "ko", name: "한국어", english: "Korean", voice: "ko", heard: "ko-KR", pack: "" },
    $(Lang { code: $code, name: $name, english: $english, voice: $voice, heard: $heard, pack: include_str!(concat!("../ui/lang/", $code, ".js")) }),*
] } }
/// 맨 앞은 한국어(코드에 적힌 말), 그다음은 영어(기본).
pub const LANGS: &[Lang] = langs! {
    "en" "English" "English" "en" "en-US"
    "ja" "日本語" "Japanese" "ja" "ja-JP"
    "zh-Hans" "简体中文" "Simplified Chinese" "zh_CN" "zh-CN"
    "zh-Hant" "繁體中文" "Traditional Chinese" "zh_TW" "zh-TW"
    "es" "Español" "Spanish" "es" "es-ES"
    "pt-BR" "Português (Brasil)" "Brazilian Portuguese" "pt_BR" "pt-BR"
    "fr" "Français" "French" "fr" "fr-FR"
    "de" "Deutsch" "German" "de" "de-DE"
    "it" "Italiano" "Italian" "it" "it-IT"
    "ru" "Русский" "Russian" "ru" "ru-RU"
    "tr" "Türkçe" "Turkish" "tr" "tr-TR"
    "id" "Bahasa Indonesia" "Indonesian" "id" "id-ID"
    "vi" "Tiếng Việt" "Vietnamese" "vi" "vi-VN"
};
static NOW: AtomicUsize = AtomicUsize::new(0);
pub fn now() -> &'static Lang { &LANGS[NOW.load(Relaxed)] }
/// 한국어가 아닌 말로 쓰는가
pub fn foreign() -> bool { NOW.load(Relaxed) > 0 }
/// 앱이 짓는 파일 이름의 앞부분. 한국어가 아니면 어느 말이든 영어로 적는다. 이 이름으로 무슨 파일인지 알아보기도 한다(core의 speaks, 화면의 called).
pub fn file(kind: &str) -> &str { if !foreign() { return kind; } match kind { "모션 그래픽" => "Motion", "이미지" => "Image", "영상" => "Video", "음성" => "Voice", "효과음" => "SFX", "배경 음악" => "Music", "녹음" => "Recording", "소리" => "Sound", k => k } }
/// 고른 말의 부호. 비어 있거나 모르는 말이면 컴퓨터의 말을 따른다.
pub fn set(picked: &str) {
    let n = LANGS.iter().position(|l| l.code == picked).unwrap_or_else(|| { static S: OnceLock<usize> = OnceLock::new(); *S.get_or_init(|| fit(&ask())) });
    NOW.store(n, Relaxed);
    let _ = duocut_messenger::TOLD.set(told);
    *duocut_engine::TONGUE.lock().unwrap_or_else(|e| e.into_inner()) = LANGS[n].voice;
}
/// 컴퓨터가 좋아하는 말을 차례로 보고, 언어팩이 있는 첫 번째를 고른다. 하나도 없으면 영어.
fn fit(want: &[String]) -> usize {
    want.iter().find_map(|w| {
        let w = w.trim().replace('_', "-").to_lowercase();
        let part = |x: &str| w.split('-').any(|p| p == x);
        let code = match w.split(['-', '.']).next()? {
            "zh" | "yue" => if part("hant") || !part("hans") && ["tw", "hk", "mo"].iter().any(|r| part(r)) { "zh-Hant" } else { "zh-Hans" },
            "pt" => "pt-BR",
            "in" => "id",
            l => LANGS.iter().find(|x| x.code == l)?.code,
        };
        LANGS.iter().position(|l| l.code == code)
    }).unwrap_or(1)
}

#[cfg(target_os = "macos")]
fn ask() -> Vec<String> {
    // 맥의 설정에서 이 앱의 언어만 따로 정했으면 그것이 먼저다. 정하지 않았으면 읽을 것이 없다.
    let read = |of: &str| std::process::Command::new("/usr/bin/defaults").args(["read", of, "AppleLanguages"]).output().map(|o| listed(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default();
    [read("io.github.jabiuscom.duocut"), read("-g")].concat()
}
/// `defaults`가 적어 주는 ("ko-KR", "en-US") 꼴. 따옴표가 없는 말(en, ja)도 있다.
#[cfg(target_os = "macos")]
fn listed(o: &str) -> Vec<String> { o.split(['(', ')', ',', '\n']).map(|l| l.trim().trim_matches('"').to_string()).filter(|l| !l.is_empty()).collect() }
#[cfg(windows)]
fn ask() -> Vec<String> {
    // 화면에 쓰는 말이 먼저다. 날짜와 숫자의 지역 설정은 그것과 다를 수 있다.
    use windows::Win32::Globalization::{GetUserDefaultLocaleName, GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut n, mut size, mut b) = (0u32, 1024u32, [0u16; 1024]);
    let mut v: Vec<String> = if unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, Some(windows::core::PWSTR(b.as_mut_ptr())), &mut size) }.is_ok() { b[..(size as usize).min(1024)].split(|c| *c == 0).filter(|l| !l.is_empty()).map(String::from_utf16_lossy).collect() } else { vec![] };
    let mut b = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(&mut b) };
    if n > 1 { v.push(String::from_utf16_lossy(&b[..n as usize - 1])); }
    v
}
#[cfg(not(any(target_os = "macos", windows)))]
fn ask() -> Vec<String> { std::env::var("LANG").into_iter().collect() }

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
/// 언어팩 파일 하나. 앞의 이름(window.EN =)과 끝의 쌍반점을 떼면 JSON이다.
fn pack(t: &str) -> HashMap<String, String> { serde_json::from_str(t.split_once('=').map_or("{}", |x| x.1).trim().trim_end_matches(';')).expect("언어팩") }
fn book(n: usize) -> &'static Book {
    static B: [OnceLock<Book>; LANGS.len()] = [const { OnceLock::new() }; LANGS.len()];
    B[n].get_or_init(|| {
        let mut m = pack(LANGS[1].pack);
        if n > 1 { m.extend(pack(LANGS[n].pack)); }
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
pub fn told(t: &str) -> String { match NOW.load(Relaxed) { 0 => t.into(), n => turn(book(n), t) } }

#[cfg(test)]
mod tests {
    use super::*;
    fn e(t: &str) -> String { turn(book(1), t) }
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
    #[test]
    fn 컴퓨터의_말을_따라간다() {
        let f = |l: &[&str]| LANGS[fit(&l.iter().map(|x| x.to_string()).collect::<Vec<_>>())].code;
        for (l, want) in [("ko-KR", "ko"), ("en-GB", "en"), ("ja", "ja"), ("zh-Hans-CN", "zh-Hans"), ("zh-CN", "zh-Hans"), ("zh-Hant-TW", "zh-Hant"), ("zh-HK", "zh-Hant"), ("zh-Hans-HK", "zh-Hans"), ("pt-PT", "pt-BR"), ("es-419", "es"), ("fr-CA", "fr"), ("de_DE.UTF-8", "de"), ("in-ID", "id"), ("sv-SE", "en"), ("", "en")] { assert_eq!(f(&[l]), want, "{l}"); }
        assert_eq!((f(&["sv-SE", "de-DE", "ko-KR"]), f(&[])), ("de", "en"), "언어팩이 있는 첫 번째 말");
        #[cfg(target_os = "macos")]
        assert_eq!((listed("(\n    \"ko-KR\",\n    en\n)\n"), listed("")), (vec!["ko-KR".to_string(), "en".into()], vec![]));
    }
    /// 화면의 파일들은 한 쪽에서 함께 읽히므로, 맨 바깥에서 같은 이름을 두 번 만들면 뒤 파일이 통째로 안 읽힌다(파일마다 하는 문법 검사로는 안 잡힌다).
    #[test]
    fn 화면_파일들이_같은_이름을_두_번_만들지_않는다() {
        let (dir, mut seen, mut bad) = (std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui"), std::collections::HashMap::new(), vec![]);
        let page = std::fs::read_to_string(dir.join("index.html")).unwrap();
        let files: Vec<&str> = page.split("<script src=\"").skip(1).filter_map(|x| x.split('"').next()).collect();
        assert!(files.len() > 10, "index.html에서 스크립트를 찾지 못했습니다");
        for f in files {
            for line in std::fs::read_to_string(dir.join(f)).unwrap().lines() {
                let Some(rest) = ["const ", "let ", "function ", "async function ", "class "].iter().find_map(|k| line.strip_prefix(k)) else { continue };
                let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect();
                if name.is_empty() { continue; }
                if let Some(first) = seen.insert(name.clone(), f) { bad.push(format!("{name}: {first}와 {f}")); }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
    /// 화면의 글(tx)이 모두 en.js에 있고, 끼워 넣는 자리가 서로 같은지 본다. 글을 고치면 en.js도 함께 고쳐야 한다.
    #[test]
    fn 화면의_글은_모두_영어로도_있다() {
        let (b, mut bad) = (book(1), vec![]);
        for l in &LANGS[1..] {
            for (k, v) in pack(l.pack) {
                let (mut x, mut y) = (split(&k).1, split(&v).1);
                x.sort(); x.dedup(); y.sort(); y.dedup();
                if x != y { bad.push(format!("{}: 끼워 넣는 자리가 다릅니다: {k} → {v}", l.code)); }
                if hangul(&v) > 0 { bad.push(format!("{}: 한글이 남아 있습니다: {v}", l.code)); }
                if !b.words.contains_key(k.as_str()) { bad.push(format!("{}: en.js에 없는 글입니다: {k}", l.code)); }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
        let mut lack = vec![];
        for f in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/ui")).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "js") && f.file_name() != "lang.js") {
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
