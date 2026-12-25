//! 메신저(텔레그램, 디스코드) 연결. 사용자가 직접 만든 봇으로 글·단추·파일을 주고받는다.
//! 여기서는 주고받는 방법만 다룬다. 누구의 말을 듣고 무엇을 할지는 앱(app/src/remote.rs)이 정한다.
//! 봇의 열쇠(토큰)는 주소와 머리글에 들어간다. 오류 글이나 기록에 섞이지 않게 `net`으로만 알린다.
mod discord;
mod telegram;

use reqwest::Client;
/// 봇의 명령 설명을 영어로 등록할지
pub static ENGLISH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{path::Path, time::Duration};

pub type Res<T> = Result<T, String>;
pub type On<'a> = &'a (dyn Fn(Event) + Send + Sync);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind { Telegram, Discord }
impl Kind {
    pub const ALL: [Kind; 2] = [Kind::Telegram, Kind::Discord];
    pub fn label(self) -> &'static str { match self { Kind::Telegram => "텔레그램", Kind::Discord => "디스코드" } }
    pub fn id(self) -> &'static str { match self { Kind::Telegram => "telegram", Kind::Discord => "discord" } }
    /// 봇이 한 번에 보낼 수 있는 파일 크기(2026-12 공식 문서: 텔레그램 50MB, 디스코드 20MiB). 조금 남겨 둔다.
    pub fn send_limit(self) -> u64 { match self { Kind::Telegram => 49_000_000, Kind::Discord => 20_000_000 } }
    /// 봇이 받을 수 있는 파일 크기. 텔레그램은 20MB까지만 내준다.
    pub fn take_limit(self) -> u64 { match self { Kind::Telegram => 20_000_000, Kind::Discord => 500_000_000 } }
    /// 한 번에 보낼 수 있는 글자 수(텔레그램 4096, 디스코드 2000). 조금 남겨 둔다.
    fn letters(self) -> usize { match self { Kind::Telegram => 4000, Kind::Discord => 1900 } }
}

/// 말을 건 사람과 그 방. 둘만 있는 방의 말만 들어온다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Who { pub chat: String, pub user: String, pub name: String }
#[derive(Clone, Debug, PartialEq)]
pub struct File { pub name: String, pub mime: String, /// 모르면 0
    pub size: u64, /// 텔레그램은 파일 번호, 디스코드는 주소
    at: String }

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// 봇과 이어졌다. link는 휴대폰이나 브라우저에서 봇을 여는(부르는) 주소.
    /// fresh: 앞의 연결을 이어 가지 못하고 새로 시작했다. 끊겨 있던 동안 온 말은 받지 못했을 수 있다.
    Online { name: String, link: String, fresh: bool },
    /// 잠깐 끊겼다. 저절로 다시 잇는다.
    Trouble(String),
    /// late: 앱이 꺼져 있는 동안 쌓여 있던 말. quoted: 다른 곳의 글을 전달한 것.
    /// album: 한꺼번에 보낸 여러 장의 묶음 번호. 텔레그램은 묶음도 한 장씩 따로 준다.
    Say { who: Who, text: String, files: Vec<File>, quoted: bool, late: bool, album: Option<String> },
    /// 단추를 눌렀다. message는 그 단추가 달린 글의 번호.
    Press { who: Who, message: String, data: String },
}

/// 보내는 파일을 보여 주는 방법.
#[derive(Clone, Copy, Debug)]
pub enum Show { Picture, Video { width: u32, height: u32, seconds: u32 } }

#[derive(Clone, Debug, Default)]
pub struct Fail { pub text: String, /// 파일이 너무 커서 거절됐다
    pub big: bool, /// 열쇠가 틀렸다. 다시 해도 소용없다
    dead: bool, more: More }
impl From<Fail> for String { fn from(f: Fail) -> String { f.text } }
/// 다시 해 볼 만한지
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum More { /// 다시 해도 같다
    #[default] No, /// 서버에 닿지도 못했다
    Far, /// 서버가 나중에 하라고 했거나 잠깐 고장 났다. 적어도 기다릴 시간(초)
    Later(f64), /// 답을 받지 못했다. 보낸 것이 이미 닿았을 수도 있다
    Lost }

