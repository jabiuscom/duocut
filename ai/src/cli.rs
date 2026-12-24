//! 이 컴퓨터에 로그인되어 있는 AI 프로그램(Claude Code, Codex)을 뒤에서 한 번씩 실행한다.
//! 명령줄은 이 컴퓨터의 다른 프로그램도 볼 수 있다(ps). 그래서 열쇠는 환경 변수로만, 연결 설정은 나만 읽는 파일로 넘긴다.
use crate::{Ask, Choice, Res, Session, TOO_LONG, TURNS};
use serde_json::{json, Map, Value};
use std::{hash::{BuildHasher, Hasher, RandomState}, io::Write, path::{Path, PathBuf}, process::Stdio, sync::Once, time::Duration};
use tokio::{io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader}, process::Command, time::timeout};

/// 앱을 아이콘으로 켜면 PATH가 짧아서, 흔히 설치되는 곳도 함께 찾는다.
fn dirs() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    #[cfg(not(windows))] {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        out.extend([home.join(".local/bin"), "/opt/homebrew/bin".into(), "/usr/local/bin".into(), home.join(".claude/local"), home.join(".volta/bin")]);
        // fnm·nvm으로 깐 node 프로그램
        for base in [home.join(".local/share/fnm/node-versions"), home.join("Library/Application Support/fnm/node-versions"), home.join(".nvm/versions/node")] {
            let mut v: Vec<PathBuf> = std::fs::read_dir(base).into_iter().flatten().flatten().map(|d| d.path()).collect();
            v.sort(); v.reverse();
            out.extend(v.into_iter().flat_map(|d| [d.join("installation/bin"), d.join("bin")]));
        }
    }
    #[cfg(windows)] {
        // 스토어에서 받은 Claude 앱도 claude.exe라는 이름의 껍데기를 여기에 둔다. 우리가 부를 것은 그것이 아니다.
        out.retain(|d| !d.to_string_lossy().to_lowercase().ends_with("microsoft\\windowsapps"));
        for (at, subs) in [("USERPROFILE", &[".local\\bin", "scoop\\shims"][..]), ("APPDATA", &["npm"]), ("LOCALAPPDATA", &["Programs\\OpenAI\\Codex\\bin", "Microsoft\\WinGet\\Links", "Volta\\bin"]), ("ProgramFiles", &["nodejs"])] {
            if let Some(h) = std::env::var_os(at) { out.extend(subs.iter().map(|s| Path::new(&h).join(s))); }
        }
    }
    out
}
pub fn find(name: &str) -> Option<PathBuf> {
    let names = if cfg!(windows) { vec![format!("{name}.exe"), format!("{name}.cmd")] } else { vec![name.to_string()] };
    dirs().into_iter().flat_map(|d| names.iter().map(move |n| d.join(n)).collect::<Vec<_>>()).find(|p| p.is_file())
}

fn installed(name: &str) -> Res<PathBuf> { find(name).ok_or(format!("{name}을(를) 찾지 못했습니다. 방금 설치했다면 DuoCut을 껐다 켜 주세요.")) }

/// 이 프로그램에 로그인되어 있는지. 프로그램에게 물어보기만 하고(사용량이 들지 않는다), 10초 안에 모르면 None.
pub async fn signed(p: crate::Provider) -> Option<bool> {
    let name = p.program()?;
    // Claude Code의 설정에 적힌 값(키가 들어 있을 수 있다)은 Claude Code에만 준다.
    let (ask, user) = if name == "codex" { (["login", "status"], Value::Null) } else { (["auth", "status"], settings()) };
    signed_at(&find(name)?, &ask, &user, Duration::from_secs(10)).await
}
async fn signed_at(bin: &Path, ask: &[&str], user: &Value, wait: Duration) -> Option<bool> {
    let mut cmd = command(bin, &std::env::temp_dir());
    // 설정 파일에 적어 둔 다른 로그인(회사의 클라우드 등)은 이 물음에 답이 나오지 않는다. 모르는 것으로 친다.
    if LOGIN.iter().any(|k| user[k].is_string()) { return None; }
    cmd.args(ask).envs(user["env"].as_object().into_iter().flatten().filter(|(k, _)| !k.eq_ignore_ascii_case("PATH")).filter_map(|(k, v)| Some((k, v.as_str()?)))).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = cmd.spawn().ok()?;
    let mut tree = crate::tree::Guard::new(child.id());
    let r = timeout(wait, child.wait()).await.ok()?.ok()?;
    tree.done();
    // 0은 로그인됨, 1은 아님. 그 밖의 것(그 명령을 모르는 옛 판)은 모르는 것으로 친다.
    match r.code() { Some(0) => Some(true), Some(1) => Some(false), _ => None }
}
/// 사용자의 Claude Code 설정에서 로그인에 쓰는 것들(https://code.claude.com/docs/en/settings)
const LOGIN: [&str; 5] = ["apiKeyHelper", "awsAuthRefresh", "awsCredentialExport", "gcpAuthRefresh", "customHeadersHelper"];

/// 앱의 도구(MCP)에 붙을 열쇠를 담는 환경 변수. 명령줄과 설정 파일에는 이 이름만 적는다.
const KEY: &str = "DUOCUT_MCP_KEY";
const NO_APP: &str = "AI가 앱의 도구에 연결하지 못했습니다. 앱을 껐다 켠 뒤 다시 해 주세요.";
/// 일을 하다가 멈췄을 때 덧붙이는 말. 대화는 남겨 두어서 정말로 이어서 할 수 있다.
const LEFT: &str = " 여기까지 한 일은 남아 있습니다. “계속해 줘”라고 하면 이어서 합니다.";

/// 이 사용자만 읽을 수 있는, 잠깐 쓰는 설정 파일. 일이 끝나거나 취소되면 지운다.
struct Private(PathBuf);
const MARK: &str = "run-";
impl Private {
    fn new(dir: &Path, what: &Value) -> Res<Private> {
        static SWEPT: Once = Once::new();
        SWEPT.call_once(|| sweep(dir));
        let bad = |e: std::io::Error| format!("AI에게 넘길 설정 파일을 만들지 못했습니다: {e}");
        let p = dir.join(format!("{MARK}{:016x}.json", RandomState::new().build_hasher().finish()));
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)] std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);   // 윈도우에서는 앱의 저장 폴더를 원래 그 사용자만 본다
        let mut f = o.open(&p).map_err(bad)?;
        let p = Private(p);
        f.write_all(what.to_string().as_bytes()).map_err(bad)?;
        Ok(p)
    }
    fn path(&self) -> String { self.0.to_string_lossy().into_owned() }
}
impl Drop for Private { fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); } }
/// 앱이 갑자기 꺼져서 지우지 못한 설정 파일을 치운다. 켜고 나서 처음 한 번만 한다(그 뒤에는 쓰고 있는 것이 있을 수 있다).
fn sweep(dir: &Path) {
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|f| f.file_name().to_string_lossy().starts_with(MARK)) { let _ = std::fs::remove_file(f.path()); }
}

