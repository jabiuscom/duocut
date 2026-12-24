//! API 키 보관. 맥은 키체인, 윈도우는 자격 증명 관리자에 둔다. 파일이나 기록에는 남기지 않는다.
use crate::{config::Provider, Res};
use std::{collections::BTreeMap, sync::Mutex};

// 보관함 안의 자리 이름. 바꾸면 사용자가 넣어 둔 열쇠를 찾지 못한다.
const KEYS: &str = "local.duocut.rust.keys";
/// 바깥 도구(MCP)의 열쇠
const LINKS: &str = "local.duocut.rust.mcp";
/// 메신저 봇의 열쇠
const TOKENS: &str = "local.duocut.rust.messenger";
/// 유튜브 계정의 열쇠
const TUBE: &str = "local.duocut.rust.youtube";
/// 인스타그램(메타)의 열쇠
const INSTA: &str = "local.duocut.rust.instagram";

/// (자리, 이름)마다 읽은 값. 켜져 있는 동안만 기억한다. 설정 화면을 그리거나 일을 시킬 때마다 키체인을 열지 않게.
static SEEN: Mutex<BTreeMap<(&str, String), Slot>> = Mutex::new(BTreeMap::new());
/// 없으면 Ok(None), 있는지 알 수 없으면(맥이 물을 때 거부했거나 보관함이 잠겨 있다) Err. 켜져 있는 동안 다시 묻지 않게 그것도 기억한다.
type Slot = Result<Option<String>, ()>;
const SHUT: &str = "키 보관함이 열리지 않았습니다(거부했거나 잠겨 있습니다). 앱을 껐다 켠 뒤 허용을 눌러 주세요.";
/// 개발·시험용: DUOCUT_KEYS=memory로 켜면 진짜 보관함은 열지 않고 위의 기억에만 둔다(끄면 사라진다). 내 열쇠를 건드리지 않고 시험하려고.
fn memory() -> bool { cfg!(test) || std::env::var_os("DUOCUT_KEYS").is_some_and(|v| v == "memory") }

fn entry(place: &str, id: &str) -> Res<keyring::Entry> { keyring::Entry::new(place, id).map_err(|e| format!("키 보관함을 열지 못했습니다: {e}")) }
fn look(place: &'static str, id: &str) -> Slot {
    SEEN.lock().unwrap().entry((place, id.into())).or_insert_with(|| if memory() { Ok(None) } else {
        match entry(place, id).map_err(|_| ())?.get_password() { Ok(k) => Ok(Some(k).filter(|k| !k.is_empty())), Err(keyring::Error::NoEntry) => Ok(None), Err(_) => Err(()) }
    }).clone()
}
fn read(place: &'static str, id: &str) -> Option<String> { look(place, id).ok().flatten() }
fn need(place: &'static str, id: &str, none: String) -> Res<String> { look(place, id).map_err(|_| SHUT)?.ok_or(none) }
fn write(place: &'static str, id: &str, value: &str) -> Res<()> {
    let v = value.trim();
    if !memory() {
        let e = entry(place, id)?;
        if !v.is_empty() { e.set_password(v).map_err(|e| format!("키를 저장하지 못했습니다: {e}"))?; }
        // 원래 없던 것을 지우는 것은 괜찮다. 그 밖에 지우지 못했으면 알린다. 화면에서만 사라지고 열쇠는 남아 있으면 안 된다.
        else if let Err(e) = e.delete_credential() { if !matches!(e, keyring::Error::NoEntry) { return Err(format!("키를 지우지 못했습니다: {e}")); } }
    }
    SEEN.lock().unwrap().insert((place, id.into()), Ok(Some(v.to_string()).filter(|v| !v.is_empty())));
    Ok(())
}

// set으로 시작하는 것에 빈 글자를 주면 지운다.
pub fn has(p: Provider) -> bool { read(KEYS, p.id()).is_some() }
pub(crate) fn key(p: Provider) -> Res<String> { need(KEYS, p.id(), format!("{}의 키를 넣어 주세요", p.label())) }
pub fn set(p: Provider, value: &str) -> Res<()> { if p.needs_key() { write(KEYS, p.id(), value) } else { Err("키가 필요 없는 AI입니다".into()) } }

pub fn link(id: &str) -> Option<String> { read(LINKS, id) }
pub fn set_link(id: &str, v: &str) -> Res<()> { write(LINKS, id, v) }

/// 메신저 봇의 열쇠. kind: "telegram" | "discord"
pub fn token(kind: &str) -> Res<String> { need(TOKENS, kind, "저장된 토큰이 없습니다. 다시 넣어 주세요".into()) }
pub fn set_token(kind: &str, value: &str) -> Res<()> { write(TOKENS, kind, value) }

/// 유튜브의 열쇠. id: "secret"(구글 클라이언트의 것) | "refresh"(계정의 것)
pub fn tube(id: &str) -> Res<String> { need(TUBE, id, "유튜브 계정을 연결해 주세요".into()) }
pub fn set_tube(id: &str, value: &str) -> Res<()> { write(TUBE, id, value) }
/// 인스타그램의 열쇠. id: "secret"(메타 앱의 것) | "page"(페이지의 것)
pub fn insta(id: &str) -> Res<String> { need(INSTA, id, "인스타그램 계정을 연결해 주세요".into()) }
pub fn set_insta(id: &str, value: &str) -> Res<()> { write(INSTA, id, value) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 열쇠를_넣고_꺼내고_지운다() {
        assert!(memory(), "시험은 진짜 보관함을 열면 안 된다");
        assert_eq!([KEYS, LINKS, TOKENS, TUBE, INSTA], ["local.duocut.rust.keys", "local.duocut.rust.mcp", "local.duocut.rust.messenger", "local.duocut.rust.youtube", "local.duocut.rust.instagram"], "바꾸면 넣어 둔 열쇠를 잃는다");
        assert!(!has(Provider::Elevenlabs) && key(Provider::Elevenlabs).unwrap_err().contains("ElevenLabs"));
        set(Provider::Elevenlabs, " k1 \n").unwrap();
        assert_eq!(key(Provider::Elevenlabs).as_deref(), Ok("k1"));
        set(Provider::Elevenlabs, "").unwrap();
        assert!(!has(Provider::Elevenlabs));
        assert!(set(Provider::Codex, "k").is_err() && !has(Provider::Codex));
        // 이름이 같아도 자리가 다르면 섞이지 않는다.
        set_link("telegram", "L").unwrap();
        assert_eq!((token("telegram").ok(), link("telegram")), (None, Some("L".into())));
        set_token("telegram", "T").unwrap(); set_token("discord", "D").unwrap(); set_link("telegram", " ").unwrap();
        assert_eq!((token("telegram"), token("discord"), link("telegram")), (Ok("T".into()), Ok("D".into()), None));
        set_token("telegram", "").unwrap();
        assert_eq!((token("telegram").ok(), token("discord").ok()), (None, Some("D".into())));
        // 거부한 것을 없는 것이라고 하면, 이미 넣어 둔 열쇠를 또 넣으라고 하게 된다.
        SEEN.lock().unwrap().insert((KEYS, Provider::Openai.id().into()), Err(()));
        assert!(!has(Provider::Openai) && key(Provider::Openai).unwrap_err().contains("허용을 눌러"));
        assert!(crate::key_ready(Provider::Openai).unwrap_err().contains("허용을 눌러"));
        SEEN.lock().unwrap().remove(&(KEYS, Provider::Openai.id().into()));
    }
}
