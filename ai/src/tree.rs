//! 우리가 띄운 프로그램을 멈출 때, 그 아래 딸린 프로그램까지 멈춘다.
//!
//! 윈도우에서 npm으로 깐 프로그램(claude.cmd, codex.cmd, npm.cmd)은 "cmd → node" 차례로 뜬다.
//! 맨 위(cmd)만 끝내면 정작 일하는 node가 남아서, 취소해도 AI가 계속 편집하거나 렌더링이 계속 돈다.
//! 맥에서도 node 버전에 따라 "node → 진짜 codex" 차례로 떠서 마찬가지다.
use std::sync::{Mutex, MutexGuard, PoisonError};

/// 우리가 띄워서 지금 돌고 있는 것들(맨 위의 번호). 앱이 꺼질 때는 아래의 Drop이 돌지 않아서, 남은 것을 여기서 찾아 끝낸다.
static RUNNING: Mutex<Vec<u32>> = Mutex::new(vec![]);
fn all() -> MutexGuard<'static, Vec<u32>> { RUNNING.lock().unwrap_or_else(PoisonError::into_inner) }
pub fn started(pid: u32) { all().push(pid); }
pub fn ended(pid: u32) { let mut l = all(); if let Some(i) = l.iter().position(|p| *p == pid) { l.remove(i); } }
pub fn running() -> Vec<u32> { all().clone() }

/// pid와 그 아래 딸린 프로그램을 모두 끝낸다. 맨 위 프로그램이 아직 살아 있을 때 불러야 딸린 것을 찾을 수 있다.
#[cfg(windows)]
pub fn kill(pid: u32) {
    use std::{os::windows::process::CommandExt, path::PathBuf, process::{Command, Stdio}};
    let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\Windows"));
    // 0x0800_0000: 검은 창이 뜨지 않게. 끝날 때까지 기다린다(그 사이에 맨 위 프로그램이 먼저 사라지면 딸린 것을 찾지 못한다).
    let _ = Command::new(root.join("System32").join("taskkill.exe")).args(["/F", "/T", "/PID", &pid.to_string()])
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(0x0800_0000).status();
}
/// 맥에서는 띄울 때 process_group(0)으로 한 묶음이 되게 하고, 그 묶음을 끝낸다. 묶음의 맨 위가 아닌 번호를 주면 아무 일도 없다.
#[cfg(not(windows))]
pub fn kill(pid: u32) {
    use std::process::{Command, Stdio};
    if pid < 2 { return; }   // 0은 이 앱의 묶음, 1은 내 프로그램 전부를 뜻한다
    let _ = Command::new("/bin/kill").args(["-KILL", "--", &format!("-{pid}")]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

/// 끝나기 전에 버려지면(취소) 딸린 것까지 멈춘다. 프로그램을 띄운 바로 뒤에 만들어 둔다.
/// 나중에 만든 것이 먼저 버려지므로, 프로그램(Child)이 혼자 끝내지기 전에 이것이 먼저 돈다.
pub struct Guard(Option<u32>);
impl Guard {
    pub fn new(pid: Option<u32>) -> Guard { if let Some(p) = pid { started(p); } Guard(pid) }
    /// 프로그램이 스스로 끝났으면 부른다. 그 뒤에는 아무것도 멈추지 않는다.
    pub fn done(&mut self) { if let Some(p) = self.0.take() { ended(p); } }
}
impl Drop for Guard { fn drop(&mut self) { if let Some(p) = self.0.take() { kill(p); ended(p); } } }