/// 주소에 열쇠가 들어 있을 수 있어서, 주소를 뺀 까닭만 남긴다.
fn net(e: reqwest::Error) -> Fail {
    let more = if e.is_connect() { More::Far } else { More::Lost };
    let text = if e.is_timeout() { "답이 너무 늦습니다".into() } else if e.is_connect() { "인터넷에 연결하지 못했습니다".into() } else { format!("연결이 끊겼습니다: {}", e.without_url()) };
    Fail { text, more, ..Default::default() }
}
/// 서버가 오류로 답한 것을 다시 해 볼지. wait: 서버가 기다리라고 한 시간(초).
fn retry(status: u16, wait: Option<f64>) -> More {
    match (wait, status) { (Some(s), _) => More::Later(s), (_, 504) => More::Lost, (_, 500..) => More::Later(0.0), _ => More::No }
}

#[derive(Clone)]
pub struct Bot { pub kind: Kind, api: String, token: String, http: Client }
impl Bot {
    pub fn new(kind: Kind, token: &str) -> Res<Bot> { Bot::at(kind, token, match kind { Kind::Telegram => "https://api.telegram.org", Kind::Discord => "https://discord.com/api/v10" }) }
    /// 시험할 때는 가짜 서버의 주소를 준다.
    pub fn at(kind: Kind, token: &str, api: &str) -> Res<Bot> {
        let t = token.trim();
        let t = t.strip_prefix("Bot ").unwrap_or(t).trim();
        let plain = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        let ok = match kind {
            Kind::Telegram => t.split_once(':').is_some_and(|(a, b)| !a.is_empty() && a.chars().all(|c| c.is_ascii_digit()) && plain(b)),
            Kind::Discord => t.split('.').count() == 3 && t.split('.').all(plain),
        };
        if !ok { return Err(match kind { Kind::Telegram => "텔레그램 봇의 토큰이 아닙니다. BotFather가 준 '숫자:영문' 모양의 글을 그대로 붙여 넣어 주세요", Kind::Discord => "디스코드 봇의 토큰이 아닙니다. 개발자 페이지의 Bot 메뉴에서 받은 글을 그대로 붙여 넣어 주세요" }.into()); }
        let http = Client::builder().user_agent(match kind { Kind::Telegram => concat!("DuoCut/", env!("CARGO_PKG_VERSION")).to_string(), Kind::Discord => discord::agent() })
            // 쉬던 연결을 다시 쓰지 않는다. 컴퓨터가 잠들었다 깨거나 인터넷이 바뀌면 이미 죽은 연결에 보내게 되는데, 닿았는지 알 수 없어서 영상은 다시 보내지도 못한다.
            .pool_max_idle_per_host(0).connect_timeout(Duration::from_secs(15)).http1_only().build().map_err(|e| e.to_string())?;
        Ok(Bot { kind, api: api.trim_end_matches('/').into(), token: t.into(), http })
    }