/// 사용자의 Claude Code 설정 파일. 여기서 로그인에 쓰는 것만 꺼내 쓴다(login).
fn settings() -> Value {
    let dir = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?).join(".claude")));
    // 윈도우에서 만든 파일은 맨 앞에 표시(BOM)가 붙어 있기도 하다. claude는 그것도 읽는다.
    dir.and_then(|d| std::fs::read(d.join("settings.json")).ok()).and_then(|d| serde_json::from_slice(d.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&d)).ok()).unwrap_or_default()
}
/// 사용자의 설정은 통째로 읽지 않게 한다(--setting-sources ""). 허용 규칙·훅·플러그인까지 따라와서, 앱이 묻지 않은 일이 벌어진다.
/// 그러면 설정 파일에 적어 둔 로그인 방법(환경 변수, 열쇠를 가져오는 명령)도 함께 빠지므로, 그것만 골라서 따로 넘긴다.
/// 돌려준 파일은 프로그램이 도는 동안 남아 있어야 한다.
fn login(cmd: &mut Command, user: &Value, dir: &Path) -> Res<Option<Private>> {
    cmd.envs(user["env"].as_object().into_iter().flatten().filter(|(k, _)| !k.eq_ignore_ascii_case("PATH")).filter_map(|(k, v)| Some((k, v.as_str()?))));
    let how: Map<String, Value> = LOGIN.into_iter().filter(|k| user[k].is_string()).map(|k| (k.into(), user[k].clone())).collect();
    if how.is_empty() { return Ok(None); }
    let f = Private::new(dir, &Value::Object(how))?;
    cmd.args(["--settings", &f.path()]);
    Ok(Some(f))
}

/// 두 프로그램에 공통인 실행 준비. 지금의 환경 변수는 그대로 물려준다. 사용자의 로그인이 거기에 걸려 있을 수 있다.
fn command(bin: &Path, dir: &Path) -> Command {
    let mut path = dirs();
    if let Some(d) = bin.parent() { path.insert(0, d.into()); }   // node로 도는 프로그램은 옆의 node가 필요하다
    let mut cmd = Command::new(bin);
    cmd.current_dir(dir).env("PATH", std::env::join_paths(path).unwrap_or_default()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)] cmd.creation_flags(0x0800_0000);   // 검은 창이 뜨지 않게
    #[cfg(unix)] cmd.process_group(0);   // 멈출 때 딸린 것까지 한꺼번에 (tree.rs)
    cmd
}

/// 회사 프록시를 거치는 컴퓨터에서도 앱의 도구(이 컴퓨터 안)에는 곧장 붙게 한다. 그러지 않으면 붙지도 못하고, 앱의 열쇠가 프록시로 나간다.
fn direct(cmd: &mut Command) {
    let now = |k: &str| cmd.as_std().get_envs().find(|e| e.0 == k).map_or_else(|| std::env::var_os(k), |e| e.1.map(Into::into));
    let mut list: Vec<String> = ["no_proxy", "NO_PROXY"].iter().filter_map(|k| now(k)).map(|v| v.to_string_lossy().trim().to_string()).filter(|v| !v.is_empty()).collect();
    if list.iter().any(|v| v == "*") { return; }   // 프록시를 아예 쓰지 않는다
    list.push("127.0.0.1,localhost".into());
    cmd.env("no_proxy", list.join(",")).env("NO_PROXY", list.join(","));
}

/// 한 줄을 읽어 buf에 담는다. 더 없으면 false. 그림이 실린 줄은 수십 MB일 수 있어서, 너무 긴 줄은 담지 않고 넘긴다(우리가 볼 줄은 짧다).
async fn line(r: &mut (impl AsyncBufRead + Unpin), buf: &mut Vec<u8>) -> bool {
    buf.clear();
    let mut long = false;
    loop {
        let part = match r.fill_buf().await { Ok(p) if !p.is_empty() => p, _ => return long || !buf.is_empty() };
        let (n, end) = part.iter().position(|b| *b == b'\n').map_or((part.len(), false), |i| (i + 1, true));
        long |= buf.len() + n > 4 << 20;
        if long { buf.clear(); } else { buf.extend_from_slice(&part[..n]); }
        r.consume(n);
        if end { return true; }
    }
}
/// 오류 칸을 비우면서 끝부분만 남긴다. 비우지 않으면 칸이 가득 차서 프로그램이 멈춘다.
async fn drain(r: &mut (impl AsyncRead + Unpin), said: &mut Vec<u8>) {
    let mut b = [0u8; 4096];
    while let Ok(n @ 1..) = r.read(&mut b).await {
        said.extend_from_slice(&b[..n]);
        if said.len() > 32768 { said.drain(..said.len() - 16384); }
    }
}
/// 할 말을 다 하고도 끝나지 않는 프로그램을 기다려 주는 시간. 그 뒤에는 멈춘다. 답을 받아 놓고 "일하는 중"에 머물지 않게.
const GRACE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 30 });
/// 한 줄에 하나씩 나오는 JSON을 읽어 넘긴다. each가 false를 주면 거기서 멈춘다. 취소되면 프로그램도 함께 끝난다.
/// 프로그램이 오류 칸에 남긴 글의 끝부분을 돌려준다.
async fn run(mut cmd: Command, name: &str, input: &str, mut each: impl FnMut(&Value) -> bool) -> Res<String> {
    direct(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| format!("{name}을(를) 시작하지 못했습니다: {e}"))?;
    let mut tree = crate::tree::Guard::new(child.id());
    let (mut stdin, mut out, mut err) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()), child.stderr.take().unwrap());
    let (mut buf, mut said) = (vec![], vec![]);
    // 세 칸을 한꺼번에 다룬다. 차례로 하면 프로그램과 앱이 서로 다른 칸을 기다리며 함께 멈출 수 있다.
    let ended = tokio::select! {
        r = async {
            let mut wait = Duration::MAX;
            while let Ok(more) = timeout(wait, line(&mut out, &mut buf)).await {
                if !more { return true; }
                let Ok(v) = serde_json::from_slice::<Value>(&buf) else { continue };
                if !each(&v) { return false; }
                if matches!(v["type"].as_str(), Some("result" | "turn.completed" | "turn.failed")) { wait = GRACE; }   // 마지막 말
            }
            false
        } => r,
        r = async { let _ = stdin.write_all(input.as_bytes()).await; drop(stdin); std::future::pending().await } => r,
        r = async { drain(&mut err, &mut said).await; std::future::pending().await } => r,
    };
    if ended {
        if timeout(GRACE, child.wait()).await.is_ok() { tree.done(); }
        // 오류 칸은 딸린 프로그램이 쥐고 있을 수 있어 끝까지 기다리지 않는다.
        let _ = timeout(Duration::from_millis(500), drain(&mut err, &mut said)).await;
    }
    Ok(String::from_utf8_lossy(&said).trim().to_string())
}

