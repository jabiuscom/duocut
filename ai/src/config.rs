use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, net::{IpAddr, Ipv4Addr}, path::Path};

/// AI에게 맡기는 일.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Job { Chat, Image, Video, Voice, Sound, Music, Speech, Matte }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Provider { ClaudeCode, Codex, Anthropic, Openai, Gemini, Local, System, Elevenlabs }

impl Job {
    pub const ALL: [Job; 8] = [Job::Chat, Job::Image, Job::Video, Job::Voice, Job::Sound, Job::Music, Job::Speech, Job::Matte];
    pub fn label(self) -> &'static str { match self { Job::Chat => "말로 편집 시키기", Job::Image => "이미지 만들기", Job::Video => "영상 만들기", Job::Voice => "글을 목소리로", Job::Sound => "효과음 만들기", Job::Music => "배경 음악 만들기", Job::Speech => "말소리를 글자로", Job::Matte => "얼굴 배경 지우기" } }
    /// 고를 수 있는 것들. 새 AI를 붙이면 여기에 더한다.
    pub fn providers(self) -> &'static [Provider] {
        use Provider::*;
        match self { Job::Chat => &[ClaudeCode, Codex, Anthropic, Openai, Gemini, Local], Job::Image => &[Openai, Gemini], Job::Video => &[Gemini], Job::Voice => &[System, Gemini, Elevenlabs], Job::Sound | Job::Music => &[System, Elevenlabs], Job::Matte => &[System],
            // 윈도우에는 한국어를 받아쓰는 기본 기능이 없어 바깥 서비스만 고를 수 있다.
            Job::Speech => if cfg!(windows) { &[Elevenlabs] } else { &[System, Elevenlabs] } }
    }
}
impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Provider::ClaudeCode => "Claude Code", Provider::Codex => "Codex", Provider::Anthropic => "Claude API", Provider::Openai => "OpenAI API", Provider::Gemini => "Gemini API", Provider::Elevenlabs => "ElevenLabs",
            Provider::Local => "내 컴퓨터의 모델", Provider::System => if cfg!(windows) { "윈도우 기본 기능" } else { "맥 기본 기능" },
        }
    }
    /// 같은 회사라도 맡기는 일에 따라 보내는 것과 쓸 수 있는 곳이 다르다.
    pub fn hint(self, job: Job) -> &'static str {
        match (self, job) {
            (Provider::ClaudeCode, _) => "이 컴퓨터에 설치해 로그인해 둔 Claude Code를 그대로 부릅니다. API 키가 필요 없습니다.",
            (Provider::Codex, _) => "이 컴퓨터에 설치해 로그인해 둔 Codex를 그대로 부릅니다. API 키가 필요 없습니다.",
            (Provider::Anthropic | Provider::Openai, _) => "API 키가 필요하고, 쓴 만큼 돈이 듭니다.",
            (Provider::Gemini, _) => "API 키가 필요하고, 쓴 만큼 돈이 듭니다. 무료로 쓰면 보낸 내용을 구글 제품을 개선하는 데 쓰고 사람이 읽어 볼 수도 있으니, 얼굴이나 사적인 내용은 유료 키로 보내세요.",
            (Provider::Local, _) => "Ollama, LM Studio처럼 내 컴퓨터에서 도는 모델을 씁니다. 도구를 쓸 줄 아는 모델이어야 하고, 그 프로그램의 설정에서 문맥 길이(Context length)를 64,000 이상으로 올려 두어야 합니다.",
            (Provider::Elevenlabs, Job::Speech) => "말소리를 ElevenLabs로 보내 받아씁니다. API 키가 필요하고 크레딧을 쓰며, 수익이 나는 영상에는 유료 요금제가 필요합니다.",
            (Provider::Elevenlabs, _) => "API 키가 필요하고 크레딧을 씁니다. 무료 요금제는 출처를 밝혀야 하고, 수익이 나는 영상에는 유료 요금제가 필요합니다.",
            // 맥 사용권 계약 2.F: 시스템 목소리는 개인적·비상업적인 것에만 쓸 수 있고, 돈을 받지 않아도 공개해서 나누는 것은 안 된다.
            (Provider::System, Job::Voice) => if cfg!(windows) { "이 컴퓨터에서 바로 만듭니다. 마이크로소프트의 사용권에는 공개하는 영상에 써도 되는지가 적혀 있지 않으니, 확실히 하려면 직접 녹음하거나 다른 목소리를 쓰세요." }
                else { "이 컴퓨터에서 바로 만듭니다. 애플 약관상 개인적으로만 쓸 수 있어서, 유튜브처럼 공개하는 영상에는 수익이 없어도 쓸 수 없습니다." },
            (Provider::System, Job::Speech) => "이 컴퓨터 안에서 받아씁니다. 인터넷도 돈도 들지 않습니다.",
            (Provider::System, Job::Matte) => "이 컴퓨터 안에서 지웁니다. 인터넷도 돈도 들지 않습니다.",
            (Provider::System, _) => "이 앱이 바로 만듭니다. 인터넷도 돈도 들지 않습니다.",
        }
    }
    /// 이 컴퓨터에 설치해 두고 불러 쓰는 프로그램이면 그 이름
    pub fn program(self) -> Option<&'static str> { match self { Provider::ClaudeCode => Some("claude"), Provider::Codex => Some("codex"), _ => None } }
    pub fn needs_key(self) -> bool { matches!(self, Provider::Anthropic | Provider::Openai | Provider::Gemini | Provider::Elevenlabs) }
    pub fn id(self) -> &'static str { match self { Provider::ClaudeCode => "claudeCode", Provider::Codex => "codex", Provider::Anthropic => "anthropic", Provider::Openai => "openai", Provider::Gemini => "gemini", Provider::Local => "local", Provider::System => "system", Provider::Elevenlabs => "elevenlabs" } }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub provider: Provider,
    /// 비우면 그 AI의 기본 모델
    #[serde(default)] pub model: String,
    /// Local에서만 쓰는 주소
    #[serde(default)] pub url: String,
}
impl Choice {
    pub fn new(provider: Provider) -> Self {
        Choice { provider, model: match provider { Provider::ClaudeCode => "sonnet", Provider::Anthropic => "claude-opus-5-6", _ => "" }.into(),
            url: if provider == Provider::Local { "http://localhost:11434/v1".into() } else { String::new() } }
    }
}