    /// 봇에게 오는 것을 계속 받는다. 끊기면 다시 잇고, 더 할 수 없을 때(열쇠가 틀림)만 그 까닭을 주고 끝난다.
    /// 그만두려면 이 작업을 취소(drop)한다.
    pub async fn listen(&self, on: On<'_>) -> String { match self.kind { Kind::Telegram => telegram::listen(self, on).await, Kind::Discord => discord::listen(self, on).await } }

    /// 글을 보내고 그 글의 번호를 준다. 길면 나눠 보내고, 단추(글자, 누르면 돌아오는 값)는 마지막 글에 단다.
    pub async fn say(&self, chat: &str, text: &str, buttons: &[(&str, &str)]) -> Result<String, Fail> {
        let parts = split(text, self.kind.letters());
        let mut id = String::new();
        for (i, t) in parts.iter().enumerate() {
            let b = if i + 1 == parts.len() { buttons } else { &[] };
            id = self.again(false, || async { match self.kind { Kind::Telegram => telegram::say(self, chat, t, b).await, Kind::Discord => discord::say(self, chat, t, b).await } }).await?;
        }
        Ok(id)
    }
    /// 보낸 글을 바꾸고 단추를 없앤다.
    pub async fn edit(&self, chat: &str, message: &str, text: &str) -> Result<(), Fail> {
        self.again(false, || async { match self.kind { Kind::Telegram => telegram::edit(self, chat, message, text).await, Kind::Discord => discord::edit(self, chat, message, text).await } }).await
    }
    /// 그림이나 영상을 보낸다.
    pub async fn send(&self, chat: &str, path: &Path, caption: &str, show: Show) -> Result<(), Fail> {
        let data = std::fs::read(path).map_err(|e| Fail { text: format!("보낼 파일을 읽지 못했습니다: {e}"), ..Default::default() })?;
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or("file".into());
        let caption = split(caption, 900).swap_remove(0);
        self.again(true, || async { match self.kind { Kind::Telegram => telegram::send(self, chat, &name, &data, &caption, show).await, Kind::Discord => discord::send(self, chat, &name, &data, &caption).await } }).await
    }
    /// 잠깐의 문제면 기다렸다가 다시 한다. 인터넷이 잠깐 끊긴 탓에 답이나 완성 영상이 사라지지 않게 한다.
    /// 이미 닿았는지 모를 때는 글만 다시 보낸다. 같은 글이 두 번 가는 것은 빠지는 것보다 낫지만, 영상은 그렇지 않다.
    async fn again<T, F: std::future::Future<Output = Result<T, Fail>>>(&self, file: bool, f: impl Fn() -> F) -> Result<T, Fail> {
        let mut up = 0;   // 서버까지 올라간 횟수. 큰 파일을 자꾸 올리지 않는다
        for wait in WAITS {
            let r = f().await;
            let least = match r.as_ref().map_or_else(|e| e.more, |_| More::No) { More::Far => 0.0, More::Later(s) if s <= 60.0 && (!file || up < 3) => { up += 1; s + 0.2 } More::Lost if !file => 0.0, _ => return r };
            // 가짜 서버로 시험할 때는 거의 쉬지 않는다.
            tokio::time::sleep(Duration::from_secs_f64(if self.api.starts_with("http://127.0.0.1") { wait / 100.0 } else { wait.max(least) })).await;
        }
        f().await
    }
    /// "쓰는 중" 표시. 텔레그램은 5초, 디스코드는 10초쯤 보인다. 안 되어도 그만이다.
    pub async fn typing(&self, chat: &str) { match self.kind { Kind::Telegram => telegram::typing(self, chat).await, Kind::Discord => discord::typing(self, chat).await } }
    /// 받은 파일을 내려받아 to에 쓴다.
    pub async fn fetch(&self, f: &File, to: &Path) -> Res<()> { Ok(self.again(true, || self.pull(f, to)).await?) }
    async fn pull(&self, f: &File, to: &Path) -> Result<(), Fail> {
        use std::io::Write;
        let bad = |text: String| Fail { text, ..Default::default() };
        // 보내는 것과 달리 받는 것은 되풀이해도 해가 없다. 도중에 끊겼으면 다시 받는다. 너무 느려서 못 받은 것은 다시 해도 같다.
        let cut = |e: reqwest::Error| { let slow = e.is_timeout(); let f = net(e); Fail { more: if f.more == More::Lost && !slow { More::Later(0.0) } else { f.more }, ..f } };
        let max = self.kind.take_limit();
        if f.size > max { return Err(bad(too_big(self.kind))); }
        let url = match self.kind { Kind::Telegram => telegram::address(self, f).await?, Kind::Discord => discord::address(self, f).map_err(bad)? };
        let mut r = self.http.get(url).timeout(Duration::from_secs(1200)).send().await.map_err(cut)?;
        let status = r.status().as_u16();
        if !r.status().is_success() { return Err(Fail { more: retry(status, None), ..bad(format!("파일을 받지 못했습니다 ({status})")) }); }
        let mut out = std::fs::File::create(to).map_err(|e| bad(format!("파일을 저장하지 못했습니다: {e}")))?;
        let mut n = 0u64;
        while let Some(b) = r.chunk().await.map_err(cut)? {
            n += b.len() as u64;
            if n > max { return Err(bad(too_big(self.kind))); }
            out.write_all(&b).map_err(|e| bad(format!("파일을 저장하지 못했습니다: {e}")))?;
        }
        Ok(())
    }
}
fn too_big(k: Kind) -> String { format!("{} 봇은 {}MB까지만 받을 수 있습니다", k.label(), k.take_limit() / 1_000_000) }

/// 다시 하기 전에 쉬는 시간(초). 모두 더하면 20분쯤이라, 인터넷이 한동안 끊겨도 답과 완성 영상을 잃지 않는다.
const WAITS: [f64; 13] = [1.0, 2.0, 4.0, 8.0, 15.0, 30.0, 60.0, 60.0, 60.0, 120.0, 240.0, 300.0, 300.0];

/// 적은 그대로 보이게 한다. 디스코드는 글을 마크다운으로 읽어서, 그대로 보내면 ||사이의 글||은 검게 가려지고 *, _, `와 줄 맨 앞의 -는 사라진다.
pub fn plain(k: Kind, t: &str) -> String {
    if k == Kind::Telegram { return t.into(); }
    let (mut out, mut head) = (String::new(), true);
    for c in t.chars() {
        if r"\*_~`|[<>#".contains(c) || head && c == '-' { out.push('\\'); }
        head = c == '\n' || head && c.is_whitespace();
        out.push(c);
    }
    out
}
/// 글자 수(UTF-16) 한도에 맞춰 나눈다. 되도록 줄, 그다음 낱말 사이에서 끊는다.
fn split(text: &str, max: usize) -> Vec<String> {
    let (mut out, mut cur, mut n) = (vec![], String::new(), 0);
    for c in text.trim().chars() {
        if n + c.len_utf16() > max {
            // 넘치는 글자가 줄이나 낱말 사이면 바로 여기가 끊을 자리다. 앞쪽 절반에서 끊으면 너무 잘게 나뉜다.
            let here = cur.len();
            let back = |x| cur.rfind(x).filter(|i| *i > here / 2);
            let at = if c == '\n' { Some(here) } else { back('\n').or(if c == ' ' { Some(here) } else { back(' ') }) };
            // 낱말 가운데를 끊어야 하면, \와 그것이 꾸미는 글자(plain)는 떼어 놓지 않는다.
            let end = at.unwrap_or(here - (here - cur.trim_end_matches('\\').len()) % 2);
            let rest = cur.get(at.map_or(end, |i| i + 1)..).unwrap_or("").to_string();
            cur.truncate(end);
            out.push(std::mem::replace(&mut cur, rest));
            if at == Some(here) { n = 0; continue; }
            n = cur.encode_utf16().count();
        }
        cur.push(c);
        n += c.len_utf16();
    }
    if !cur.trim().is_empty() || out.is_empty() { out.push(cur); }
    out
}

/// 글 칸들과 파일 하나를 담은 multipart 본문. (Content-Type, 내용)
fn form(fields: &[(&str, String)], field: &str, name: &str, data: &[u8]) -> (String, Vec<u8>) {
    let mark = format!("duocut-{}", uuid::Uuid::new_v4().simple());
    let name: String = name.chars().filter(|c| !c.is_control()).map(|c| if c == '"' || c == '\\' { '_' } else { c }).collect();
    let mime = match name.rsplit('.').next().unwrap_or("").to_lowercase().as_str() { "mp4" | "m4v" => "video/mp4", "mov" => "video/quicktime", "jpg" | "jpeg" => "image/jpeg", "png" => "image/png", _ => "application/octet-stream" };
    let mut b = Vec::with_capacity(data.len() + 1024);
    for (k, v) in fields { b.extend(format!("--{mark}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").into_bytes()); }
    b.extend(format!("--{mark}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n").into_bytes());
    b.extend_from_slice(data);
    b.extend(format!("\r\n--{mark}--\r\n").into_bytes());
    (format!("multipart/form-data; boundary={mark}"), b)
}
fn text(v: &Value) -> String { match v { Value::String(s) => s.clone(), Value::Null => String::new(), v => v.to_string() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 글을_나눈다() {
        assert_eq!(split("", 10), [""]);
        assert_eq!(split("  짧은 글 ", 10), ["짧은 글"]);
        assert_eq!(split("가나다라 마바사 아자차", 8), ["가나다라 마바사", "아자차"]);
        assert_eq!(split("가나다라마바사", 3), ["가나다", "라마바", "사"]);
        assert_eq!(split("첫째 줄\n둘째 줄", 7), ["첫째 줄", "둘째 줄"]);
        assert_eq!(split("첫째 줄\n둘째 줄", 4), ["첫째 줄", "둘째 줄"]);
        assert_eq!(split("가 나다라마바", 5), ["가 나다라", "마바"], "너무 앞에서 끊지 않는다");
        // 그림 글자는 두 칸으로 센다.
        assert_eq!(split("😀😀😀", 4), ["😀😀", "😀"]);
        let long = "말 한 마디\n".repeat(3000);
        let parts = split(&long, 4000);
        assert!(parts.iter().all(|p| p.encode_utf16().count() <= 4000 && !p.is_empty()));
        assert_eq!(parts.join("\n"), long.trim(), "빠지는 글이 없다");
        // 코드를 적은 그대로 보이게 하고, 나눌 때 꾸밈표를 떼어 놓지 않는다.
        assert_eq!((plain(Kind::Discord, "a || b*c `x`"), plain(Kind::Telegram, "a || b")), (r"a \|\| b\*c \`x\`".into(), "a || b".into()));
        assert_eq!(plain(Kind::Discord, "- a\n  - b - c"), "\\- a\n  \\- b - c", "줄 맨 앞의 -는 점으로 바뀐다");
        let code = plain(Kind::Discord, &"||\\".repeat(700));
        let parts = split(&code, 2000);
        assert!(parts.concat() == code && parts.iter().all(|p| p.len() <= 2000 && (p.len() - p.trim_end_matches('\\').len()) % 2 == 0), "{parts:?}");
    }
    #[test]
    fn 토큰을_거른다() {
        let ok = |k, t: &str| Bot::new(k, t).is_ok();
        assert!(ok(Kind::Telegram, " 123456:ABC-DEF_1234 \n") && ok(Kind::Discord, "Bot abc.d_e.f-g"));
        for t in ["", "123456", "x:abc", "123:", "123:a b", "123:a/../b", "123:가"] { assert!(!ok(Kind::Telegram, t), "{t}"); }
        for t in ["", "a.b", "a.b.c.d", "a..c", "a.b.c\r\nX: 1"] { assert!(!ok(Kind::Discord, t), "{t:?}"); }
    }
    #[test]
    fn 파일을_담는다() {
        let (t, b) = form(&[("a", "가\n나".into())], "video", "이름\"\r\n.mp4", b"\x00\xff--");
        let mark = t.split("boundary=").nth(1).unwrap();
        let s = b.iter().map(|x| *x as char).collect::<String>();
        assert!(s.starts_with(&format!("--{mark}\r\n")) && s.ends_with(&format!("\u{0}\u{ff}--\r\n--{mark}--\r\n")));
        assert!(String::from_utf8_lossy(&b).contains("name=\"video\"; filename=\"이름_.mp4\"\r\nContent-Type: video/mp4\r\n\r\n"));
        assert!(String::from_utf8_lossy(&b).contains("name=\"a\"\r\n\r\n가\n나\r\n"));
    }
}