/// 글에 섞인 열쇠를 가린다: 우리가 아는 열쇠와, 열쇠처럼 생긴 것(글자와 숫자가 섞인 긴 덩어리).
fn mask(text: &str, q: &Ask) -> String {
    let mut t = text.to_string();
    for k in q.links.env.iter().map(|e| e.1.as_str()).chain([q.mcp_key]).filter(|k| k.len() > 5) { t = t.replace(k, "…"); }
    hide(&t)
}
/// 열쇠처럼 생긴 것(글자와 숫자가 섞인 긴 덩어리)을 가린다.
pub fn hide(t: &str) -> String {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    t.split_inclusive(|c| !part(c)).map(|w| {
        let body = w.trim_end_matches(|c| !part(c));
        if body.len() >= 24 && body.contains(|c: char| c.is_ascii_digit()) && body.contains(|c: char| c.is_ascii_alphabetic()) { format!("…{}", &w[body.len()..]) } else { w.into() }
    }).collect()
}
/// 바로 다시 해도 소용없는 흔한 까닭(인터넷, 서버, 한도, 로그인)이면 무엇을 하면 되는지 우리말로 알려 준다.
fn advice(name: &str, why: &str) -> Option<String> {
    let low = why.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
    let (label, how) = if name == "codex" { ("Codex", "codex login을") } else { ("Claude Code", "claude auth login을") };
    if has(&["unable to connect", "connection error", "connection failed", "error sending request", "check your internet", "check your connection", "connection refused", "connection dropped"]) { Some("인터넷에 연결하지 못했습니다.".into()) }
    // 서버가 붐빌 때의 글에도 "(not your usage limit)"이라는 말이 들어 있어서 한도보다 먼저 본다.
    else if has(&["not your usage limit", "at capacity", "capacity issue", "overloaded", "high demand", "high load", "server-side issue", "timed out", "no response from", "stream disconnected"]) { Some("지금 AI 서버가 붐비거나 문제가 있습니다. 잠시 뒤에 다시 해 주세요.".into()) }
    else if has(&["hit your ", "usage limit", "rate limit", " 429", "spend limit", "credit balance", "out of credits"]) { Some("사용량 한도에 닿았거나 남은 크레딧이 없습니다.".into()) }
    else if has(&["/login", "not logged in", "codex login", "sign in again", "unauthorized", "failed to authenticate", "authentication_error", "invalid api key", "invalid auth token"]) { Some(format!("{label}에 로그인되어 있지 않습니다. 터미널에서 {how} 실행하고, 열리는 브라우저에서 로그인해 주세요.")) }
    else { None }
}
/// 실패를 알리는 말. why: 프로그램이 답으로 알려 온 까닭. 아무 말도 없었으면 오류 칸에 남은 글(said)의 끝부분을 보여 준다.
fn explain(name: &str, why: &str, said: &str, q: &Ask) -> String {
    let silent = why.is_empty();
    let why: String = if silent { let t = mask(said, q); t.chars().skip(t.chars().count().saturating_sub(300)).collect() } else { mask(why, q).chars().take(300).collect() };
    match advice(name, &why).or_else(|| silent.then(|| format!("AI가 답 없이 끝났습니다. 터미널에서 {name}에 로그인되어 있는지 확인해 주세요."))) {
        Some(h) if why.is_empty() => h,
        Some(h) => format!("{h} ({why})"),
        None if why == TOO_LONG => why,
        None => format!("AI가 일을 마치지 못했습니다. ({why})"),
    }
}