/// "내 컴퓨터의 모델" 주소로 써도 되는지. 바깥으로 http를 쓰면 편집 내용과 장면 그림을 길목에서 누구나 볼 수 있다.
/// 그래서 http는 이 컴퓨터와 집·회사 안 네트워크까지만 받고, 나머지는 https만 받는다.
pub fn check_url(url: &str) -> Result<(), String> {
    let u = reqwest::Url::parse(url.trim()).ok().filter(|u| matches!(u.scheme(), "http" | "https")).ok_or("주소는 http:// 나 https:// 로 시작해야 합니다")?;
    let v4 = |a: Ipv4Addr| a.is_loopback() || a.is_private() || a.is_link_local();
    let host = u.host_str().unwrap_or("").trim_matches(['[', ']']).trim_end_matches('.');
    let near = match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(a)) => v4(a),
        Ok(IpAddr::V6(a)) => a.is_loopback() || a.is_unique_local() || a.to_ipv4_mapped().is_some_and(v4),
        Err(_) => !host.contains('.') || host.ends_with(".local"),   // 점이 없는 이름(localhost, 컴퓨터 이름)은 안쪽에서만 통한다
    };
    if near || u.scheme() == "https" { Ok(()) } else { Err("http 주소는 이 컴퓨터나 같은 집·회사 안의 컴퓨터에만 쓸 수 있습니다. 바깥 주소는 https:// 로 적어 주세요.".into()) }
}

/// 일마다 고른 AI와, AI마다 마지막에 쓰던 설정. 열쇠는 여기에 넣지 않는다(vault).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config { chosen: BTreeMap<Job, Provider>, saved: BTreeMap<Provider, Choice> }

