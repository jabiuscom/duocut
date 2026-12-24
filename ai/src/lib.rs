//! AI 연결. 하는 일마다 어떤 AI를 쓸지 따로 고른다.
//! 편집은 모두 앱의 도구(Tools)로만 한다. 그래서 어떤 AI를 골라도 할 수 있는 일이 같다.
mod claude_api;
mod cli;
mod compat;
pub mod config;
pub mod gen;
pub mod tree;
pub mod vault;

pub use config::{check_url, Choice, Config, Job, Provider};
use serde_json::Value;
use std::{future::Future, pin::Pin, sync::Arc};

pub type Res<T> = Result<T, String>;

#[derive(Clone, Debug)]
pub struct ToolDef { pub name: String, pub description: String, pub schema: Value }

#[derive(Clone, Debug, Default)]
pub struct ToolOut { pub text: String, pub error: bool, /// (종류, base64)
    pub image: Option<(String, String)> }

/// 앱이 AI에게 내주는 도구들.
pub trait Tools: Send + Sync {
    fn list(&self) -> Vec<ToolDef>;
    fn call(&self, name: String, args: Value) -> Pin<Box<dyn Future<Output = ToolOut> + Send + '_>>;
}

/// 이어지는 대화. 다른 AI로 바꾸면 새로 시작한다.
#[derive(Default)]
pub struct Session {
    who: Option<(Provider, String, String)>,
    /// Claude Code·Codex가 기억하는 대화 번호
    cli: Option<String>,
    claude: Vec<anthropic::types::beta::messages::BetaMessageParam>,
    compat: Vec<Value>,
    /// 부탁을 하는 중. 도중에 멈추면(취소) 끄는 곳까지 오지 못해 켜진 채로 남는다.
    open: bool,
}

pub struct Ask<'a> {
    pub system: &'a str,
    /// 화면에 보이지 않게 함께 보내는 상황 설명
    pub context: &'a str,
    pub text: &'a str,
    pub tools: Arc<dyn Tools>,
    /// CLI로 도는 AI가 붙을 앱의 MCP 주소와 열쇠. 열쇠는 Authorization: Bearer 머리글로 보내야 한다.
    pub mcp_url: &'a str,
    pub mcp_key: &'a str,
    /// CLI를 돌릴 빈 폴더
    pub dir: &'a std::path::Path,
    /// 도구를 쓸 때마다 이름을 알린다
    pub on_step: &'a (dyn Fn(&str) + Send + Sync),
    /// 사용자가 켜 둔 바깥 도구. Claude Code에서만 쓴다.
    pub links: Links,
}
/// 바깥 MCP 연결. 열쇠는 env로만 넘기고(명령줄에 보이지 않게), servers에는 ${이름}으로 적는다.
/// 명령으로 띄우는 서버는 이 env를 저절로 물려받지 않는다. 필요한 것은 그 서버 설정의 "env"에 적어 준다.
#[derive(Clone, Default)]
pub struct Links { pub servers: Vec<(String, Value)>, pub env: Vec<(String, String)>, /// claude.ai에 연결해 둔 것을 쓰는지
    pub connectors: bool, /// 쓰지 않을 claude.ai 도구
    pub off: Vec<String> }
impl Ask<'_> { fn message(&self) -> String { format!("{}\n\n{}", self.context, self.text) } }

/// 한 번의 지시에서 도구를 주고받는 횟수의 한도. 끝없이 도는 것을 막는다.
const TURNS: usize = 60;
const TOO_LONG: &str = "작업이 너무 길어져 멈췄습니다.";
/// 연결하지 못했을 때 덧붙이는 말. 맥은 같은 집·회사의 다른 컴퓨터에 붙는 것을 앱마다 허락받게 하고, 막혀 있으면 "연결하지 못함"으로만 나온다.
pub const OTHER_MACHINE: &str = if cfg!(target_os = "macos") { " 다른 컴퓨터의 모델이면 '시스템 설정 > 개인정보 보호 및 보안 > 로컬 네트워크'에서 DuoCut을 켜고 다시 해 주세요." } else { "" };

/// 도중에 그만둔 부탁(start부터)을 대화에서 뺀다. 반쯤 끝난 대화가 다음 지시를 망치지 않게.
/// 대화가 모델이 받을 수 있는 길이를 넘었으면 앞의 것도 지운다. 두면 다음 부탁도 같은 오류가 난다. 회사마다 말이 달라서 글로 가린다.
fn drop_half<T>(history: &mut Vec<T>, start: usize, why: String) -> String {
    history.truncate(start);
    let e = why.to_lowercase();
    if !["too long", "too large", "context length", "context_length", "context window", "context size", "maximum number of tokens", "too many tokens"].iter().any(|k| e.contains(k)) { return why; }
    if start == 0 { return format!("한 번에 보낼 수 있는 길이를 넘었습니다. 구간을 나눠서 시켜 주세요. ({why})"); }
    history.clear();
    "대화가 너무 길어져서 앞의 대화를 지웠습니다. 이어서 할 일을 다시 말해 주세요.".into()
}