pub async fn claude(c: &Choice, s: &mut Session, q: Ask<'_>) -> Res<String> { claude_at(&installed("claude")?, &settings(), c, s, q).await }
async fn claude_at(bin: &Path, user: &Value, c: &Choice, s: &mut Session, q: Ask<'_>) -> Res<String> {
    let mut servers: Map<String, Value> = q.links.servers.iter().cloned().collect();
    servers.insert("duocut".into(), json!({ "type": "http", "url": q.mcp_url, "headers": { "Authorization": format!("Bearer ${{{KEY}}}") } }));
    let config = Private::new(q.dir, &json!({ "mcpServers": servers }))?;
    let outside = q.links.connectors || !q.links.servers.is_empty();
    // 윈도우에서 npm으로 깐 claude는 claude.cmd(배치 파일)라서 줄이 바뀌는 글을 인자로 받지 못한다. 그래서 지시문은 파일로 넘긴다.
    let file = q.dir.join("system.txt");
    let system: [String; 2] = if cfg!(windows) && std::fs::write(&file, q.system).is_ok() { ["--system-prompt-file".into(), file.to_string_lossy().into_owned()] } else { ["--system-prompt".into(), q.system.into()] };
    let old = s.cli.clone();
    let mut resume = old.clone();
    loop {
        let mut cmd = command(bin, q.dir);
        // 사용자의 Claude Code 설정(허용 규칙, 플러그인)은 읽지 않는다. 바깥 도구는 모두 앱이 먼저 묻는다.
        cmd.args(["-p", "--mcp-config", &config.path(), "--setting-sources", "", "--allowedTools", "mcp__duocut", "--tools", "", &system[0], &system[1],
            "--max-turns", &TURNS.to_string(), "--output-format", "stream-json", "--verbose"]);
        if outside { cmd.args(["--permission-mode", "default", "--permission-prompt-tool", "mcp__duocut__approve_tool"]); }
        if !q.links.connectors { cmd.arg("--strict-mcp-config"); }
        else if !q.links.off.is_empty() { cmd.args(["--disallowedTools", &q.links.off.join(",")]); }
        if !c.model.is_empty() { cmd.args(["--model", &c.model]); }
        if let Some(r) = &resume { cmd.args(["--resume", r]); }
        let _login = login(&mut cmd, user, q.dir)?;
        cmd.envs(q.links.env.iter().map(|(k, v)| (k, v))).env(KEY, q.mcp_key)
            // 바깥 도구 프로그램에는 기본 환경 변수와 설정에 적은 것만 넘어가게 한다. 없으면 내 환경의 다른 열쇠까지 모두 넘어간다. 설정 파일의 ${이름}은 이래도 풀린다.
            .env("CLAUDE_CODE_MCP_ALLOWLIST_ENV", "1")
            .env("CLAUDE_CODE_DISABLE_ARTIFACT", "1")   // 웹에 페이지를 올리는 기본 도구. --strict-mcp-config로도 빠지지 않는다.
            .env("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1")   // 답한 뒤에 대화를 따로 정리해 적어 두고 다음에 읽는 기능. 사용량이 더 들고, 다른 영상의 이야기가 섞인다.
            .env("MCP_TOOL_TIMEOUT", "1800000").env("CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT", "1800000").env("CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS", "0");
        let (mut acted, mut lost, mut end) = (false, false, None);
        let cli = &mut s.cli;
        let said = run(cmd, "claude", &q.message(), |v| {
            if let Some(i) = v["session_id"].as_str() { *cli = Some(i.into()); }
            match v["type"].as_str() {
                // 목록에 아예 없을 때도 있다(회사가 MCP를 막아 둔 컴퓨터). 그대로 두면 도구 없이 답을 지어낸다.
                Some("system") if v["subtype"] == "init" => lost = v["mcp_servers"].as_array().is_some_and(|a| !a.iter().any(|m| m["name"] == "duocut" && m["status"] != "failed" && m["status"] != "needs-auth")),
                Some("assistant") => for b in v["message"]["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "tool_use") {
                    acted = true;
                    (q.on_step)(b["name"].as_str().unwrap_or("").trim_start_matches("mcp__duocut__"));
                },
                Some("result") => {
                    let kind = v["subtype"].as_str().unwrap_or("");
                    let text = v["result"].as_str().map(String::from).unwrap_or_else(|| v["errors"].as_array().into_iter().flatten().filter_map(|e| e.as_str()).collect::<Vec<_>>().join(" "));
                    end = Some(if kind == "error_max_turns" { Err(TOO_LONG.to_string()) } else if v["is_error"] == true || kind.starts_with("error") { Err(text) } else { Ok(text) });
                }
                _ => {}
            }
            !lost
        }).await?;
        let why = match end { Some(Ok(t)) => return Ok(t.trim().into()), Some(Err(e)) => e, None => String::new() };
        // 도구를 하나라도 썼으면 처음부터 다시 시키지 않는다. 같은 편집이 두 번 들어간다.
        if acted { return Err(explain("claude", &why, &said, &q) + LEFT); }
        if !lost && advice("claude", &why).is_none() && resume.take().is_some() { continue; }   // 이어 가던 대화가 없어졌으면 새로 한 번 더
        s.cli = old;
        return Err(if lost { NO_APP.into() } else { explain("claude", &why, &said, &q) });
    }
}

/// Codex에서 끄는 기능들. 그대로 두면 이 컴퓨터의 파일을 읽고, 명령을 돌리고, ChatGPT에 연결해 둔 앱까지 쓴다. AI는 앱의 도구만 쓰게 한다고 했으니 모두 끈다.
/// --disable은 모르는 이름이 하나만 있어도 시작을 거부하는데, 설정(-c)으로 끄면 알림만 남기고 돈다. 그래서 Codex 버전이 달라도 괜찮다.
const OFF: &[&str] = &["shell_tool", "unified_exec", "unified_exec_tty", "shell_snapshot", "view_image", "workspace_dependencies", "apps", "plugins", "remote_plugin", "plugin_sharing", "plugin_discovery_prefetch",
    "tool_suggest", "skill_search", "skill_mcp_dependency_install", "browser_use", "browser_use_external", "browser_use_full_cdp_access", "browser_annotation_api", "in_app_browser", "computer_use", "in_app_local_automation",
    "hooks", "image_generation", "multi_agent", "multi_agent_v2", "goals", "sleep_tool", "unbounded_connection_retries"];   // 맨 뒤: 인터넷이 끊기면 끝없이 기다리는 것
/// 한 번의 지시에서 Codex가 도구를 쓰는 횟수의 한도. Claude Code와 달리 앱이 직접 센다. 한 차례에 여러 개를 부르기도 해서 넉넉히 둔다.
const CALLS: usize = TURNS * 5;

pub async fn codex(c: &Choice, s: &mut Session, q: Ask<'_>) -> Res<String> { codex_at(&installed("codex")?, c, s, q).await }
async fn codex_at(bin: &Path, c: &Choice, s: &mut Session, q: Ask<'_>) -> Res<String> {
    let old = s.cli.clone();
    let (mut resume, mut full) = (old.clone(), true);
    loop {
        let mut cmd = command(bin, q.dir);
        // 사용자의 Codex 설정(다른 MCP 등)은 읽지 않고 로그인만 쓴다. 파일은 건드리지 못하게 읽기 전용으로 돌린다. 바깥 도구의 열쇠(links)는 쓸 일이 없으니 주지 않는다.
        cmd.args(["exec", "--json", "--skip-git-repo-check", "--ignore-user-config", "--ignore-rules", "-s", "read-only"]).env(KEY, q.mcp_key);
        let mut set: Vec<String> = OFF.iter().map(|f| format!("features.{f}=false")).collect();
        set.extend([("url", json!(q.mcp_url)), ("bearer_token_env_var", json!(KEY)), ("default_tools_approval_mode", json!("approve")), ("tool_timeout_sec", json!(1800))].map(|(k, v)| format!("mcp_servers.duocut.{k}={v}")));
        set.extend([format!("developer_instructions={}", json!(q.system)), "web_search=\"disabled\"".into()]);
        if full { set.extend(["mcp_servers.duocut.required=true",   // 앱의 도구에 붙지 못하면 도구 없이 답을 지어내지 않고 바로 끝낸다
            "mcp_servers.duocut.omit_tools_from=[\"deferred\"]",   // 앱의 도구를 처음부터 다 보여 준다. 없으면 요즘 모델에게는 이름도 알리지 않고 찾아 쓰라고만 한다
            "agents.enabled=false", "tools.experimental_request_user_input.enabled=false", "skills.include_instructions=false", "skills.bundled.enabled=false",   // 도우미 AI 띄우기, 되묻기, 딸려 오는 사용법
            "include_environment_context=false",   // 모델에게 폴더 경로(사용자 이름이 들어 있다)를 알리지 않는다
            "analytics.enabled=false"].map(String::from)); }   // 사용자의 설정을 읽지 않아서, 통계를 꺼 둔 사람의 뜻이 빠진다. 그래서 늘 끈다
        for x in &set { cmd.args(["-c", x]); }
        if !c.model.is_empty() { cmd.args(["-m", &c.model]); }
        if let Some(r) = &resume { cmd.args(["resume", r]); }
        cmd.arg("-");
        let (mut text, mut why, mut calls, mut done, mut strayed) = (String::new(), String::new(), 0, false, false);
        let cli = &mut s.cli;
        let said = run(cmd, "codex", &q.message(), |v| {
            let item = &v["item"];
            match v["type"].as_str() {
                Some("thread.started") => if let Some(i) = v["thread_id"].as_str() { *cli = Some(i.into()); },
                Some("item.started") if item["type"] == "mcp_tool_call" => { calls += 1; (q.on_step)(item["tool"].as_str().unwrap_or("")); }
                Some("item.started") if item["type"] == "command_execution" => strayed = true,
                Some("item.completed") if item["type"] == "agent_message" => text = item["text"].as_str().unwrap_or("").trim().to_string(),
                Some("turn.completed") => done = true,
                Some("turn.failed") => why = v["error"]["message"].as_str().unwrap_or("").to_string(),
                Some("error") => why = v["message"].as_str().unwrap_or("").to_string(),
                _ => {}
            }
            !strayed && calls <= CALLS
        }).await?;
        if done { return Ok(text); }
        // 끈 기능의 이름이 다른 버전이다. 약속대로 멈춘다.
        if strayed { s.cli = old; return Err("Codex가 앱의 도구 대신 이 컴퓨터의 명령을 쓰려고 해서 멈췄습니다. Codex를 새 버전으로 바꿔 주세요.".into()); }
        if calls > CALLS { why = TOO_LONG.into(); }
        if calls > 0 { return Err(explain("codex", &why, &said, &q) + LEFT); }   // 다시 시키지 않는 까닭은 claude와 같다
        if full && said.contains("Error loading config") { full = false; continue; }   // 예전 버전은 모르는 설정(agents.enabled)이 있으면 시작을 거부한다. 꼭 필요한 것만 남기고 다시 한다
        let lost = said.contains("MCP servers failed to initialize");
        if !lost && advice("codex", &why).is_none() && resume.take().is_some() { continue; }
        s.cli = old;
        return Err(if lost { NO_APP.into() } else { explain("codex", &why, &said, &q) });
    }
}

/// claude.ai에 연결해 둔 도구 이름들 (이름, 다시 로그인해야 하는지). 연결 목록만 받고 바로 멈춰서 사용량이 들지 않는다.
pub async fn connectors(dir: &Path) -> Res<Vec<(String, bool)>> { connectors_at(&find("claude").ok_or("Claude Code가 이 컴퓨터에 없습니다. Claude 앱과는 따로 설치해야 합니다")?, &settings(), dir).await }
async fn connectors_at(bin: &Path, user: &Value, dir: &Path) -> Res<Vec<(String, bool)>> {
    let mut cmd = command(bin, dir);
    cmd.args(["-p", "hi", "--tools", "", "--model", "haiku", "--setting-sources", "", "--output-format", "stream-json", "--verbose"]);
    let _login = login(&mut cmd, user, dir)?;
    cmd.env("MCP_CONNECTION_NONBLOCKING", "0").env("CLAUDE_CODE_MCP_ALLOWLIST_ENV", "1").stdin(Stdio::null()).stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("Claude를 실행하지 못했습니다: {e}"))?;
    let tree = crate::tree::Guard::new(child.id());
    let (mut out, mut buf) = (BufReader::new(child.stdout.take().unwrap()), vec![]);
    let found = timeout(Duration::from_secs(40), async {
        while line(&mut out, &mut buf).await {
            let Ok(v) = serde_json::from_slice::<Value>(&buf) else { continue };
            if v["subtype"] == "init" { return Some(v["mcp_servers"].as_array().into_iter().flatten().filter(|s| s["source"] == "claudeai").filter_map(|s| Some((s["name"].as_str()?.to_string(), s["status"] == "needs-auth"))).collect::<Vec<_>>()); }
        }
        None
    }).await.ok().flatten();
    drop(tree);   // 목록만 받으면 되니, 딸린 것까지 바로 멈춘다
    let _ = child.kill().await;
    found.ok_or("답이 없습니다. 터미널에서 claude에 로그인되어 있는지 확인해 주세요".into())
}

/// 진짜 claude·codex 대신, 받은 것을 적어 두고 정해 둔 말을 하는 가짜 프로그램으로 시험한다.
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::{Links, Provider, ToolDef, ToolOut, Tools};
    use std::{os::unix::fs::PermissionsExt, sync::{Arc, Mutex}};

    struct Nothing;
    impl Tools for Nothing {
        fn list(&self) -> Vec<ToolDef> { vec![] }
        fn call(&self, _: String, _: Value) -> std::pin::Pin<Box<dyn std::future::Future<Output = ToolOut> + Send + '_>> { Box::pin(async { ToolOut::default() }) }
    }
    /// 가짜 프로그램이 있는 폴더. 앱의 저장 폴더처럼 이름에 띄어쓰기가 있다.
    struct Room(PathBuf);
    impl Drop for Room { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
    impl Room {
        /// body에서 쓸 수 있는 것: $n(몇 번째 실행인지), hear(부탁을 읽어 적어 둔다). 환경 변수는 시험에 쓰는 것만 적는다(내 진짜 열쇠를 파일에 남기지 않게).
        fn new(body: &str) -> Room {
            let r = Room(std::env::temp_dir().join(format!("duocut 시험 {:016x}", RandomState::new().build_hasher().finish())));
            std::fs::create_dir_all(r.0.join("ai")).unwrap();
            std::fs::write(r.0.join("fake"), format!(r#"#!/bin/sh
d=$(dirname "$0"); n=$(($(cat "$d/n" 2>/dev/null || echo 0) + 1)); echo $n > "$d/n"
hear() {{ cat > "$d/in$n"; }}
printf '%s\n' "$@" > "$d/args$n"
env | grep -E '^(DUOCUT_MCP_[A-Z]*|OUT_[A-Z]*|FROM_[A-Z]*|CLAUDE_CODE_MCP_ALLOWLIST_ENV|CLAUDE_CODE_DISABLE_ARTIFACT|CLAUDE_CODE_DISABLE_AUTO_MEMORY)=' | sort > "$d/env$n"
prev=; for a in "$@"; do case "$prev" in --mcp-config|--settings) cp "$a" "$d/file$prev$n"; ls -l "$a" | cut -c1-10 > "$d/mode$prev$n";; esac; prev=$a; done
{body}
"#)).unwrap();
            std::fs::set_permissions(r.0.join("fake"), std::fs::Permissions::from_mode(0o755)).unwrap();
            r
        }
        fn bin(&self) -> PathBuf { self.0.join("fake") }
        fn dir(&self) -> PathBuf { self.0.join("ai") }
        async fn claude(&self, s: &mut Session, text: &str) -> Res<String> { claude_at(&self.bin(), &Value::Null, &Choice::new(Provider::ClaudeCode), s, ask(&self.dir(), text)).await }
        async fn codex(&self, s: &mut Session, text: &str) -> Res<String> { codex_at(&self.bin(), &Choice::new(Provider::Codex), s, ask(&self.dir(), text)).await }
        fn read(&self, name: &str) -> String { std::fs::read_to_string(self.0.join(name)).unwrap_or_default() }
        fn args(&self, n: usize) -> Vec<String> { self.read(&format!("args{n}")).lines().map(String::from).collect() }
        fn runs(&self) -> usize { self.read("n").trim().parse().unwrap_or(0) }
        /// 일이 끝난 뒤 저장 폴더에 남은 것
        fn left(&self) -> Vec<String> { std::fs::read_dir(self.dir()).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).collect() }
    }
    const SECRET: &str = "app-key-31415926535897932384";
    fn quiet(_: &str) {}
    fn ask<'a>(dir: &'a Path, text: &'a str) -> Ask<'a> {
        Ask { system: "첫 줄 \"지시\"\n둘째 줄", context: "[상황]", text, tools: Arc::new(Nothing), mcp_url: "http://127.0.0.1:47831/mcp", mcp_key: SECRET, dir, on_step: &quiet,
            links: Links { servers: vec![("video".into(), json!({ "type": "http", "url": "https://example.com/mcp?token=in-the-address", "headers": { "Authorization": "Bearer ${OUT_KEY}" } }))], env: vec![("OUT_KEY".into(), "outside-secret-1".into())], ..Default::default() } }
    }
    fn with(cli: &str) -> Session { Session { cli: Some(cli.into()), ..Default::default() } }
    const INIT: &str = r#"echo '{"type":"system","subtype":"init","session_id":"S1","mcp_servers":[{"name":"duocut","status":"connected"}]}'"#;
    const USED: &str = r#"echo '{"type":"assistant","session_id":"S1","message":{"content":[{"type":"text","text":"해 볼게요"},{"type":"tool_use","name":"mcp__duocut__cut_words","input":{}}]}}'"#;
    const GOOD: &str = r#"echo '{"type":"result","subtype":"success","is_error":false,"session_id":"S1","result":" 했습니다 "}'"#;

    #[tokio::test]
    async fn claude의_열쇠는_명령줄에_없고_설정은_나만_읽는_파일로_가고_끝나면_지운다() {
        let r = Room::new(&format!("hear; {INIT}; {USED}; {GOOD}"));
        std::fs::write(r.dir().join("system.txt"), "그대로").unwrap();
        let (dir, steps) = (r.dir(), Mutex::new(vec![]));
        let step = |n: &str| steps.lock().unwrap().push(n.to_string());
        let mut s = Session::default();
        let mut q = ask(&dir, "잘라 줘"); q.on_step = &step;
        assert_eq!(claude_at(&r.bin(), &Value::Null, &Choice::new(Provider::ClaudeCode), &mut s, q).await.as_deref(), Ok("했습니다"));
        assert_eq!((s.cli.as_deref(), steps.lock().unwrap().as_slice()), (Some("S1"), &["cut_words".to_string()][..]));
        let (args, config) = (r.read("args1"), r.read("file--mcp-config1"));
        for x in [SECRET, "outside-secret-1", "example.com", "in-the-address", "127.0.0.1"] { assert!(!args.contains(x), "명령줄에 {x}: {args}"); }
        assert!(!config.contains(SECRET) && !config.contains("outside-secret-1"), "{config}");
        let v: Value = serde_json::from_str(&config).unwrap();
        assert_eq!(v["mcpServers"]["duocut"], json!({ "type": "http", "url": "http://127.0.0.1:47831/mcp", "headers": { "Authorization": "Bearer ${DUOCUT_MCP_KEY}" } }));
        assert_eq!(v["mcpServers"]["video"]["headers"]["Authorization"], "Bearer ${OUT_KEY}");
        assert_eq!(r.read("mode--mcp-config1").trim(), "-rw-------");
        assert_eq!(r.read("env1").trim(), format!("CLAUDE_CODE_DISABLE_ARTIFACT=1\nCLAUDE_CODE_DISABLE_AUTO_MEMORY=1\nCLAUDE_CODE_MCP_ALLOWLIST_ENV=1\nDUOCUT_MCP_KEY={SECRET}\nOUT_KEY=outside-secret-1"));
        assert_eq!(r.left(), ["system.txt"], "설정 파일은 지우고 남의 파일은 두어야 한다");
        let a = r.args(1);
        let after = |k: &str| a.iter().position(|x| x == k).map(|i| a[i + 1].clone());
        assert_eq!((after("--max-turns"), after("--setting-sources"), after("--tools")), (Some("60".into()), Some("".into()), Some("".into())));
        assert!(a.contains(&"--strict-mcp-config".into()) && a.contains(&"--permission-prompt-tool".into()) && !a.contains(&"--settings".into()) && !a.contains(&"--resume".into()), "{a:?}");
        assert_eq!(r.read("in1"), "[상황]\n\n잘라 줘");
        // 다음 부탁은 같은 대화를 잇는다.
        r.claude(&mut s, "또").await.unwrap();
        assert!(r.args(2).windows(2).any(|w| w == ["--resume", "S1"]));
    }

    #[tokio::test]
    async fn claude_설정에서는_로그인_방법만_가져온다() {
        let r = Room::new(&format!("hear; {GOOD}"));
        let user = json!({ "apiKeyHelper": "print-my-key", "gcpAuthRefresh": "refresh", "env": { "FROM_USER": "1", "DUOCUT_MCP_KEY": "bad", "PATH": "/nowhere", "N": 3 }, "permissions": { "allow": ["Bash"] }, "hooks": { "Stop": [] }, "enabledPlugins": { "a": true }, "model": "opus" });
        claude_at(&r.bin(), &user, &Choice::new(Provider::ClaudeCode), &mut Session::default(), ask(&r.dir(), "")).await.unwrap();
        assert_eq!(serde_json::from_str::<Value>(&r.read("file--settings1")).unwrap(), json!({ "apiKeyHelper": "print-my-key", "gcpAuthRefresh": "refresh" }));
        assert_eq!(r.read("mode--settings1").trim(), "-rw-------");
        let env = r.read("env1");
        assert!(env.contains("FROM_USER=1") && env.contains(&format!("DUOCUT_MCP_KEY={SECRET}")), "{env}");
        assert!(r.left().is_empty() && !r.read("args1").contains("print-my-key"));
        // claude.ai 연결 목록을 찾을 때도 같은 로그인을 쓰고, 목록만 받으면 바로 멈춘다.
        let r = Room::new(r#"echo '{"type":"system","subtype":"init","mcp_servers":[{"name":"claude.ai Notion","status":"connected","source":"claudeai"},{"name":"claude.ai Gmail","status":"needs-auth","source":"claudeai"},{"name":"mine","status":"connected","source":"user"}]}'; exec sleep 300"#);
        assert_eq!(connectors_at(&r.bin(), &user, &r.dir()).await.unwrap(), [("claude.ai Notion".to_string(), false), ("claude.ai Gmail".to_string(), true)]);
        assert!(r.read("file--settings1").contains("print-my-key") && r.read("env1").contains("FROM_USER=1") && r.left().is_empty());
    }

    #[tokio::test]
    async fn codex에는_앱의_열쇠만_환경_변수로_주고_다른_기능은_모두_끈다() {
        let r = Room::new(r#"hear; echo '{"type":"thread.started","thread_id":"T1"}'; echo '{"type":"item.completed","item":{"type":"error","message":"unknown feature"}}'; echo '{"type":"item.started","item":{"type":"mcp_tool_call","server":"duocut","tool":"undo"}}'
            echo '{"type":"item.completed","item":{"type":"agent_message","text":"되돌렸습니다"}}'; echo '{"type":"turn.completed"}'"#);
        let mut s = with("T0");
        assert_eq!(r.codex(&mut s, "되돌려").await.as_deref(), Ok("되돌렸습니다"));
        assert_eq!(s.cli.as_deref(), Some("T1"));
        assert_eq!(r.read("env1").trim(), format!("DUOCUT_MCP_KEY={SECRET}"), "바깥 도구의 열쇠(OUT_KEY)는 codex에 주지 않는다");
        let a = r.args(1);
        assert!(!a.iter().any(|x| x.contains(SECRET) || x.contains("outside-secret") || x.contains("example.com")), "{a:?}");
        let on = |x: &str| a.windows(2).any(|w| w[0] == "-c" && w[1] == x);
        for f in OFF { assert!(on(&format!("features.{f}=false")), "{f}"); }
        for x in ["mcp_servers.duocut.bearer_token_env_var=\"DUOCUT_MCP_KEY\"", "mcp_servers.duocut.url=\"http://127.0.0.1:47831/mcp\"", "mcp_servers.duocut.required=true", "mcp_servers.duocut.omit_tools_from=[\"deferred\"]", "web_search=\"disabled\"", "agents.enabled=false", "developer_instructions=\"첫 줄 \\\"지시\\\"\\n둘째 줄\""] { assert!(on(x), "{x}\n{a:?}"); }
        assert!(a.windows(2).any(|w| w == ["-s", "read-only"]) && a.ends_with(&["resume".into(), "T0".into(), "-".into()]), "{a:?}");
        assert_eq!(r.read("in1"), "[상황]\n\n되돌려");
    }

    #[tokio::test]
    async fn 도구를_쓴_뒤에_실패하면_처음부터_다시_시키지_않는다() {
        let bad = r#"echo '{"type":"result","subtype":"success","is_error":true,"session_id":"S1","result":"API Error: 500 oops"}'"#;
        // 도구를 쓴 뒤: 한 번만 돌고, 대화를 남긴다.
        let r = Room::new(&format!("hear; {INIT}; {USED}; {bad}"));
        let mut s = with("S0");
        let e = r.claude(&mut s, "").await.unwrap_err();
        assert_eq!((r.runs(), e, s.cli.as_deref()), (1, format!("AI가 일을 마치지 못했습니다. (API Error: 500 oops){LEFT}"), Some("S1")));
        // 아무것도 하기 전: 이어 가던 대화가 없어진 것일 수 있으니 새 대화로 한 번 더 한다.
        let r = Room::new(&format!(r#"hear; if [ $n = 1 ]; then echo '{{"type":"result","subtype":"error_during_execution","is_error":true,"session_id":"S0","errors":["No conversation found"]}}'; exit 1; fi; {INIT}; {GOOD}"#));
        let mut s = with("S0");
        assert_eq!(r.claude(&mut s, "").await.as_deref(), Ok("했습니다"));
        assert!(r.runs() == 2 && r.args(1).contains(&"--resume".into()) && !r.args(2).contains(&"--resume".into()) && s.cli.as_deref() == Some("S1"));
        // 그래도 안 되면 원래 대화를 남겨 둔다. 바로 다시 해도 소용없는 까닭(서버, 로그인)이면 한 번만 한다.
        for (why, runs, say) in [("Prompt is too long", 2, "AI가 일을 마치지 못했습니다. (Prompt is too long)"), ("API Error: Repeated 529 Overloaded errors.", 1, "지금 AI 서버가 붐비거나"), ("Not logged in · Please run /login", 1, "Claude Code에 로그인되어 있지 않습니다. 터미널에서 claude auth login을 실행하고")] {
            let r = Room::new(&format!(r#"hear; echo '{{"type":"result","subtype":"success","is_error":true,"session_id":"S9","result":"{why}"}}'; exit 1"#));
            let mut s = with("S0");
            let e = r.claude(&mut s, "").await.unwrap_err();
            assert!(r.runs() == runs && s.cli.as_deref() == Some("S0") && e.starts_with(say), "{e}");
        }
        // codex도 같다.
        let r = Room::new(r#"hear; if [ $n = 1 ]; then echo 'Error: thread/resume failed: no rollout found' >&2; exit 1; fi; echo '{"type":"thread.started","thread_id":"T1"}'; echo '{"type":"item.started","item":{"type":"mcp_tool_call","tool":"undo"}}'; echo '{"type":"turn.failed","error":{"message":"stream error"}}'; exit 1"#);
        let mut s = with("T0");
        let e = r.codex(&mut s, "").await.unwrap_err();
        assert_eq!((r.runs(), e, s.cli.as_deref()), (2, format!("AI가 일을 마치지 못했습니다. (stream error){LEFT}"), Some("T1")));
        let r = Room::new(r#"hear; echo '{"type":"thread.started","thread_id":"T1"}'; echo '{"type":"error","message":"Reconnecting... 5/5"}'; echo '{"type":"turn.failed","error":{"message":"Connection failed: error sending request"}}'; exit 1"#);
        let mut s = with("T0");
        let e = r.codex(&mut s, "").await.unwrap_err();
        assert!(r.runs() == 1 && s.cli.as_deref() == Some("T0") && e.starts_with("인터넷에 연결하지 못했습니다."), "{e}");
    }

    #[tokio::test]
    async fn 끝없이_도는_것을_멈춘다() {
        // claude는 스스로 멈추고 알린다. is_error가 false로 오는 버전도 있다.
        let r = Room::new(&format!(r#"hear; {INIT}; {USED}; echo '{{"type":"result","subtype":"error_max_turns","is_error":false,"session_id":"S1","num_turns":61}}'"#));
        let mut s = Session::default();
        let e = r.claude(&mut s, "").await.unwrap_err();
        assert!(e == format!("{TOO_LONG}{LEFT}") && s.cli.as_deref() == Some("S1") && r.runs() == 1, "{e}");
        // codex는 앱이 세어서 멈춘다.
        let r = Room::new(r#"hear; echo '{"type":"thread.started","thread_id":"T1"}'; i=0; while [ $i -lt 400 ]; do echo '{"type":"item.started","item":{"type":"mcp_tool_call","tool":"undo"}}'; i=$((i+1)); done; exec sleep 300"#);
        let (dir, steps, mut s) = (r.dir(), Mutex::new(0), Session::default());
        let step = |_: &str| *steps.lock().unwrap() += 1;
        let mut q = ask(&dir, ""); q.on_step = &step;
        let e = timeout(Duration::from_secs(20), codex_at(&r.bin(), &Choice::new(Provider::Codex), &mut s, q)).await.expect("멈추지 않았다").unwrap_err();
        assert!(e == format!("{TOO_LONG}{LEFT}") && s.cli.as_deref() == Some("T1") && *steps.lock().unwrap() == CALLS + 1, "{e}");
    }

    #[tokio::test]
    async fn 앱의_도구에_붙지_못하거나_다른_길로_새면_멈춘다() {
        for list in [r#"{"name":"duocut","status":"failed"}"#, r#"{"name":"video","status":"connected"}"#] {   // 실패했거나, 목록에 아예 없거나
            let r = Room::new(&format!(r#"hear; echo '{{"type":"system","subtype":"init","session_id":"S1","mcp_servers":[{list}]}}'; exec sleep 300"#));
            let mut s = with("S0");
            let e = timeout(Duration::from_secs(20), r.claude(&mut s, "")).await.expect("멈추지 않았다").unwrap_err();
            assert!(e == NO_APP && s.cli.as_deref() == Some("S0") && r.runs() == 1, "{list}: {e}");
        }
        let r = Room::new("hear; echo 'Error: required MCP servers failed to initialize: duocut: HTTP 401' >&2; exit 1");
        let e = r.codex(&mut with("T0"), "").await.unwrap_err();
        assert!(e == NO_APP && r.runs() == 1, "{e}");
        // 끄는 이름이 다른 codex가 명령을 돌리려 하면 멈춘다.
        let r = Room::new(r#"hear; echo '{"type":"thread.started","thread_id":"T1"}'; echo '{"type":"item.started","item":{"type":"command_execution","command":"cat x"}}'; exec sleep 300"#);
        let e = timeout(Duration::from_secs(20), r.codex(&mut Session::default(), "")).await.expect("멈추지 않았다").unwrap_err();
        assert!(e.contains("Codex를 새 버전으로"), "{e}");
        // 예전 codex는 agents.enabled를 몰라서 시작을 거부한다. 꼭 필요한 것만 남기고 다시 한다.
        let r = Room::new(r#"hear; if grep -q '^agents.enabled=false$' "$d/args$n"; then echo 'Error loading config.toml: invalid type: boolean `false`, expected struct AgentRoleToml' >&2; exit 1; fi; echo '{"type":"thread.started","thread_id":"T1"}'; echo '{"type":"item.completed","item":{"type":"agent_message","text":"네"}}'; echo '{"type":"turn.completed"}'"#);
        assert_eq!(r.codex(&mut with("T0"), "").await.as_deref(), Ok("네"));
        for x in ["resume", "features.shell_tool=false", "web_search=\"disabled\"", "mcp_servers.duocut.bearer_token_env_var=\"DUOCUT_MCP_KEY\""] { assert!(r.runs() == 2 && r.args(2).contains(&x.into()), "이어 가던 대화와 꼭 필요한 설정은 그대로여야 한다: {x}"); }
    }

    /// 로그인했는지는 끝날 때의 번호로만 안다. 답(메일 주소가 들어 있다)은 읽지 않는다.
    #[tokio::test]
    async fn 로그인했는지_물어본다() {
        for (say, wait, want) in [("exit 0", 60, Some(true)), ("exit 1", 60, Some(false)), ("exit 2", 60, None), ("exec sleep 300", 1, None)] {
            let r = Room::new(&format!(r#"[ "$1 $2" = "auth status" ] || exit 9; {say}"#));
            assert_eq!(signed_at(&r.bin(), &["auth", "status"], &Value::Null, Duration::from_secs(wait)).await, want, "{say}");
        }
        let r = Room::new("exit 1");
        assert_eq!(signed_at(&r.bin(), &["auth", "status"], &json!({ "apiKeyHelper": "키를 주는 명령" }), Duration::from_secs(60)).await, None, "다른 방법으로 로그인하는 사람에게 로그인하라고 하지 않는다");
    }

    #[tokio::test]
    async fn 말없이_끝나면_오류_칸의_끝을_열쇠는_가리고_보여_준다() {
        let r = Room::new(r#"hear; head -c 300000 /dev/zero | tr '\0' 'x' >&2; echo >&2; echo "처음 부분은 길어서 빠진다 $(head -c 400 /dev/zero | tr '\0' '.')" >&2; echo "unknown option --foo key=$DUOCUT_MCP_KEY out=$OUT_KEY sk-ant-api03-AbCdEfGhIjKlMnOpQrStUv0123456789" >&2; exit 1"#);
        let e = r.claude(&mut Session::default(), "").await.unwrap_err();
        assert!(e.starts_with("AI가 답 없이 끝났습니다. 터미널에서 claude에") && e.ends_with("unknown option --foo key=… out=… …)"), "{e}");
        assert!(!e.contains("처음 부분") && e.chars().count() < 380, "{e}");
        let q = ask(&r.0, "");
        assert_eq!(mask("Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0 /Users/me/.local/share/v24.14.0/bin gpt-6.1-sol", &q), "Bearer ….… /Users/me/.local/share/v24.14.0/bin gpt-6.1-sol");
        assert_eq!(explain("codex", "You've hit your usage limit. Try again at 3pm.", "", &q), "사용량 한도에 닿았거나 남은 크레딧이 없습니다. (You've hit your usage limit. Try again at 3pm.)");
        // 두 프로그램이 정말로 쓰는 글들
        for (name, why, say) in [("codex", "unexpected status 401 Unauthorized: Missing bearer", "Codex에 로그인되어 있지 않습니다. 터미널에서 codex login을 실행하고"), ("codex", "Connection failed: error sending request for url", "인터넷에"), ("codex", "Selected model is at capacity. Please try a different model.", "지금 AI 서버가"),
            ("claude", "API Error: Can't reach the API server — check your internet or DNS (ENOTFOUND)", "인터넷에"), ("claude", "API Error: Request timed out. Check your internet connection and proxy settings", "인터넷에"),
            ("claude", "API Error: Server is temporarily limiting requests (not your usage limit)", "지금 AI 서버가"), ("claude", "API Error: Request timed out", "지금 AI 서버가"), ("codex", "stream disconnected before completion: stream closed before response.completed", "지금 AI 서버가"), ("claude", "You've hit your session limit · resets 3:45pm", "사용량 한도에"), ("claude", "Login expired · Please run /login", "Claude Code에 로그인되어")] { assert!(explain(name, why, "", &q).starts_with(say), "{why}"); }
        assert_eq!(explain("claude", "other error", "무시할 글", &q), "AI가 일을 마치지 못했습니다. (other error)");
        assert_eq!(explain("claude", "", "", &q), "AI가 답 없이 끝났습니다. 터미널에서 claude에 로그인되어 있는지 확인해 주세요.");
    }

    #[tokio::test]
    async fn 아주_긴_줄과_깨진_줄이_있어도_멈추지_않고_답을_받는다() {
        // 부탁(1MB)을 읽기 전에 5MB짜리 한 줄을 내보내는 프로그램. 하나씩 차례로 다루면 서로 기다리다 멈춘다.
        let r = Room::new(&format!(r#"head -c 5000000 /dev/zero | tr '\0' 'a'; echo; printf '\377\376{{\n'; head -c 200000 /dev/zero | tr '\0' 'e' >&2; hear; {GOOD}"#));
        let big = "가".repeat(350_000);
        let t = timeout(Duration::from_secs(30), r.claude(&mut Session::default(), &big)).await.expect("서로 기다리다 멈췄다");
        assert_eq!((t.as_deref(), r.read("in1").len()), (Ok("했습니다"), "[상황]\n\n".len() + big.len()));
        let mut buf = vec![];
        let long = [&b"a\n"[..], &vec![b'x'; (4 << 20) + 1], b"\nb\nlast"].concat();
        let (mut r, mut got) = (&long[..], vec![]);
        while line(&mut r, &mut buf).await { got.push(String::from_utf8(buf.clone()).unwrap()); }
        assert_eq!(got, ["a\n", "", "b\n", "last"]);
    }

    #[tokio::test]
    async fn 답을_하고도_끝나지_않는_프로그램은_기다리지_않는다() {
        let stay = r#"echo $$ > "$d/child"; exec sleep 300"#;
        let r = Room::new(&format!("hear; {INIT}; {GOOD}; {stay}"));
        let t = timeout(Duration::from_secs(20), r.claude(&mut Session::default(), "")).await.expect("답을 받고도 멈춰 있다");
        assert!(t.as_deref() == Ok("했습니다") && gone(&r.read("child")).await, "{t:?}");
        let r = Room::new(&format!(r#"hear; echo '{{"type":"item.completed","item":{{"type":"agent_message","text":"네"}}}}'; echo '{{"type":"turn.completed"}}'; {stay}"#));
        let t = timeout(Duration::from_secs(20), r.codex(&mut Session::default(), "")).await.expect("답을 받고도 멈춰 있다");
        assert!(t.as_deref() == Ok("네") && gone(&r.read("child")).await, "{t:?}");
    }

    #[tokio::test]
    async fn 프록시를_쓰는_컴퓨터에서도_앱에는_곧장_붙는다() {
        for (old, new) in [("", "127.0.0.1,localhost"), ("corp.example", "corp.example,127.0.0.1,localhost"), ("*", "*")] {
            let r = Room::new(&format!(r#"hear; echo "$NO_PROXY" > "$d/proxy"; {GOOD}"#));
            claude_at(&r.bin(), &json!({ "env": { "NO_PROXY": old } }), &Choice::new(Provider::ClaudeCode), &mut Session::default(), ask(&r.dir(), "")).await.unwrap();
            assert!(r.read("proxy").trim().ends_with(new), "{old}: {}", r.read("proxy"));
        }
    }

    /// 그 번호의 프로그램이 곧 사라지는지
    async fn gone(pid: &str) -> bool {
        for _ in 0..100 {
            if !std::process::Command::new("/bin/kill").args(["-0", pid.trim()]).stderr(Stdio::null()).status().unwrap().success() { return true; }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        false
    }
    #[tokio::test]
    async fn 취소하면_딸린_프로그램과_설정_파일까지_없앤다() {
        // 진짜 일은 한 단계 아래의 프로그램이 한다(node → codex처럼).
        let r = Room::new(&format!(r#"{INIT}; echo $$ > "$d/top"; sleep 300 & echo $! > "$d/tmp"; mv "$d/tmp" "$d/child"; wait"#));
        let mut s = with("S0");
        let noted = || crate::tree::running().contains(&r.read("top").trim().parse().unwrap());
        tokio::select! {
            x = r.claude(&mut s, "") => panic!("{x:?}"),
            _ = async { while !r.0.join("child").exists() { tokio::time::sleep(Duration::from_millis(20)).await; } assert!(noted(), "앱이 꺼질 때 찾아 끝낼 수 있게 적어 둔다"); } => {}
        }
        assert!(gone(&r.read("child")).await && !noted(), "취소했는데 딸린 프로그램이 남았다");
        assert!(r.left().is_empty(), "{:?}", r.left());
        assert_eq!(s.cli.as_deref(), Some("S1"), "멈춘 뒤에도 같은 대화를 잇는다");
        // 막 시작하는 순간에 취소해도 남지 않는다.
        let r = Room::new(r#"sleep 300 & echo $! > "$d/tmp"; mv "$d/tmp" "$d/child"; wait"#);
        assert!(timeout(Duration::ZERO, r.claude(&mut Session::default(), "")).await.is_err());
        tokio::time::sleep(Duration::from_millis(400)).await;
        let child = r.read("child");
        assert!(r.left().is_empty() && (child.is_empty() || gone(&child).await));
    }

    #[test]
    fn 갑자기_꺼져서_남은_설정_파일을_치운다() {
        let r = Room::new("");
        let keep = Private::new(&r.dir(), &json!({ "a": 1 })).unwrap();   // 처음 한 번의 청소는 여기서 끝난다
        for f in [format!("{MARK}0123.json"), "system.txt".into()] { std::fs::write(r.dir().join(f), "x").unwrap(); }
        let two = Private::new(&r.dir(), &json!({})).unwrap();
        assert!(keep.0 != two.0 && r.left().len() == 4, "쓰고 있는 것은 치우지 않는다: {:?}", r.left());
        sweep(&r.dir());
        assert_eq!(r.left(), ["system.txt"]);
    }
}
