//! 바깥 프로그램 돌리기. 기다리던 일이 취소되면 프로그램과 그 아래 딸린 것까지 멈춘다.
use crate::state::Res;
use duocut_ai::tree;
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{io::{AsyncRead, AsyncReadExt}, process::Command, sync::mpsc};

/// 우리가 시작한 프로그램 묶음. 끝나기 전에 버려지면(취소) 그 묶음만 멈춘다.
struct Group(Option<u32>);
impl Group {
    fn new(pid: Option<u32>) -> Group { if let Some(p) = pid { tree::started(p); } Group(pid) }
    /// 스스로 끝났다. 뒤에서 계속 돌게 띄워 둔 것(모델 서버)이 있으면 사용자가 바란 것이라 그대로 둔다.
    fn done(&mut self) { if let Some(p) = self.0.take() { tree::ended(p); } }
}
impl Drop for Group {
    fn drop(&mut self) {
        let Some(p) = self.0.take() else { return };
        // 먼저 스스로 그만두게 한다. Remotion은 크롬을 다른 묶음으로 띄워서, 그것을 끝낼 틈도 없이 죽이면 크롬이 남는다. 말을 듣지 않으면 2초 뒤에 끝낸다.
        #[cfg(unix)] {
            unsafe { libc::killpg(p as i32, libc::SIGTERM); }
            std::thread::spawn(move || {
                if !(0..20).any(|_| { std::thread::sleep(Duration::from_millis(100)); unsafe { libc::killpg(p as i32, 0) != 0 } }) { tree::kill(p); }
                tree::ended(p);
            });
        }
        // 윈도우에는 묶음이 없어서, 딸린 프로그램을 찾아 함께 끝낸다(npm.cmd → node처럼 한 단계 아래에서 일하는 것이 많다).
        #[cfg(windows)] { tree::kill(p); tree::ended(p); }
    }
}
/// env는 꼭 필요한 것만 준다. 내 환경에 있는 열쇠(API 키)가 다른 프로그램에 넘어가지 않게.
fn clean(c: &mut Command, first: Option<&Path>) {
    let keep = ["HOME", "TMPDIR", "USER", "LOGNAME", "SHELL", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "SYSTEMROOT", "TEMP", "TMP", "COMSPEC", "PATHEXT", "PROGRAMFILES",
        // 윈도우 프로그램(node, PowerShell, 크롬)이 뜰 때 찾는 것들. 열쇠 같은 것은 들어 있지 않다.
        "SYSTEMDRIVE", "WINDIR", "HOMEDRIVE", "HOMEPATH", "PROGRAMDATA", "ALLUSERSPROFILE", "PROGRAMFILES(X86)", "COMMONPROGRAMFILES", "PUBLIC", "OS", "NUMBER_OF_PROCESSORS", "PROCESSOR_ARCHITECTURE"];
    let mut path: Vec<_> = first.map(|p| p.to_path_buf()).into_iter().collect();
    if cfg!(windows) { path.extend(std::env::var_os("PATH").iter().flat_map(std::env::split_paths)); } else { path.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(Into::into)); }
    c.env_clear().envs(keep.iter().filter_map(|k| std::env::var_os(k).map(|v| (k, v)))).env("PATH", std::env::join_paths(path).unwrap_or_default()).env("LANG", "ko_KR.UTF-8");
}
/// 듣는 쪽이 없어져도 끝까지 읽는다. 읽지 않고 닫으면, 뒤에 띄워 둔 모델 서버가 다음 글을 쓰다가 죽는다.
async fn pump(mut r: impl AsyncRead + Unpin, tx: mpsc::UnboundedSender<Vec<u8>>) {
    let mut b = [0u8; 4096];
    while let Ok(n @ 1..) = r.read(&mut b).await { let _ = tx.send(b[..n].to_vec()); }
}
/// (끝난 코드, 나온 글의 뒤쪽)
pub async fn run(bin: &Path, args: &[String], cwd: Option<&Path>, path: Option<&Path>, extra: &[(&str, String)], on: impl Fn(&str)) -> Res<(i32, String)> {
    let mut c = Command::new(bin);
    clean(&mut c, path);
    c.args(args).envs(extra.iter().map(|(k, v)| (k, v))).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(cfg!(windows));   // 맥에서는 Group이 차례를 두고 끝낸다
    if let Some(d) = cwd { c.current_dir(d); }
    #[cfg(unix)] c.process_group(0);
    #[cfg(windows)] c.creation_flags(0x0800_0000);
    let mut p = c.spawn().map_err(|e| format!("{}을(를) 시작하지 못했습니다: {e}", bin.display()))?;
    let mut group = Group::new(p.id());
    let (tx, mut rx) = mpsc::unbounded_channel();
    tokio::spawn(pump(p.stdout.take().unwrap(), tx.clone()));
    tokio::spawn(pump(p.stderr.take().unwrap(), tx));
    let mut all = String::new();
    let mut hear = |b: Vec<u8>| {
        let s = String::from_utf8_lossy(&b);
        on(&s);
        all += &s;
        if all.len() > 40_000 { all = tail(&all, 10_000); }
    };
    // 글이 아니라 프로그램이 끝나기를 기다린다. 뒤에서 계속 도는 것을 띄워 둔 명령은 글 쓰는 자리가 닫히지 않는다.
    let code = loop { tokio::select! { Some(b) = rx.recv() => hear(b), r = p.wait() => break r } }.map_err(|e| e.to_string())?.code().unwrap_or(-1);
    group.done();
    let _ = tokio::time::timeout(Duration::from_secs(1), async { while let Some(b) = rx.recv().await { hear(b); } }).await;   // 마지막에 한 말
    Ok((code, plain(&all)))
}
/// 색을 바꾸는 터미널 기호를 뺀다.
fn plain(s: &str) -> String {
    let (mut out, mut it) = (String::new(), s.chars().peekable());
    while let Some(c) = it.next() {
        if c == '\u{1b}' && it.peek() == Some(&'[') { for d in it.by_ref() { if d.is_ascii_alphabetic() { break; } } } else { out.push(c); }
    }
    out
}
pub fn tail(s: &str, n: usize) -> String { let k = s.chars().count(); s.chars().skip(k.saturating_sub(n)).collect::<String>().trim().into() }

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    /// 될 때까지 기다린다(10초까지). 컴퓨터가 바빠도 틀리지 않게, 시간이 아니라 일어난 일을 본다.
    async fn until(f: impl Fn() -> bool) -> bool { for _ in 0..200 { if f() { return true; } tokio::time::sleep(Duration::from_millis(50)).await; } false }
    #[tokio::test]
    async fn 돌리고_멈춘다() {
        let sh = |s: &str| vec!["-c".to_string(), s.to_string()];
        let (code, t) = run(Path::new("/bin/sh"), &sh("printf '\\033[31m빨강\\033[0m'; echo \"[$CARGO_PKG_NAME][$A]\"; exit 3"), None, None, &[("A", "1; echo 다름".into())], |_| {}).await.unwrap();
        assert_eq!((code, t.trim()), (3, "빨강[][1; echo 다름]"));
        let f = std::env::temp_dir().join(format!("duocut-{}", std::process::id()));
        let cmd = sh(&format!("(sleep 1; touch '{}') & wait", f.display()));
        let _ = tokio::time::timeout(std::time::Duration::from_millis(300), run(Path::new("/bin/sh"), &cmd, None, None, &[], |_| {})).await;
        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        assert!(!f.exists(), "딸린 프로그램까지 멈춰야 한다");
        // 멈추라는 말에 스스로 뒷정리할 틈이 있고(Remotion은 이때 크롬을 끝낸다), 말을 듣지 않는 것도 끝내 멈춘다.
        for (trap, tidy) in [(format!("\"sleep 0.3; touch '{}'; exit\"", f.display()), true), ("''".to_string(), false)] {
            let on = f.with_extension("pid");
            let cmd = sh(&format!("trap {trap} TERM; echo $$ > '{}'; for i in $(seq 300); do sleep 0.1; done", on.display()));
            let pid = || std::fs::read_to_string(&on).ok().filter(|t| t.ends_with('\n')).and_then(|t| t.trim().parse::<i32>().ok());
            tokio::select! { _ = run(Path::new("/bin/sh"), &cmd, None, None, &[], |_| {}) => {} _ = until(|| pid().is_some()) => {} }
            let p = pid().unwrap();
            assert!(until(|| unsafe { libc::kill(p, 0) != 0 }).await, "버티는 프로그램도 끝낸다");
            assert_eq!(std::fs::remove_file(&f).is_ok(), tidy, "뒷정리를 하기 전에 죽이지 않는다");
            let _ = std::fs::remove_file(&on);
        }
    }
    #[tokio::test]
    async fn 뒤에_띄워_둔_것을_기다리지_않고_죽이지도_않는다() {
        let f = std::env::temp_dir().join(format!("duocut-bg-{}", std::process::id()));
        let cmd = ["-c".to_string(), format!("(sleep 4; echo 하나; echo 둘; touch '{}') & echo 준비", f.display())];
        let began = std::time::Instant::now();
        let r = run(Path::new("/bin/sh"), &cmd, None, None, &[], |_| {}).await.unwrap();
        assert!(r == (0, "준비\n".into()) && began.elapsed().as_millis() < 3900, "{r:?} {:?}", began.elapsed());
        assert!(until(|| f.exists()).await, "글을 받는 쪽이 없어져도 계속 돈다");
        let _ = std::fs::remove_file(&f);
    }
}