impl Config {
    pub fn load(path: &Path) -> Self { std::fs::read(path).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default() }
    pub fn get(&self, job: Job) -> Choice {
        let p = self.chosen.get(&job).copied().filter(|p| job.providers().contains(p)).unwrap_or(job.providers()[0]);
        self.saved.get(&p).cloned().unwrap_or_else(|| Choice::new(p))
    }
    /// 대화 AI를 고른 적이 없고 Claude Code는 없는데 Codex는 깔려 있으면, Codex를 고른 것으로 한다.
    pub fn settle(&mut self, has: impl Fn(&str) -> bool) { if !self.chosen.contains_key(&Job::Chat) && !has("claude") && has("codex") { self.chosen.insert(Job::Chat, Provider::Codex); } }
    pub fn choose(&mut self, job: Job, p: Provider) -> Result<(), String> {
        if !job.providers().contains(&p) { return Err(format!("{}은(는) 이 일에 쓸 수 없습니다", p.label())); }
        self.chosen.insert(job, p);
        Ok(())
    }
    pub fn edit(&mut self, c: Choice) -> Result<(), String> {
        if c.provider == Provider::Local { check_url(&c.url)?; }
        self.saved.insert(c.provider, c);
        Ok(())
    }
    /// 설정 화면에 보여 줄 내용. 열쇠 값은 넣지 않고 있는지만 알린다.
    pub fn view(&self) -> Value {
        json!(Job::ALL.iter().map(|&j| {
            let now = self.get(j);
            let ready = if j == Job::Chat { crate::ready(&now).err() } else if j == Job::Matte && cfg!(windows) { Some("윈도우에서는 아직 쓸 수 없습니다".to_string()) } else { crate::key_ready(now.provider).err() };
            json!({ "job": j, "label": j.label(), "choice": now, "ready": ready,
                "options": j.providers().iter().map(|&p| json!({ "id": p, "label": p.label(), "hint": p.hint(j), "needsKey": p.needs_key(), "hasKey": p.needs_key() && crate::vault::has(p), "found": p.program().map(|n| crate::cli::find(n).is_some()) })).collect::<Vec<_>>() })
        }).collect::<Vec<_>>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 바깥_주소는_https만_받는다() {
        for ok in ["http://localhost:11434/v1", "http://LOCALHOST:1234", "http://localhost./v1", "http://127.0.0.1:1234/v1", "http://127.1:1234", "http://[::1]:11434/v1", "http://[::ffff:192.168.0.2]/v1", "http://10.1.2.3", "http://172.16.0.1", "http://172.31.255.9:8000/v1", "http://192.168.0.7:1234/v1",
            "http://169.254.10.1", "http://[fd12:3456::7]:80", "http://my-nas:11434/v1", "http://studio.local:1234/v1", " http://localhost:11434/v1 ", "https://example.com/v1", "https://8.8.8.8/v1"] { assert_eq!(check_url(ok), Ok(()), "{ok}"); }
        for no in ["http://example.com/v1", "http://8.8.8.8", "http://172.32.0.1", "http://172.15.0.1", "http://192.169.0.1", "http://11.0.0.1", "http://169.253.1.1", "http://0.0.0.0:11434", "http://[2001:db8::1]/v1", "http://[::ffff:8.8.8.8]/v1", "http://134744072/", "http://localhost.example.com", "http://127.0.0.1.example.com",
            "http://localhost@example.com/v1", "http://example.com#.local", "http://example.com/?a=.local", "http://notlocal.localx"] { assert!(check_url(no).unwrap_err().contains("https://"), "{no}"); }
        for no in ["", "localhost:11434", "192.168.0.7:1234/v1", "ftp://localhost", "file:///etc/hosts", "http://", "아무 글"] { assert!(check_url(no).unwrap_err().starts_with("주소는"), "{no}"); }
        let mut c = Config::default();
        assert!(c.edit(Choice { provider: Provider::Local, model: "m".into(), url: "http://example.com/v1".into() }).is_err());
        assert_eq!(c.edit(Choice { provider: Provider::Local, model: "m".into(), url: "http://192.168.0.7:1234/v1".into() }), Ok(()));
        assert_eq!(c.edit(Choice::new(Provider::Openai)), Ok(()), "주소를 적지 않는 AI는 보지 않는다");
        assert!(crate::ready(&Choice { provider: Provider::Local, model: "m".into(), url: "http://example.com/v1".into() }).is_err(), "예전에 저장해 둔 바깥 주소");
    }

    #[test]
    fn 고르지_않았으면_깔려_있는_것으로_시작한다() {
        for (has, chosen, want) in [(vec!["codex"], None, Provider::Codex), (vec!["claude", "codex"], None, Provider::ClaudeCode), (vec![], None, Provider::ClaudeCode), (vec!["codex"], Some(Provider::Gemini), Provider::Gemini)] {
            let mut c = Config::default();
            if let Some(p) = chosen { c.choose(Job::Chat, p).unwrap(); }
            c.settle(|n| has.contains(&n));
            assert_eq!(c.get(Job::Chat).provider, want, "{has:?} {chosen:?}");
        }
    }

    #[test]
    fn 안내는_맡기는_일마다_다르다() {
        let voice = Provider::System.hint(Job::Voice);
        assert!(if cfg!(windows) { voice.contains("마이크로소프트") } else { voice.contains("공개하는 영상에는 수익이 없어도") } && !voice.contains("인터넷도 돈도"), "{voice}");
        for j in [Job::Sound, Job::Music, Job::Speech, Job::Matte] { assert!(Provider::System.hint(j).contains("인터넷도 돈도 들지 않습니다"), "{j:?}"); }
        for j in [Job::Voice, Job::Sound, Job::Music, Job::Speech] { assert!(Provider::Elevenlabs.hint(j).contains("유료 요금제"), "{j:?}"); }
        assert!(Provider::Elevenlabs.hint(Job::Speech).contains("말소리를 ElevenLabs로 보내"));
        for j in [Job::Chat, Job::Image, Job::Video] { assert!(Provider::Gemini.hint(j).contains("구글 제품"), "{j:?}"); }
        for j in Job::ALL { for p in j.providers() { assert!(p.hint(j).matches("니다.").count() + p.hint(j).matches("세요.").count() <= 2, "한두 문장이어야 한다: {}", p.hint(j)); } }
        let v = Config::default().view();
        assert_eq!(v[3]["options"][0]["hint"], json!(voice), "설정 화면에도 그 일의 안내가 나간다");
    }
}