/// 고른 AI에게 시키고 마지막 답을 받는다. 멈추려면 이 작업을 취소(drop)한다.
pub async fn ask(c: &Choice, s: &mut Session, q: Ask<'_>) -> Res<String> {
    let who = (c.provider, c.model.clone(), c.url.clone());
    if s.who.as_ref() != Some(&who) { *s = Session { who: Some(who), ..Default::default() }; }
    // 사용자가 멈춘 부탁은 대화에 하다 만 채로 남아 있다. 알려 주지 않으면 AI가 그 일까지 이어서 한다.
    let context = if std::mem::replace(&mut s.open, true) { format!("[앞의 부탁은 사용자가 도중에 멈췄습니다. 이어서 하라는 말이 없으면 그 일은 하지 않습니다.]\n{}", q.context) } else { q.context.to_string() };
    let q = Ask { context: &context, ..q };
    let r = match c.provider {
        Provider::ClaudeCode => cli::claude(c, s, q).await,
        Provider::Codex => cli::codex(c, s, q).await,
        Provider::Anthropic => match claude_api::client() { Ok(a) => claude_api::run(c, &a, &mut s.claude, q).await, Err(e) => Err(e) },
        Provider::Openai | Provider::Gemini | Provider::Local => compat::run(c, &mut s.compat, q).await,
        Provider::System | Provider::Elevenlabs => Err("이 일은 운영체제 기능이 맡습니다".into()),
    };
    s.open = false;
    r
}

/// 그 AI에서 고를 수 있는 모델 이름들. 돈이 드는 요청은 보내지 않는다.
pub async fn models(c: &Choice) -> Res<Vec<String>> {
    match c.provider {
        Provider::ClaudeCode => Ok(["sonnet", "opus", "haiku"].map(String::from).to_vec()),
        Provider::Anthropic => claude_api::models(&claude_api::client()?).await,
        Provider::Openai | Provider::Gemini | Provider::Local => compat::models(c).await,
        _ => Ok(vec![]),
    }
}

/// 지금 정말 이어지는지 물어본다. 목록만 받아 보므로 돈은 들지 않는다.
pub async fn check(c: &Choice) -> Res<String> {
    let look = async {
        match c.provider {
            Provider::ClaudeCode | Provider::Codex => match signed(c.provider).await { Some(true) => Ok("로그인되어 있습니다. 바로 쓸 수 있습니다".into()), Some(false) => Err("설치되어 있지만 로그인하지 않았습니다".into()), None => ready(c).map(|_| "설치되어 있습니다. 로그인했는지는 알 수 없습니다".into()) },
            Provider::Elevenlabs => gen::voices().await.map(|v| format!("이어졌습니다. 쓸 수 있는 목소리가 {}개 있습니다", v.len())),
            Provider::System => Ok("이 컴퓨터 안에서 합니다. 이을 것이 없습니다".into()),
            _ => match models(c).await? { m if m.is_empty() => Err("이어졌지만 쓸 수 있는 모델이 없습니다".into()), m if !c.model.is_empty() && !m.contains(&c.model) => Ok(format!("이어졌습니다. 다만 고른 모델({})이 목록에 없습니다", c.model)), m => Ok(format!("이어졌습니다. 쓸 수 있는 모델이 {}개 있습니다", m.len())) },
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(20), look).await.unwrap_or_else(|_| Err("20초 안에 답이 없습니다. 인터넷이나 그 프로그램이 켜져 있는지 확인해 주세요".into()))
}

pub use cli::find as find_program;
pub use cli::hide;
pub use cli::{connectors, signed};
/// 열쇠가 필요한 회사면 열쇠가 있는지.
pub fn key_ready(p: Provider) -> Res<()> { if p.needs_key() { vault::key(p).map(|_| ()) } else { Ok(()) } }

/// 지금 바로 쓸 수 있는지. 못 쓰면 무엇을 해야 하는지 알려 준다.
pub fn ready(c: &Choice) -> Res<()> {
    match c.provider {
        Provider::ClaudeCode => cli::find("claude").map(|_| ()).ok_or("Claude Code가 이 컴퓨터에 없습니다. Claude 앱과는 따로 설치해야 합니다".into()),
        Provider::Codex => cli::find("codex").map(|_| ()).ok_or("Codex가 이 컴퓨터에 없습니다. ChatGPT 앱과는 따로 설치해야 합니다".into()),
        Provider::Anthropic | Provider::Openai | Provider::Gemini if !vault::has(c.provider) => key_ready(c.provider),
        Provider::Openai | Provider::Gemini | Provider::Local if c.model.is_empty() => Err("모델을 골라 주세요".into()),
        Provider::Local => check_url(&c.url),   // 예전에 저장해 둔 주소도 다시 본다
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 길이를_넘긴_대화는_비운다() {
        let run = |start: usize, why: &str| { let mut h: Vec<i32> = (0..9).collect(); let said = drop_half(&mut h, start, why.into()); (h.len(), said) };
        assert_eq!(run(4, "오류 429: 한도"), (4, "오류 429: 한도".into()), "그냥 오류면 앞의 대화는 남긴다");
        for e in ["Claude API 오류: prompt is too long: 208310 tokens > 200000 maximum", "오류 400: This model's maximum context length is 128000 tokens.", "오류 400: Your input exceeds the context window of this model.",
            "오류 400: The input token count (1200000) exceeds the maximum number of tokens allowed (1048576).", "오류 400: the request exceeds the available context size", "오류 413: Request too large"] {
            assert!(matches!(run(4, e), (0, s) if s.contains("다시 말해 주세요")), "{e}");
            assert!(matches!(run(0, e), (0, s) if s.contains("나눠서")), "{e}");
        }
    }
}
